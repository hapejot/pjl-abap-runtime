//! Zugriff auf Variablen, Komponenten, Attribute, Tabellen und Schreibziele.

use super::*;

impl<'ctx> Codegen<'ctx> {
    pub(super) fn var(&self, name: &str, line: usize) -> CResult<&Var<'ctx>> {
        if let Some(v) = self.vars.get(name) {
            return Ok(v);
        }
        match self.globals.get(name) {
            Some(v) => Ok(v),
            None => err(line, format!("Field '{name}' is not declared")),
        }
    }

    /// Datenzeiger und Typ eines Namens. `s-feld` ist die Komponente `feld` der Struktur `s`.
    pub(super) fn data(&self, name: &str, line: usize) -> CResult<(PointerValue<'ctx>, Ty)> {
        // Systemfelder mit Bindestrich (sy-ucomm, sy-dynnr) sind Globals, keine Komponenten
        if self.globals.contains_key(name) {
            return self.data_base(name, line);
        }
        let Some((base, field)) = name.split_once('-') else {
            return self.data_base(name, line);
        };
        let (p, ty) = self.data_base(base, line)?;
        if matches!(ty, Ty::External(_)) {
            return Ok((p, ty));
        }
        let Ty::Struct(i) = ty else {
            return err(
                line,
                format!("'{base}' is not a structure, component '{field}' cannot be accessed"),
            );
        };
        let layout = self.layouts[i].clone();
        let Some(k) = layout.fields.iter().position(|(n, _)| n == field) else {
            // SY ist SYST: ein Systemfeld, das SYST nicht hat, existiert nicht (wie im Übersetzer)
            if base == "sy" {
                return err(line, format!("Field 'sy-{field}' is not declared"));
            }
            return err(line, format!("Component '{field}' unknown in '{base}'"));
        };
        let fty = layout.fields[k].1;
        let fp = llvm(
            self.builder
                .build_struct_gep(layout.st, p, k as u32, "comp"),
        )?;
        Ok((fp, fty))
    }

    /// Datenzeiger und Typ eines einfachen Namens; Feldsymbole werden durch ihren Zeiger aufgelöst.
    /// Einfacher Name: lokal, dann Attribut des Objekts (in Methoden), dann Programmvariable.
    pub(super) fn data_base(&self, name: &str, line: usize) -> CResult<(PointerValue<'ctx>, Ty)> {
        if let Some(v) = self.vars.get(name) {
            return self.resolve_var(v, name, line);
        }
        if let Some((slot, c)) = self.self_ctx {
            let layout = self.layouts[self.classes[c].struct_idx].clone();
            if let Some(k) = layout.fields.iter().position(|(n, _)| n == name) {
                let obj =
                    llvm(self.builder.build_load(self.ptrt, slot, "me"))?.into_pointer_value();
                let fp = llvm(
                    self.builder
                        .build_struct_gep(layout.st, obj, k as u32, "attr"),
                )?;
                return Ok((fp, layout.fields[k].1));
            }
        }
        // Statisches Attribut der Klasse des Rumpfs, unqualifiziert (CLASS-DATA, FR-008 Stufe 2)
        if let Some(c) = self.routine_class {
            let qualified = format!("{}=>{}", self.classes[c].name, name);
            if let Some(v) = self.globals.get(&qualified) {
                return self.resolve_var(v, name, line);
            }
        }
        match self.globals.get(name) {
            Some(v) => self.resolve_var(v, name, line),
            None => err(line, format!("Field '{name}' is not declared")),
        }
    }

    /// Speicherplatz einer Variablen; bei Feldsymbolen Zeiger laden und auf null prüfen.
    pub(super) fn resolve_var(
        &self,
        v: &Var<'ctx>,
        name: &str,
        line: usize,
    ) -> CResult<(PointerValue<'ctx>, Ty)> {
        if !v.fs {
            return Ok((v.slot, v.ty));
        }
        let p = llvm(self.builder.build_load(self.ptrt, v.slot, "fsptr"))?.into_pointer_value();
        let _ = line;
        self.check_bound_fs(p)?;
        // In einer spezialisierten Anweisung gilt der festgelegte Typ
        let ty = match self.fs_override.get(name) {
            Some(t) if v.ty == Ty::Dynamic => *t,
            _ => v.ty,
        };
        Ok((p, ty))
    }

    /// Nicht zugewiesenes Feldsymbol: Laufzeitfehler statt Zugriff auf null.
    pub(super) fn check_bound_fs(&self, p: PointerValue<'ctx>) -> CResult<()> {
        let is_null = llvm(self.builder.build_is_null(p, "fs_null"))?;
        let bad = self.new_block("fs_unassigned")?;
        let ok = self.new_block("fs_ok")?;
        llvm(self.builder.build_conditional_branch(is_null, bad, ok))?;
        self.builder.position_at_end(bad);
        self.call_void(self.rt.fs_unassigned, &[])?;
        llvm(self.builder.build_unreachable())?;
        self.builder.position_at_end(ok);
        Ok(())
    }

    /// Objekt hinter einer Referenzvariablen (oder `me`): Zeiger auf das Objekt und Klassenindex.
    pub(super) fn object(&self, name: &str, line: usize) -> CResult<(PointerValue<'ctx>, usize)> {
        if name == "me" {
            let Some((slot, c)) = self.self_ctx else {
                return err(line, "'me' only allowed within a method");
            };
            let p = llvm(self.builder.build_load(self.ptrt, slot, "me"))?.into_pointer_value();
            return Ok((p, c));
        }
        let (slot, ty) = self.data_base(name, line)?;
        let Ty::Ref(c) = ty else {
            return err(line, format!("'{name}' is not an object reference"));
        };
        let obj = llvm(self.builder.build_load(self.ptrt, slot, "obj"))?.into_pointer_value();
        self.check_bound_object(obj)?;
        Ok((obj, c))
    }

    /// Laufzeitfehler (unbound), wenn die Objektreferenz initial ist. Sonst läuft der Code weiter.
    pub(super) fn check_bound_object(&self, obj: PointerValue<'ctx>) -> CResult<()> {
        let is_null = llvm(self.builder.build_is_null(obj, "obj_null"))?;
        let bad = self.new_block("unbound")?;
        let ok = self.new_block("bound")?;
        llvm(self.builder.build_conditional_branch(is_null, bad, ok))?;
        self.builder.position_at_end(bad);
        self.call_void(self.rt.unbound, &[])?;
        llvm(self.builder.build_unreachable())?;
        self.builder.position_at_end(ok);
        Ok(())
    }

    /// Attribut eines Objekts: Zeiger auf das Feld und dessen Typ.
    /// `attr` darf Komponenten enthalten (`feld-komp`, auch verschachtelt). Die Sichtbarkeit gilt
    /// für das Attribut selbst, bevor auf die Komponenten zugegriffen wird.
    pub(super) fn field_of(
        &self,
        obj: PointerValue<'ctx>,
        c: usize,
        attr: &str,
        line: usize,
    ) -> CResult<(PointerValue<'ctx>, Ty)> {
        let mut parts = attr.split('-');
        let first = parts.next().unwrap_or(attr);
        let layout = self.layouts[self.classes[c].struct_idx].clone();
        let Some(k) = layout.fields.iter().position(|(n, _)| n == first) else {
            if self.classes[c].external_parent.is_some() {
                return Ok((obj, Ty::External(0)));
            }
            return err(line, format!("Attribute '{attr}' unknown"));
        };
        self.check_attr_access(c, first, line)?;
        let mut fp = llvm(
            self.builder
                .build_struct_gep(layout.st, obj, k as u32, "attr"),
        )?;
        let mut fty = layout.fields[k].1;
        let mut owner = first;
        for field in parts {
            if matches!(fty, Ty::External(_)) {
                return Ok((fp, fty));
            }
            let Ty::Struct(i) = fty else {
                return err(
                    line,
                    format!("'{owner}' is not a structure, component '{field}' cannot be accessed"),
                );
            };
            let sub = self.layouts[i].clone();
            let Some(j) = sub.fields.iter().position(|(n, _)| n == field) else {
                return err(line, format!("Component '{field}' unknown in '{owner}'"));
            };
            fp = llvm(self.builder.build_struct_gep(sub.st, fp, j as u32, "comp"))?;
            fty = sub.fields[j].1;
            owner = field;
        }
        Ok((fp, fty))
    }

    /// Sichtbarkeit eines Attributs der Klasse `c` (statischer Typ der Referenz) gegen den Ort des Zugriffs.
    /// Festlegung (doc/sprache.md, Abschnitt 5c): PRIVATE nur in der deklarierenden Klasse. PROTECTED in der
    /// deklarierenden Klasse und ihren Unterklassen, und nur über eine Referenz, deren Typ die zugreifende
    /// Klasse oder eine Unterklasse davon ist. Außerhalb einer Methode gilt jeder Zugriff als fremd.
    pub(super) fn check_attr_access(&self, c: usize, attr: &str, line: usize) -> CResult<()> {
        let mut declaring = None;
        let mut current = Some(c);
        while let Some(k) = current {
            if let Some((_, vis)) = self.classes[k]
                .attr_visibility
                .iter()
                .find(|(n, _)| n == attr)
            {
                declaring = Some((k, *vis));
                break;
            }
            current = self.classes[k].parent;
        }
        let Some((owner, vis)) = declaring else {
            return Ok(());
        };
        use crate::inspect::abap::Visibility;
        let label = match vis {
            Visibility::Public => return Ok(()),
            Visibility::Protected => "PROTECTED",
            Visibility::Private => "PRIVATE",
        };
        let allowed = match (vis, self.routine_class) {
            (_, None) => false,
            (Visibility::Private, Some(k)) => k == owner,
            (Visibility::Protected, Some(k)) => {
                self.derives_from(k, owner) && self.derives_from(c, k)
            }
            (Visibility::Public, _) => true,
        };
        if allowed {
            Ok(())
        } else {
            err(
                line,
                format!(
                    "Attribute '{attr}' is {label} in class '{}' and not visible here",
                    self.classes[owner].name
                ),
            )
        }
    }

    /// Wahr, wenn Klasse `k` gleich `base` ist oder davon erbt.
    pub(super) fn derives_from(&self, k: usize, base: usize) -> bool {
        let mut current = Some(k);
        while let Some(i) = current {
            if i == base {
                return true;
            }
            current = self.classes[i].parent;
        }
        false
    }

    /// Handle einer internen Tabelle und ihr Zeilentyp.
    /// Der Speicherplatz des Namens enthält das Handle; Parameter und RETURNING-Werte sind Feldsymbole,
    /// Tabellenattribute liegen im Objekt. `data_base` löst alle drei Fälle auf.
    pub(super) fn table(&self, name: &str, line: usize) -> CResult<(PointerValue<'ctx>, Elem)> {
        let (p, ty) = self.data_base(name, line)?;
        match ty {
            Ty::Table(e) => {
                let h = llvm(self.builder.build_load(self.ptrt, p, "tab"))?.into_pointer_value();
                Ok((h, e))
            }
            _ => err(line, format!("'{name}' is not an internal table")),
        }
    }

    /// Handle und Zeilentyp eines Tabellenziels aus `APPEND`: lokale Tabelle oder Tabellenattribut
    /// `obj->attr` (FR-006). Das Attribut wird mit denselben Regeln wie andere Attributzugriffe geprüft
    /// (Objektreferenz gebunden, Sichtbarkeit).
    pub(super) fn table_target(
        &self,
        target: &Target,
        line: usize,
    ) -> CResult<(PointerValue<'ctx>, Elem)> {
        match target {
            Target::Var(name) => self.table(name, line),
            Target::Attr { obj, attr } => {
                let (p, c) = self.object(obj, line)?;
                let (fp, fty) = self.field_of(p, c, attr, line)?;
                match fty {
                    Ty::Table(e) => {
                        let h = llvm(self.builder.build_load(self.ptrt, fp, "tab"))?
                            .into_pointer_value();
                        Ok((h, e))
                    }
                    _ => err(line, format!("'{attr}' is not an internal table")),
                }
            }
            Target::Slice { name, .. } => err(line, format!("'{name}' is not an internal table")),
        }
    }

    /// Schreibziel auflösen; Typprüfung für Teilfelder.
    pub(super) fn dest(&self, target: &Target, line: usize) -> CResult<Dest<'ctx>> {
        match target {
            Target::Attr { obj, attr } => {
                let (p, c) = self.object(obj, line)?;
                let (fp, fty) = self.field_of(p, c, attr, line)?;
                self.dest_of(fty, fp, line)
            }
            Target::Var(name) => {
                let (p, ty) = self.data(name, line)?;
                self.dest_of(ty, p, line)
            }
            Target::Slice { name, off, len } => {
                let (p, ty) = self.data(name, line)?;
                let (n, kind) = match ty {
                    // Teilfeld von `n` ist wieder `n`; Teilfelder von `t` und `d` gelten als `c`
                    Ty::Char(n, CharKind::N) => (n, CharKind::N),
                    Ty::Char(n, _) => (n, CharKind::C),
                    Ty::Date => (DATE_LEN, CharKind::C),
                    _ => {
                        return err(
                            line,
                            format!("Substring only possible for character fields: '{name}'"),
                        )
                    }
                };
                if off + len > n {
                    return err(
                        line,
                        format!("Substring {name}+{off}({len}) is outside the field"),
                    );
                }
                Ok(Dest::Chars(self.slice_ptr(p, *off)?, *len, kind))
            }
        }
    }

    pub(super) fn dest_of(
        &self,
        ty: Ty,
        p: PointerValue<'ctx>,
        line: usize,
    ) -> CResult<Dest<'ctx>> {
        match ty {
            Ty::Bytes(n) => Ok(Dest::Bytes(p, n)),
            Ty::XStr => Ok(Dest::XStr(p)),
            Ty::Dynamic => err(
                line,
                "dynamically typed field symbol: value access not supported yet",
            ),
            Ty::Int => Ok(Dest::Int(p)),
            Ty::IntN(w) => Ok(Dest::IntN(p, w)),
            Ty::Packed { digits, scale } => Ok(Dest::Packed(p, packed_bytes(digits), scale)),
            Ty::Char(n, kind) => Ok(Dest::Chars(p, n, kind)),
            Ty::Date => Ok(Dest::Date(p)),
            Ty::Str => Ok(Dest::Str(p)),
            Ty::Table(_) => err(line, "Table cannot be assigned directly"),
            Ty::Struct(i) => Ok(Dest::Mem(p, i)),
            Ty::Ref(c) => Ok(Dest::Ref(p, c)),
            Ty::Iface(i) => Ok(Dest::Iface(p, i)),
            Ty::External(_) => Ok(Dest::Str(p)),
        }
    }

    /// Zeichenart eines Schreibziels für `CLEAR` (FR-020). Teilfelder folgen `slice_char_kind`.
    pub(super) fn target_char_kind(&self, target: &Target, line: usize) -> CResult<CharKind> {
        match target {
            Target::Attr { obj, attr } => {
                let (p, c) = self.object(obj, line)?;
                let (_, fty) = self.field_of(p, c, attr, line)?;
                Ok(Self::char_kind_of_ty(fty))
            }
            Target::Var(name) => {
                let (_, ty) = self.data(name, line)?;
                Ok(Self::char_kind_of_ty(ty))
            }
            Target::Slice { name, .. } => {
                let (_, ty) = self.data(name, line)?;
                Ok(Self::slice_char_kind(ty))
            }
        }
    }

    pub(super) fn slice_ptr(
        &self,
        base: PointerValue<'ctx>,
        off: usize,
    ) -> CResult<PointerValue<'ctx>> {
        let idx = self.len(off);
        // Zeiger auf das Zeichen an Position `off` im Zeichenfeld
        unsafe {
            llvm(
                self.builder
                    .build_gep(self.ctx.i16_type(), base, &[idx], "slice"),
            )
        }
    }

    /// Liest einen Wert aus einem Speicherplatz des angegebenen Typs.
    pub(super) fn load_val(
        &self,
        p: PointerValue<'ctx>,
        ty: Ty,
        _line: usize,
    ) -> CResult<Val<'ctx>> {
        match ty {
            Ty::Dynamic => err(
                _line,
                "dynamically typed field symbol: value access not supported yet",
            ),
            Ty::Bytes(n) => Ok(Val::Bytes(p, n)),
            Ty::XStr => {
                let h =
                    llvm(self.builder.build_load(self.ptrt, p, "ld_xstr"))?.into_pointer_value();
                Ok(Val::XStr(h))
            }
            Ty::Int => {
                let v = llvm(self.builder.build_load(self.i32t, p, "ld"))?.into_int_value();
                Ok(Val::Int(self.int64(v)?))
            }
            // INT1 ist vorzeichenlos (0 bis 255), INT2 und INT8 haben Vorzeichen
            Ty::IntN(w) => {
                let v =
                    llvm(self.builder.build_load(self.int_storage(w), p, "ld"))?.into_int_value();
                let v64 = if w == IntWidth::I1 {
                    llvm(self.builder.build_int_z_extend(v, self.i64t, "ld64"))?
                } else {
                    self.int64(v)?
                };
                Ok(Val::Int(v64))
            }
            Ty::Packed { digits, scale } => self.load_packed(p, packed_bytes(digits), scale),
            Ty::Char(n, _) => Ok(Val::Chars(p, n)),
            Ty::Date => Ok(Val::Chars(p, DATE_LEN)),
            Ty::Str => Ok(Val::Str(
                llvm(self.builder.build_load(self.ptrt, p, "lds"))?.into_pointer_value(),
            )),
            Ty::Table(_) => Ok(Val::Table(
                llvm(self.builder.build_load(self.ptrt, p, "table"))?.into_pointer_value(),
            )),
            Ty::Struct(i) => Ok(Val::Mem(p, i)),
            Ty::Ref(c) => Ok(Val::Ref(
                llvm(self.builder.build_load(self.ptrt, p, "ref"))?.into_pointer_value(),
                c,
            )),
            Ty::Iface(i) => Ok(Val::Iface(
                llvm(self.builder.build_load(self.ptrt, p, "iface"))?.into_pointer_value(),
                i,
            )),
            Ty::External(_) => Ok(Val::Str(
                llvm(self.builder.build_load(self.ptrt, p, "external"))?.into_pointer_value(),
            )),
        }
    }

    /// Liest eine Tabellenzeile (Zeiger `row`) als Wert.
    pub(super) fn read_row(&self, row: PointerValue<'ctx>, e: Elem) -> CResult<Val<'ctx>> {
        self.load_val(row, e.ty(), 0)
    }
}
