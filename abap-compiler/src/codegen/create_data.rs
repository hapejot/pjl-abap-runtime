//! `CREATE DATA`, `ASSIGN dref->*` und Anweisungen auf Daten mit Laufzeit-Tag (FR-032, Stufe 1).
//!
//! Die Laufzeit (`abap_rt::dynamic`) legt Speicher und Beschreibung an. Der Codegen vergleicht ein Laufzeit-Tag mit den
//! Typen der Typwelt (`Ir::dyn_candidates`) über ihre JSON-Beschreibung und übersetzt die Anweisung für den gleichen
//! Typ. So gelten die Umwandlungsregeln des Codegens auch für dynamisch angelegte Daten.

use super::*;
use abap_rt::dynamic::{
    KIND_CHAR, KIND_DATE, KIND_DEC, KIND_INT, KIND_NUM, KIND_STRING, KIND_TABLE, KIND_TIME,
};
use abap_rt::typeinfo::{Component, TypeDesc};

/// Rückgabecodes von `abap_rt_dyn_component` (siehe `abap_rt::dynamic`).
const COMPONENT_FOUND: u64 = 0;
const COMPONENT_NOT_FOUND: u64 = 4;

/// Name der eingebauten Ausnahme bei unbekanntem Typnamen.
const CREATE_DATA_ERROR: &str = "cx_sy_create_data_error";

/// Zustand, der beim Übersetzen einer Anweisung wächst. Scheitert ein Zweig der Typwelt, wird er zurückgesetzt.
struct Snapshot<'ctx> {
    errors: usize,
    loops: usize,
    marks: usize,
    exception_target: Option<BasicBlock<'ctx>>,
    exception_loop_depth: usize,
    blocks: Vec<BasicBlock<'ctx>>,
}

/// Ergebnis der Zweige einer Anweisung mit Feldsymbol ohne festen Typ.
#[derive(Default)]
pub(super) struct Branches {
    /// Mindestens ein Zweig ist übersetzt.
    succeeded: bool,
    /// Erster Fehler eines gescheiterten Zweigs
    first_error: Option<CompileError>,
}

impl Branches {
    /// Fehler nur, wenn kein Zweig übersetzbar war: Dann ist die Anweisung für keinen Typ gültig.
    pub(super) fn result(self) -> CResult<()> {
        match (self.succeeded, self.first_error) {
            (false, Some(e)) => Err(e),
            _ => Ok(()),
        }
    }
}

/// Lesart eines Laufzeit-Datenobjekts, dessen Typ das Programm nicht kennt (FR-032, Stufe 2).
#[derive(Clone, Copy, Debug)]
enum ReadMode {
    /// `i`: die Bytes direkt
    Int,
    /// Zahl über `abap_rt_dyn_to_dec` (Text muss eine Zahl sein)
    Dec,
    /// String über `abap_rt_dyn_to_str`
    Str,
}

/// Arten des Laufzeit-Tags und ihre Lesarten in der Reihenfolge der Versuche. Text wird zuerst als String gelesen,
/// als Zahl nur, wenn die Anweisung mit einem String nicht übersetzbar ist (zum Beispiel `<c> + 1`).
const GENERIC_GROUPS: &[(&[i32], &[ReadMode])] = &[
    (&[KIND_INT], &[ReadMode::Int, ReadMode::Dec, ReadMode::Str]),
    (&[KIND_DEC], &[ReadMode::Dec, ReadMode::Str]),
    (&[KIND_CHAR, KIND_NUM], &[ReadMode::Str, ReadMode::Dec]),
    (&[KIND_DATE, KIND_TIME, KIND_STRING], &[ReadMode::Str]),
];

/// Name einer Konstante aus einem Typ: nur Buchstaben, Ziffern und `_`.
fn shape_name(ty: Ty) -> String {
    let text: String = format!("{ty:?}")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("abap_shape_{text}")
}

impl<'ctx> Codegen<'ctx> {
    /// Referenz `TYPE REF TO data`: im IR ein externer Typ mit dem Namen `data`.
    fn is_data_ref(&self, ty: Ty) -> bool {
        matches!(ty, Ty::External(i) if self.external_names.get(i).is_some_and(|n| n == "data"))
    }

    fn data_ref_slot(&self, dref: &str, what: &str, line: usize) -> CResult<PointerValue<'ctx>> {
        let (slot, ty) = self.data(dref, line)?;
        if !self.is_data_ref(ty) {
            return err(
                line,
                format!("{what} expects a reference of type REF TO data: '{dref}'"),
            );
        }
        Ok(slot)
    }

    /// Beschreibung eines Typs im Format der Laufzeit (`TypeDesc`). Versätze und Breiten sind 0; der Vergleich zur
    /// Laufzeit beachtet sie nicht. `None` für Typen ohne Beschreibung (Tabellen, Referenzen, `t` mit anderer Länge).
    pub(super) fn shape_of(&self, ty: Ty) -> Option<TypeDesc> {
        Some(match ty {
            Ty::Int => TypeDesc::Int4,
            Ty::Char(len, CharKind::C) => TypeDesc::Char { len },
            Ty::Char(len, CharKind::N) => TypeDesc::Num { len },
            Ty::Char(6, CharKind::T) => TypeDesc::Time,
            Ty::Date => TypeDesc::Date,
            Ty::Str => TypeDesc::Str,
            Ty::Packed { digits, scale } => TypeDesc::Dec { digits, scale },
            Ty::Struct(i) => {
                let mut components = Vec::new();
                for (name, field) in &self.layouts[i].fields {
                    components.push(Component {
                        name: name.clone(),
                        offset: 0,
                        ty: self.shape_of(*field)?,
                    });
                }
                TypeDesc::Struct {
                    width: 0,
                    components,
                }
            }
            Ty::Table(row) if !matches!(row, Elem::External(_)) => TypeDesc::Table {
                row: Box::new(self.shape_of(row.ty())?),
            },
            // Referenzen (Stufe 2): Ziel in Kleinbuchstaben
            Ty::Ref(c) => TypeDesc::Ref {
                target: self.classes[c].name.to_lowercase(),
            },
            Ty::Iface(i) => TypeDesc::Ref {
                target: self.ifaces[i].name.to_lowercase(),
            },
            ty if self.is_data_ref(ty) => TypeDesc::Ref {
                target: "data".into(),
            },
            _ => return None,
        })
    }

    /// JSON-Beschreibung eines Typs als Konstante im Programm (eine je Typ) und ihre Länge in Bytes.
    fn shape_const(&self, ty: Ty) -> Option<(PointerValue<'ctx>, u64)> {
        let json = serde_json::to_string(&self.shape_of(ty)?).ok()?;
        let name = shape_name(ty);
        let len = json.len() as u64;
        if let Some(global) = self.module.get_global(&name) {
            return Some((global.as_pointer_value(), len));
        }
        let constant = self.ctx.const_string(json.as_bytes(), false);
        let global = self.module.add_global(constant.get_type(), None, &name);
        global.set_initializer(&constant);
        global.set_constant(true);
        Some((global.as_pointer_value(), len))
    }

    /// Bedingung „Laufzeit-Tag hat den Aufbau von `ty`“. `None`, wenn der Typ keine Beschreibung hat.
    fn tag_matches(&self, tag: PointerValue<'ctx>, ty: Ty) -> CResult<Option<IntValue<'ctx>>> {
        let Some((json, len)) = self.shape_const(ty) else {
            return Ok(None);
        };
        let hit = self.call_int(
            self.rt.dyn_matches,
            &[tag.into(), json.into(), self.len(len as usize).into()],
        )?;
        Ok(Some(llvm(self.builder.build_int_compare(
            IntPredicate::NE,
            hit,
            self.i32t.const_zero(),
            "dyn_match",
        ))?))
    }

    /// Zeiger und Länge eines zeichenartigen Werts (Feld, Literal, String).
    fn char_units(
        &self,
        value: Val<'ctx>,
        what: &str,
        line: usize,
    ) -> CResult<(PointerValue<'ctx>, IntValue<'ctx>)> {
        match value {
            Val::Chars(p, n) => Ok((p, self.len(n))),
            Val::Str(h) => {
                let len_slot = llvm(self.alloca.build_alloca(self.i64t, "str_len"))?;
                let p = self.call_ptr(self.rt.str_units, &[h.into(), len_slot.into()])?;
                let n = llvm(
                    self.builder
                        .build_load(self.i64t, len_slot, "str_len_value"),
                )?
                .into_int_value();
                Ok((p, n))
            }
            _ => err(line, format!("{what} expects a character-like value")),
        }
    }

    /// `CREATE DATA dref TYPE (name)`: Die Laufzeit legt das Datenobjekt an. Ein unbekannter Name löst
    /// `CX_SY_CREATE_DATA_ERROR` aus; `dref` bleibt dann unverändert.
    pub(super) fn emit_create_data(
        &mut self,
        dref: &str,
        name: &Expr,
        table: bool,
        line: usize,
    ) -> CResult<()> {
        let slot = self.data_ref_slot(dref, "CREATE DATA", line)?;
        let (by_str, by_units) = if table {
            (self.rt.data_create_table_str, self.rt.data_create_table)
        } else {
            (self.rt.data_create_str, self.rt.data_create)
        };
        let object = match self.eval(name, line)? {
            Val::Str(h) => self.call_ptr(by_str, &[h.into()])?,
            other => {
                let (p, n) = self.char_units(other, "CREATE DATA ... TYPE (name)", line)?;
                self.call_ptr(by_units, &[p.into(), n.into()])?
            }
        };
        self.store_created(slot, object, line)
    }

    /// Speichert das neue Datenobjekt in der Referenz. Null (Typ unbekannt oder ungültig): `CX_SY_CREATE_DATA_ERROR`,
    /// die Referenz bleibt unverändert.
    fn store_created(
        &mut self,
        slot: PointerValue<'ctx>,
        object: PointerValue<'ctx>,
        line: usize,
    ) -> CResult<()> {
        let missing = llvm(self.builder.build_is_null(object, "create_data_unknown"))?;
        let raise = self.new_block("create_data_raise")?;
        let store = self.new_block("create_data_store")?;
        llvm(self.builder.build_conditional_branch(missing, raise, store))?;
        self.builder.position_at_end(raise);
        self.raise_builtin(CREATE_DATA_ERROR, line)?;
        self.builder.position_at_end(store);
        llvm(self.builder.build_store(slot, object))?;
        Ok(())
    }

    /// `CREATE DATA` mit einem Typ, den der Compiler kennt (Programmtyp, `LIKE`, `LENGTH` mit Zahl, `TYPE REF TO`,
    /// Stufe 2): Die Laufzeit baut das Datenobjekt aus der JSON-Beschreibung des Typs.
    pub(super) fn emit_create_data_shape(
        &mut self,
        dref: &str,
        ty: Ty,
        line: usize,
    ) -> CResult<()> {
        let slot = self.data_ref_slot(dref, "CREATE DATA", line)?;
        let Some((json, len)) = self.shape_const(ty) else {
            return err(
                line,
                "CREATE DATA with this type is not supported yet (no runtime description)",
            );
        };
        let object = self.call_ptr(
            self.rt.data_create_shape,
            &[json.into(), self.len(len as usize).into()],
        )?;
        llvm(self.builder.build_store(slot, object))?;
        Ok(())
    }

    /// `CREATE DATA dref TYPE c|n|p|(name) LENGTH len [DECIMALS dec]` mit Werten zur Laufzeit (Stufe 2).
    pub(super) fn emit_create_data_sized(
        &mut self,
        dref: &str,
        name: &Expr,
        length: Option<&Expr>,
        decimals: Option<&Expr>,
        line: usize,
    ) -> CResult<()> {
        let slot = self.data_ref_slot(dref, "CREATE DATA", line)?;
        let value = self.eval(name, line)?;
        let (p, n) = self.char_units(value, "CREATE DATA ... TYPE (name)", line)?;
        let size = |cg: &mut Self, e: Option<&Expr>| -> CResult<IntValue<'ctx>> {
            match e {
                Some(e) => {
                    let v = cg.int_operand(e, line)?;
                    llvm(cg.builder.build_int_s_extend(v, cg.i64t, "create_size"))
                }
                None => Ok(cg.i64t.const_all_ones()),
            }
        };
        let length = size(self, length)?;
        let decimals = size(self, decimals)?;
        let object = self.call_ptr(
            self.rt.data_create_sized,
            &[p.into(), n.into(), length.into(), decimals.into()],
        )?;
        self.store_created(slot, object, line)
    }

    /// Typen des Programms für dynamische Namen (Stufe 2): eine eigene Typtabelle, registriert vor der Typtabelle des
    /// Projekts. So findet `CREATE DATA ... TYPE (name)` lokale Typen vor dem DDIC.
    pub(super) fn emit_program_types(&self, types: &[(String, Ty)]) -> CResult<()> {
        let described: std::collections::BTreeMap<String, TypeDesc> = types
            .iter()
            .filter_map(|(name, ty)| Some((name.to_lowercase(), self.shape_of(*ty)?)))
            .collect();
        if described.is_empty() {
            return Ok(());
        }
        let table = abap_rt::typeinfo::TypeTable {
            version: abap_rt::typeinfo::TABLE_VERSION,
            types: described,
        };
        let text = serde_json::to_string(&table).map_err(|e| CompileError {
            line: 0,
            message: format!("internal error: program types: {e}"),
        })?;
        let constant = self.ctx.const_string(text.as_bytes(), false);
        let global = self
            .module
            .add_global(constant.get_type(), None, "abap_program_types");
        global.set_initializer(&constant);
        global.set_constant(true);
        let len = self.i64t.const_int(text.len() as u64, false);
        self.call_void(
            self.rt.type_register,
            &[global.as_pointer_value().into(), len.into()],
        )
    }

    /// Löst eine Ausnahme der eingebauten Klasse `class` aus (ohne Konstruktor). Der Block endet danach.
    fn raise_builtin(&mut self, class: &str, line: usize) -> CResult<()> {
        let Some(index) = self.classes.iter().position(|c| c.name == class) else {
            return err(
                line,
                format!("internal error: built-in class '{class}' is missing"),
            );
        };
        let object = self.new_object(index)?;
        self.call_void(
            self.rt.exception_raise,
            &[
                object.into(),
                self.i64t.const_int(index as u64 + 1, false).into(),
            ],
        )?;
        self.propagate_exception()
    }

    /// Setzt ein Feldsymbol auf `data` mit dem Laufzeit-Tag `tag`. Ein typisiertes Feldsymbol prüft den Aufbau zur
    /// Laufzeit; bei Ungleichheit ist das ein Laufzeitfehler wie bei `ASSIGN` mit falschem Typ.
    fn assign_runtime_target(
        &mut self,
        fs: &str,
        data: PointerValue<'ctx>,
        tag: PointerValue<'ctx>,
        line: usize,
    ) -> CResult<()> {
        let target = self.var(fs, line)?.clone();
        if !target.fs {
            return err(line, format!("ASSIGN target '{fs}' is not a field symbol"));
        }
        if target.ty == Ty::Dynamic {
            let Some(tag_slot) = target.tag else {
                return err(line, format!("Field symbol '{fs}' has no type tag"));
            };
            llvm(self.builder.build_store(target.slot, data))?;
            llvm(self.builder.build_store(tag_slot, tag))?;
            return Ok(());
        }
        let Some(same) = self.tag_matches(tag, target.ty)? else {
            return err(
                line,
                format!("ASSIGN of dynamically created data to field symbol '{fs}' of this type is not supported yet"),
            );
        };
        let ok = self.new_block("dyn_assign_ok")?;
        let bad = self.new_block("dyn_assign_mismatch")?;
        llvm(self.builder.build_conditional_branch(same, ok, bad))?;
        self.builder.position_at_end(bad);
        self.call_void(self.rt.type_mismatch, &[])?;
        llvm(self.builder.build_unreachable())?;
        self.builder.position_at_end(ok);
        llvm(self.builder.build_store(target.slot, data))?;
        Ok(())
    }

    /// `ASSIGN dref->* TO <fs>`. Initiale Referenz: `SY-SUBRC` 4, das Feldsymbol bleibt (Annahme A2 in FR-032).
    pub(super) fn emit_assign_deref(&mut self, fs: &str, dref: &str, line: usize) -> CResult<()> {
        let slot = self.data_ref_slot(dref, "ASSIGN dref->*", line)?;
        let object = llvm(self.builder.build_load(self.ptrt, slot, "dref"))?.into_pointer_value();
        let initial = llvm(self.builder.build_is_null(object, "dref_initial"))?;
        let empty = self.new_block("deref_initial")?;
        let bound = self.new_block("deref_bound")?;
        let end = self.new_block("deref_end")?;
        llvm(self.builder.build_conditional_branch(initial, empty, bound))?;
        self.builder.position_at_end(empty);
        self.set_sy_subrc(self.i32t.const_int(4, false))?;
        llvm(self.builder.build_unconditional_branch(end))?;
        self.builder.position_at_end(bound);
        // DataObject { data, tag }
        let object_ty = self
            .ctx
            .struct_type(&[self.ptrt.into(), self.ptrt.into()], false);
        let data_field = llvm(
            self.builder
                .build_struct_gep(object_ty, object, 0, "dref_data"),
        )?;
        let tag_field = llvm(
            self.builder
                .build_struct_gep(object_ty, object, 1, "dref_tag"),
        )?;
        let data =
            llvm(self.builder.build_load(self.ptrt, data_field, "data"))?.into_pointer_value();
        let tag = llvm(self.builder.build_load(self.ptrt, tag_field, "tag"))?.into_pointer_value();
        self.assign_runtime_target(fs, data, tag, line)?;
        self.set_sy_subrc(self.i32t.const_zero())?;
        llvm(self.builder.build_unconditional_branch(end))?;
        self.builder.position_at_end(end);
        Ok(())
    }

    /// Slot einer Datenreferenz (`TYPE REF TO data`) mit diesem Namen, sonst `None` (Teil 4).
    pub(super) fn data_ref_slot_of(&self, name: &str) -> Option<PointerValue<'ctx>> {
        let (slot, ty) = self.data(name, 0).ok()?;
        self.is_data_ref(ty).then_some(slot)
    }

    /// Wert (Zeiger auf das Datenobjekt der Laufzeit) einer Datenreferenz in `e`, sonst `None`.
    pub(super) fn data_ref_value(&self, e: &Expr) -> CResult<Option<PointerValue<'ctx>>> {
        let Expr::Var(name) = e else {
            return Ok(None);
        };
        let Some(slot) = self.data_ref_slot_of(name) else {
            return Ok(None);
        };
        Ok(Some(
            llvm(self.builder.build_load(self.ptrt, slot, "dref_value"))?.into_pointer_value(),
        ))
    }

    /// `dref = wert` mit einer Datenreferenz als Ziel: nur eine andere Datenreferenz ist zulässig (Teil 4).
    pub(super) fn emit_data_ref_assign(
        &mut self,
        slot: PointerValue<'ctx>,
        value: &Expr,
        line: usize,
    ) -> CResult<()> {
        let Some(object) = self.data_ref_value(value)? else {
            return err(
                line,
                "assignment to a data reference expects a data reference (REF TO data) or REF #( )",
            );
        };
        llvm(self.builder.build_store(slot, object))?;
        Ok(())
    }

    /// `GET REFERENCE OF source INTO dref` (Teil 4): Datenobjekt der Laufzeit mit Zeiger auf `source` und dessen Typ.
    pub(super) fn emit_get_reference(
        &mut self,
        dref: &str,
        source: &str,
        line: usize,
    ) -> CResult<()> {
        let slot = self.data_ref_slot(dref, "GET REFERENCE", line)?;
        let symbol = self.var(source, line).ok().cloned();
        let object = match symbol {
            Some(v) if v.fs && v.ty == Ty::Dynamic && !self.fs_override.contains_key(source) => {
                let Some(tag_slot) = v.tag else {
                    return err(line, format!("Field symbol '{source}' has no type tag"));
                };
                let data = llvm(self.builder.build_load(self.ptrt, v.slot, "ref_data"))?
                    .into_pointer_value();
                let tag = llvm(self.builder.build_load(self.ptrt, tag_slot, "ref_tag"))?
                    .into_pointer_value();
                self.call_ptr(self.rt.data_wrap_tag, &[data.into(), tag.into()])?
            }
            _ => {
                let (data, ty) = self.data(source, line)?;
                let Some((json, len)) = self.shape_const(ty) else {
                    return err(
                        line,
                        format!("GET REFERENCE OF '{source}' is not supported for this type yet"),
                    );
                };
                self.call_ptr(
                    self.rt.data_wrap,
                    &[data.into(), json.into(), self.len(len as usize).into()],
                )?
            }
        };
        llvm(self.builder.build_store(slot, object))?;
        Ok(())
    }

    /// Geprüfter Zugriff (Teil 4): `inner` setzt ein verborgenes Feldsymbol. Scheitert es, folgt ein Laufzeitfehler,
    /// sonst bekommt `SY-SUBRC` seinen Wert von vorher zurück.
    pub(super) fn emit_guarded(&mut self, inner: &Stmt, kind: i32, _line: usize) -> CResult<()> {
        let subrc = self.sy_slot("sy-subrc")?;
        let saved = llvm(self.builder.build_load(self.i32t, subrc, "saved_subrc"))?;
        self.emit_stmt_dispatch(inner)?;
        let rc = llvm(self.builder.build_load(self.i32t, subrc, "guard_subrc"))?.into_int_value();
        let failed = llvm(self.builder.build_int_compare(
            IntPredicate::NE,
            rc,
            self.i32t.const_zero(),
            "guard_failed",
        ))?;
        let fail = self.new_block("guard_fail")?;
        let ok = self.new_block("guard_ok")?;
        llvm(self.builder.build_conditional_branch(failed, fail, ok))?;
        self.builder.position_at_end(fail);
        self.call_void(
            self.rt.dyn_access_error,
            &[self.i32t.const_int(kind as u64, false).into()],
        )?;
        llvm(self.builder.build_unreachable())?;
        self.builder.position_at_end(ok);
        llvm(self.builder.build_store(subrc, saved))?;
        Ok(())
    }

    /// Feldsymbol ohne festen Typ, dessen Typ in dieser Anweisung offen ist.
    pub(super) fn is_open_fs(&self, name: &str) -> bool {
        self.var(name, 0)
            .is_ok_and(|v| v.fs && v.ty == Ty::Dynamic && !self.fs_resolved(name))
    }

    /// Feldsymbol ohne festen Typ, dessen Typ im aktuellen Zweig feststeht: Typ des Codegens, gelesener Wert oder
    /// Laufzeit-Tabelle.
    pub(super) fn fs_resolved(&self, name: &str) -> bool {
        self.fs_override.contains_key(name)
            || self.fs_values.contains_key(name)
            || self.fs_tables.contains_key(name)
    }

    /// `ASSIGN COMPONENT` mit einer Struktur in einem Feldsymbol ohne festen Typ. Ein Laufzeit-Tag geht über die
    /// Laufzeit, ein Tag des Codegens über die Zweige der Typwelt wie bisher.
    pub(super) fn emit_assign_component_open(&mut self, structure: &str, s: &Stmt) -> CResult<()> {
        if self.dyn_candidates.is_empty() {
            return self.emit_specialized(structure, s);
        }
        let (component, target, line) = match s {
            Stmt::AssignComponent {
                component,
                target,
                line,
                ..
            } => (Expr::Lit(component.clone()), target, *line),
            Stmt::AssignComponentDyn {
                component,
                target,
                line,
                ..
            } => (component.clone(), target, *line),
            _ => return err(0, "internal error: ASSIGN COMPONENT expected"),
        };
        let symbol = self.var(structure, line)?.clone();
        let Some(tag_slot) = symbol.tag else {
            return err(line, format!("Field symbol '{structure}' has no type tag"));
        };
        let tag =
            llvm(self.builder.build_load(self.ptrt, tag_slot, "struct_tag"))?.into_pointer_value();
        let kind = self.call_int(self.rt.dyn_kind, &[tag.into()])?;
        let runtime = llvm(self.builder.build_int_compare(
            IntPredicate::SGE,
            kind,
            self.i32t.const_zero(),
            "runtime_tag",
        ))?;
        let rt_block = self.new_block("component_runtime")?;
        let static_block = self.new_block("component_static")?;
        let end = self.new_block("component_end")?;
        llvm(
            self.builder
                .build_conditional_branch(runtime, rt_block, static_block),
        )?;

        self.builder.position_at_end(rt_block);
        let data = llvm(
            self.builder
                .build_load(self.ptrt, symbol.slot, "struct_data"),
        )?
        .into_pointer_value();
        let (name_ptr, name_len, index) = match self.eval(&component, line)? {
            Val::Int(i) => (
                self.ptrt.const_null(),
                self.len(0),
                llvm(
                    self.builder
                        .build_int_s_extend(i, self.i64t, "component_index"),
                )?,
            ),
            other => {
                let (p, n) = self.char_units(other, "ASSIGN COMPONENT", line)?;
                (p, n, self.i64t.const_all_ones())
            }
        };
        let out_data = llvm(self.alloca.build_alloca(self.ptrt, "component_data"))?;
        let out_tag = llvm(self.alloca.build_alloca(self.ptrt, "component_tag"))?;
        let rc = self.call_int(
            self.rt.dyn_component,
            &[
                data.into(),
                tag.into(),
                name_ptr.into(),
                name_len.into(),
                index.into(),
                out_data.into(),
                out_tag.into(),
            ],
        )?;
        let found = llvm(self.builder.build_int_compare(
            IntPredicate::EQ,
            rc,
            self.i32t.const_int(COMPONENT_FOUND, false),
            "component_found",
        ))?;
        let hit = self.new_block("component_hit")?;
        let miss = self.new_block("component_miss")?;
        llvm(self.builder.build_conditional_branch(found, hit, miss))?;
        self.builder.position_at_end(miss);
        self.set_sy_subrc(self.i32t.const_int(COMPONENT_NOT_FOUND, false))?;
        llvm(self.builder.build_unconditional_branch(end))?;
        self.builder.position_at_end(hit);
        let component_data = llvm(self.builder.build_load(
            self.ptrt,
            out_data,
            "component_data_value",
        ))?
        .into_pointer_value();
        let component_tag = llvm(self.builder.build_load(
            self.ptrt,
            out_tag,
            "component_tag_value",
        ))?
        .into_pointer_value();
        self.assign_runtime_target(target, component_data, component_tag, line)?;
        self.set_sy_subrc(self.i32t.const_zero())?;
        llvm(self.builder.build_unconditional_branch(end))?;

        // Tag des Codegens: nur Strukturen der Typwelt kommen in Frage, sonst Laufzeitfehler wie bei ASSIGN
        self.builder.position_at_end(static_block);
        let mut branches = Branches::default();
        let structures: Vec<Ty> = self
            .dynamic_types
            .iter()
            .copied()
            .filter(|t| matches!(t, Ty::Struct(_)))
            .collect();
        for ty in structures {
            let want = self.type_descriptor(ty, line)?;
            let t = llvm(self.builder.build_ptr_to_int(tag, self.i64t, "spec_t"))?;
            let w = llvm(self.builder.build_ptr_to_int(want, self.i64t, "spec_w"))?;
            let eq = llvm(
                self.builder
                    .build_int_compare(IntPredicate::EQ, t, w, "spec_eq"),
            )?;
            self.emit_typed_branch(structure, ty, s, eq, tag, end, &mut branches, None)?;
        }
        self.call_void(self.rt.type_mismatch, &[])?;
        llvm(self.builder.build_unreachable())?;
        self.builder.position_at_end(end);
        branches.result()
    }

    /// `ASSIGN COMPONENT` mit Name oder Position aus einem Ausdruck auf eine Struktur mit festem Typ. Die Komponente
    /// wird zur Laufzeit gesucht; nicht gefunden: `SY-SUBRC` 4.
    pub(super) fn emit_assign_component_dyn_static(
        &mut self,
        component: &Expr,
        structure: &str,
        target: &str,
        line: usize,
    ) -> CResult<()> {
        let (base, ty) = self.data(structure, line)?;
        let Ty::Struct(index) = ty else {
            return err(
                line,
                format!("'{structure}' is not a statically known structure"),
            );
        };
        let target_symbol = self.var(target, line)?.clone();
        if !target_symbol.fs {
            return err(
                line,
                format!("ASSIGN target '{target}' is not a field symbol"),
            );
        }
        let layout = self.layouts[index].clone();
        let value = self.eval(component, line)?;
        let end = self.new_block("component_end")?;
        // Kandidaten: Position 0 ist die ganze Struktur (Annahme A3), dann die Komponenten
        let mut choices: Vec<(Option<usize>, Ty)> = vec![(None, ty)];
        choices.extend(
            layout
                .fields
                .iter()
                .enumerate()
                .map(|(k, (_, t))| (Some(k), *t)),
        );
        for (position, (field, field_ty)) in choices.into_iter().enumerate() {
            let condition = match (&value, field) {
                (Val::Int(i), _) => llvm(self.builder.build_int_compare(
                    IntPredicate::EQ,
                    *i,
                    self.i32t.const_int(position as u64, false),
                    "component_position",
                ))?,
                (_, None) => continue,
                (other, Some(k)) => {
                    let (p, n) = self.char_units(*other, "ASSIGN COMPONENT", line)?;
                    let field_name = &layout.fields[k].0;
                    let eq = self.call_int(
                        self.rt.dyn_name_eq,
                        &[
                            p.into(),
                            n.into(),
                            self.lit(field_name).into(),
                            self.len(field_name.encode_utf16().count()).into(),
                        ],
                    )?;
                    llvm(self.builder.build_int_compare(
                        IntPredicate::NE,
                        eq,
                        self.i32t.const_zero(),
                        "component_name",
                    ))?
                }
            };
            let hit = self.new_block("component_hit")?;
            let next = self.new_block("component_next")?;
            llvm(self.builder.build_conditional_branch(condition, hit, next))?;
            self.builder.position_at_end(hit);
            let pointer = match field {
                None => base,
                Some(k) => {
                    llvm(
                        self.builder
                            .build_struct_gep(layout.st, base, k as u32, "component"),
                    )?
                }
            };
            let compatible = target_symbol.ty == Ty::Dynamic || target_symbol.ty == field_ty;
            if compatible {
                if let (Ty::Dynamic, Some(tag_slot)) = (target_symbol.ty, target_symbol.tag) {
                    match self.type_descriptor(field_ty, line) {
                        Ok(descriptor) => {
                            llvm(self.builder.build_store(tag_slot, descriptor))?;
                        }
                        Err(_) => {
                            self.call_void(self.rt.type_mismatch, &[])?;
                            llvm(self.builder.build_unreachable())?;
                            self.builder.position_at_end(next);
                            continue;
                        }
                    }
                }
                llvm(self.builder.build_store(target_symbol.slot, pointer))?;
                self.set_sy_subrc(self.i32t.const_zero())?;
                llvm(self.builder.build_unconditional_branch(end))?;
            } else {
                self.call_void(self.rt.type_mismatch, &[])?;
                llvm(self.builder.build_unreachable())?;
            }
            self.builder.position_at_end(next);
        }
        self.set_sy_subrc(self.i32t.const_int(COMPONENT_NOT_FOUND, false))?;
        llvm(self.builder.build_unconditional_branch(end))?;
        self.builder.position_at_end(end);
        Ok(())
    }

    fn snapshot(&self) -> Snapshot<'ctx> {
        let blocks = self
            .builder
            .get_insert_block()
            .and_then(|b| b.get_parent())
            .map(|f| f.get_basic_blocks())
            .unwrap_or_default();
        Snapshot {
            errors: self.errors.len(),
            loops: self.loops.len(),
            marks: self.stmt_marks.len(),
            exception_target: self.exception_target,
            exception_loop_depth: self.exception_loop_depth,
            blocks,
        }
    }

    /// Nimmt einen gescheiterten Zweig zurück: Fehler und Zustand wie vorher, neue offene Blöcke enden mit
    /// `unreachable` (sie haben keinen Vorgänger mehr, siehe `emit_runtime_fallback`).
    fn discard(&mut self, snapshot: Snapshot<'ctx>, function: FunctionValue<'ctx>) -> CResult<()> {
        self.errors.truncate(snapshot.errors);
        self.loops.truncate(snapshot.loops);
        self.stmt_marks.truncate(snapshot.marks);
        self.exception_target = snapshot.exception_target;
        self.exception_loop_depth = snapshot.exception_loop_depth;
        for block in function.get_basic_blocks() {
            if !snapshot.blocks.contains(&block) && block.get_terminator().is_none() {
                self.builder.position_at_end(block);
                llvm(self.builder.build_unreachable())?;
            }
        }
        Ok(())
    }

    /// Übersetzungsversuch in eigenen Blöcken, ausgehend vom leeren Block `hit`. Erfolg: Sprung nach `end`, Ergebnis
    /// `None`. Fehler: Der Versuch wird zurückgenommen, der Builder steht wieder am Ende des leeren Blocks `hit`, das
    /// Ergebnis ist der erste Fehler.
    fn attempt(
        &mut self,
        hit: BasicBlock<'ctx>,
        end: BasicBlock<'ctx>,
        build: &mut dyn FnMut(&mut Self) -> CResult<()>,
    ) -> CResult<Option<CompileError>> {
        let function = hit.get_parent().ok_or_else(|| CompileError {
            line: 0,
            message: "internal error: no current function".into(),
        })?;
        let snapshot = self.snapshot();
        let body = self.new_block("fs_spec_body")?;
        self.builder.position_at_end(hit);
        let enter = llvm(self.builder.build_unconditional_branch(body))?;
        self.builder.position_at_end(body);
        let result = build(self);
        let collected = self.errors.get(snapshot.errors).cloned();
        match result.err().or(collected) {
            None => {
                self.br_if_open(end)?;
                Ok(None)
            }
            Some(error) => {
                self.discard(snapshot, function)?;
                enter.erase_from_basic_block();
                self.builder.position_at_end(hit);
                Ok(Some(error))
            }
        }
    }

    /// Ein Zweig einer Anweisung mit Feldsymbol ohne festen Typ: Bei `condition` läuft die Anweisung mit dem Typ `ty`.
    /// Die Anweisung entsteht in eigenen Blöcken. Ist sie für diesen Typ nicht übersetzbar, wird der Zweig
    /// zurückgenommen; zur Laufzeit geht es dann in `fallback` weiter, ohne `fallback` endet er mit einem Fehler
    /// (`abap_rt_dyn_unsupported`). Danach steht der Builder im Block für den nächsten Zweig.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn emit_typed_branch(
        &mut self,
        name: &str,
        ty: Ty,
        s: &Stmt,
        condition: IntValue<'ctx>,
        tag: PointerValue<'ctx>,
        end: BasicBlock<'ctx>,
        branches: &mut Branches,
        fallback: Option<BasicBlock<'ctx>>,
    ) -> CResult<()> {
        let hit = self.new_block("fs_spec_hit")?;
        let next = self.new_block("fs_spec_next")?;
        llvm(self.builder.build_conditional_branch(condition, hit, next))?;
        let failed = self.attempt(hit, end, &mut |cg| {
            cg.fs_override.insert(name.to_string(), ty);
            let result = cg.emit_stmt_dispatch(s);
            cg.fs_override.remove(name);
            result
        })?;
        match failed {
            None => branches.succeeded = true,
            Some(error) => {
                match fallback {
                    Some(block) => {
                        llvm(self.builder.build_unconditional_branch(block))?;
                    }
                    None => {
                        self.call_void(self.rt.dyn_unsupported, &[tag.into()])?;
                        llvm(self.builder.build_unreachable())?;
                    }
                }
                branches.first_error.get_or_insert(error);
            }
        }
        self.builder.position_at_end(next);
        Ok(())
    }

    /// Wert eines Laufzeit-Datenobjekts für `eval`, gelesen nach `mode`.
    fn dyn_read(
        &mut self,
        mode: ReadMode,
        data: PointerValue<'ctx>,
        tag: PointerValue<'ctx>,
    ) -> CResult<Val<'ctx>> {
        Ok(match mode {
            ReadMode::Int => Val::Int(
                llvm(self.builder.build_load(self.i32t, data, "dyn_int"))?.into_int_value(),
            ),
            ReadMode::Dec => {
                Val::Dec(self.call_ptr(self.rt.dyn_to_dec, &[data.into(), tag.into()])?)
            }
            ReadMode::Str => {
                Val::Str(self.call_ptr(self.rt.dyn_to_str, &[data.into(), tag.into()])?)
            }
        })
    }

    /// Zuweisung an ein Laufzeit-Datenobjekt nach den Umwandlungsregeln der Laufzeit.
    fn dyn_store(
        &mut self,
        data: PointerValue<'ctx>,
        tag: PointerValue<'ctx>,
        value: Val<'ctx>,
        line: usize,
    ) -> CResult<()> {
        match value {
            Val::Int(i) => {
                self.call_void(self.rt.dyn_store_int, &[data.into(), tag.into(), i.into()])
            }
            Val::Dec(h) => {
                self.call_void(self.rt.dyn_store_dec, &[data.into(), tag.into(), h.into()])
            }
            Val::Str(h) => {
                self.call_void(self.rt.dyn_store_str, &[data.into(), tag.into(), h.into()])
            }
            Val::Chars(p, n) => self.call_void(
                self.rt.dyn_store_chars,
                &[data.into(), tag.into(), p.into(), self.len(n).into()],
            ),
            _ => err(
                line,
                "Only elementary values can be assigned to data created by CREATE DATA",
            ),
        }
    }

    /// Anweisung für ein Laufzeit-Tag ohne gleichen Typ im Programm. Das Feldsymbol wird vorab nach `mode` gelesen
    /// (`fs_values`); eine Zuweisung an das Feldsymbol schreibt über die Laufzeit. Eine reine Zuweisung, deren Wert das
    /// Feldsymbol nicht liest, liest es nicht vorab.
    fn emit_generic_stmt(
        &mut self,
        name: &str,
        s: &Stmt,
        mode: ReadMode,
        data: PointerValue<'ctx>,
        tag: PointerValue<'ctx>,
    ) -> CResult<()> {
        let mention = format!("\"{name}\"");
        let assign = match s {
            Stmt::Assign {
                target: Target::Var(v),
                value,
                line,
            } if v == name => Some((value, *line)),
            _ => None,
        };
        let reads = assign.is_none_or(|(value, _)| format!("{value:?}").contains(&mention));
        if reads {
            let value = self.dyn_read(mode, data, tag)?;
            self.fs_values.insert(name.to_string(), value);
        }
        let result = match assign {
            Some((value, line)) => self
                .eval(value, line)
                .and_then(|v| self.dyn_store(data, tag, v, line)),
            None => self.emit_stmt_dispatch(s),
        };
        self.fs_values.remove(name);
        result
    }

    /// Zweig für eine Laufzeit-Tabelle (FR-032, Stufe 2): `LOOP`, `APPEND`, `READ TABLE`, `DESCRIBE` über die Laufzeit,
    /// andere Anweisungen mit `lines( <fs> )`. Danach steht der Builder im Block für die übrigen Arten.
    fn emit_table_branch(
        &mut self,
        name: &str,
        s: &Stmt,
        data: PointerValue<'ctx>,
        tag: PointerValue<'ctx>,
        end: BasicBlock<'ctx>,
        branches: &mut Branches,
    ) -> CResult<()> {
        let kind = self.call_int(self.rt.dyn_kind, &[tag.into()])?;
        let is_table = llvm(self.builder.build_int_compare(
            IntPredicate::EQ,
            kind,
            self.i32t.const_int(KIND_TABLE as u64, true),
            "dyn_is_table",
        ))?;
        let hit = self.new_block("dyn_table_hit")?;
        let next = self.new_block("dyn_table_next")?;
        llvm(self.builder.build_conditional_branch(is_table, hit, next))?;
        let failed = self.attempt(hit, end, &mut |cg| cg.emit_table_stmt(name, s, data, tag))?;
        match failed {
            None => branches.succeeded = true,
            Some(error) => {
                self.call_void(self.rt.dyn_unsupported, &[tag.into()])?;
                llvm(self.builder.build_unreachable())?;
                branches.first_error.get_or_insert(error);
            }
        }
        self.builder.position_at_end(next);
        Ok(())
    }

    /// Anweisung auf einer Laufzeit-Tabelle im Feldsymbol `name`.
    fn emit_table_stmt(
        &mut self,
        name: &str,
        s: &Stmt,
        data: PointerValue<'ctx>,
        tag: PointerValue<'ctx>,
    ) -> CResult<()> {
        let handle =
            llvm(self.builder.build_load(self.ptrt, data, "dyn_table"))?.into_pointer_value();
        let row_tag = self.call_ptr(self.rt.dyn_row_tag, &[tag.into()])?;
        match s {
            Stmt::Loop {
                table,
                target,
                filter,
                body,
                line,
            } if table == name => {
                if filter.is_some() {
                    return err(
                        *line,
                        "LOOP ... WHERE on a table created by CREATE DATA is not supported yet",
                    );
                }
                self.emit_row_loop(handle, body, &mut |cg, row, _| {
                    cg.enter_runtime_row(row, row_tag, target, *line)
                })
            }
            Stmt::Append {
                table: Target::Var(table),
                value,
                line,
            } if table == name => {
                let row =
                    self.call_ptr(self.rt.dyn_table_append_initial, &[data.into(), tag.into()])?;
                match value {
                    Some(value) => {
                        let v = self.eval(value, *line)?;
                        self.store_runtime_row(row, row_tag, v, *line)
                    }
                    None => Ok(()),
                }
            }
            Stmt::ReadTable {
                table,
                target,
                index,
                line,
            } if table == name => {
                let index = self.int_operand(index, *line)?;
                let index = llvm(
                    self.builder
                        .build_int_s_extend(index, self.i64t, "read_index"),
                )?;
                let zero_based = llvm(self.builder.build_int_sub(
                    index,
                    self.i64t.const_int(1, false),
                    "read_index0",
                ))?;
                let row = self.call_ptr(self.rt.table_row, &[handle.into(), zero_based.into()])?;
                let missing = llvm(self.builder.build_is_null(row, "read_missing"))?;
                let found = self.new_block("read_found")?;
                let not_found = self.new_block("read_not_found")?;
                let done = self.new_block("read_done")?;
                llvm(
                    self.builder
                        .build_conditional_branch(missing, not_found, found),
                )?;
                self.builder.position_at_end(not_found);
                self.set_sy_subrc(self.i32t.const_int(4, false))?;
                llvm(self.builder.build_unconditional_branch(done))?;
                self.builder.position_at_end(found);
                self.assign_runtime_target(target, row, row_tag, *line)?;
                self.set_sy_subrc(self.i32t.const_zero())?;
                llvm(self.builder.build_unconditional_branch(done))?;
                self.builder.position_at_end(done);
                Ok(())
            }
            Stmt::Describe {
                table,
                target,
                line,
            } if table == name => {
                let n = self.call_int(self.rt.table_count, &[handle.into()])?;
                let n32 = llvm(self.builder.build_int_truncate(n, self.i32t, "lines"))?;
                let (p, ty) = self.data(target, *line)?;
                if ty != Ty::Int {
                    return err(
                        *line,
                        format!("DESCRIBE LINES expects an integer field: '{target}'"),
                    );
                }
                llvm(self.builder.build_store(p, n32))?;
                Ok(())
            }
            _ => {
                self.fs_tables.insert(name.to_string(), handle);
                let result = self.emit_stmt_dispatch(s);
                self.fs_tables.remove(name);
                result
            }
        }
    }

    /// Ziel einer Zeile aus einer Laufzeit-Tabelle: Feldsymbol (Zeiger und Laufzeit-Tag) oder Arbeitsbereich gleichen
    /// Aufbaus (sonst Laufzeitfehler `CASTING`).
    fn enter_runtime_row(
        &mut self,
        row: PointerValue<'ctx>,
        row_tag: PointerValue<'ctx>,
        target: &LoopTarget,
        line: usize,
    ) -> CResult<()> {
        match target {
            LoopTarget::Assigning(fs) => self.assign_runtime_target(fs, row, row_tag, line),
            LoopTarget::Into(wa) => {
                let (wp, wty) = self.data(wa, line)?;
                self.check_runtime_shape(row_tag, wty, wa, line)?;
                let v = self.load_val(row, wty, line)?;
                let dst = self.dest_of(wty, wp, line)?;
                self.store(dst, v, line)
            }
        }
    }

    /// Neue Zeile einer Laufzeit-Tabelle füllen: Struktur gleichen Aufbaus als Ganzes, elementare Werte nach den
    /// Umwandlungsregeln der Laufzeit.
    fn store_runtime_row(
        &mut self,
        row: PointerValue<'ctx>,
        row_tag: PointerValue<'ctx>,
        value: Val<'ctx>,
        line: usize,
    ) -> CResult<()> {
        match value {
            Val::Mem(_, i) => {
                self.check_runtime_shape(row_tag, Ty::Struct(i), "work area", line)?;
                let dst = self.dest_of(Ty::Struct(i), row, line)?;
                self.store(dst, value, line)
            }
            other => self.dyn_store(row, row_tag, other, line),
        }
    }

    /// Laufzeitfehler `CASTING`, wenn das Laufzeit-Tag nicht den Aufbau von `ty` hat.
    fn check_runtime_shape(
        &mut self,
        tag: PointerValue<'ctx>,
        ty: Ty,
        what: &str,
        line: usize,
    ) -> CResult<()> {
        let Some(same) = self.tag_matches(tag, ty)? else {
            return err(
                line,
                format!("'{what}' cannot take a line of a table created by CREATE DATA"),
            );
        };
        let ok = self.new_block("dyn_shape_ok")?;
        let bad = self.new_block("dyn_shape_mismatch")?;
        llvm(self.builder.build_conditional_branch(same, ok, bad))?;
        self.builder.position_at_end(bad);
        self.call_void(self.rt.type_mismatch, &[])?;
        llvm(self.builder.build_unreachable())?;
        self.builder.position_at_end(ok);
        Ok(())
    }

    /// Zweige nach der Art des Laufzeit-Tags. Je Art werden die Lesarten der Reihe nach versucht (zur
    /// Übersetzungszeit); die erste übersetzbare gilt. Schleifen, die ihre Bedingung wiederholt prüfen, sind
    /// ausgenommen: Der vorab gelesene Wert wäre dort veraltet.
    fn emit_generic_branches(
        &mut self,
        name: &str,
        s: &Stmt,
        data: PointerValue<'ctx>,
        tag: PointerValue<'ctx>,
        end: BasicBlock<'ctx>,
        branches: &mut Branches,
    ) -> CResult<()> {
        self.emit_table_branch(name, s, data, tag, end, branches)?;
        if !matches!(
            s,
            Stmt::While { .. } | Stmt::Loop { .. } | Stmt::SqlLoop { .. }
        ) {
            let kind = self.call_int(self.rt.dyn_kind, &[tag.into()])?;
            for (kinds, modes) in GENERIC_GROUPS {
                let mut condition = self.ctx.bool_type().const_zero();
                for k in *kinds {
                    let eq = llvm(self.builder.build_int_compare(
                        IntPredicate::EQ,
                        kind,
                        self.i32t.const_int(*k as u64, true),
                        "dyn_kind_eq",
                    ))?;
                    condition = llvm(self.builder.build_or(condition, eq, "dyn_kind_any"))?;
                }
                let hit = self.new_block("dyn_generic_hit")?;
                let next = self.new_block("dyn_generic_next")?;
                llvm(self.builder.build_conditional_branch(condition, hit, next))?;
                let mut done = false;
                for mode in *modes {
                    let failed = self.attempt(hit, end, &mut |cg| {
                        cg.emit_generic_stmt(name, s, *mode, data, tag)
                    })?;
                    match failed {
                        None => {
                            done = true;
                            break;
                        }
                        Some(error) => {
                            branches.first_error.get_or_insert(error);
                        }
                    }
                }
                if done {
                    branches.succeeded = true;
                } else {
                    self.call_void(self.rt.dyn_unsupported, &[tag.into()])?;
                    llvm(self.builder.build_unreachable())?;
                }
                self.builder.position_at_end(next);
            }
        }
        self.call_void(self.rt.dyn_unsupported, &[tag.into()])?;
        llvm(self.builder.build_unreachable())?;
        Ok(())
    }

    /// Nach den Zweigen der Typwelt (Tags des Codegens): Zweige für Laufzeit-Tags. Je Typ der Typwelt mit gleichem
    /// Aufbau die übersetzte Anweisung; danach `WRITE` und `CLEAR` über die Laufzeit, sonst ein Laufzeitfehler. Ein Tag
    /// des Codegens, das keinem Zweig entspricht, ergibt den bisherigen Laufzeitfehler (`CASTING`).
    pub(super) fn emit_runtime_fallback(
        &mut self,
        name: &str,
        s: &Stmt,
        tag: PointerValue<'ctx>,
        end: BasicBlock<'ctx>,
        branches: &mut Branches,
    ) -> CResult<()> {
        // Ist die Anweisung für einen Typ gleichen Aufbaus nicht übersetzbar, gelten die Regeln der Laufzeit
        let generic = self.new_block("dyn_generic")?;
        // LOOP und READ auf eine Tabelle gehen immer über die Laufzeit: Die Zeile bekommt so ein Laufzeit-Tag, das die
        // Anweisungen im Rumpf kennen (ein Tag des Codegens nur, wenn sein Typ zur Typwelt der Feldsymbole gehört)
        let row_access =
            matches!(s, Stmt::Loop { table, .. } | Stmt::ReadTable { table, .. } if table == name);
        let candidates = if row_access {
            Vec::new()
        } else {
            self.dyn_candidates.clone()
        };
        for ty in candidates {
            let Some(same) = self.tag_matches(tag, ty)? else {
                continue;
            };
            self.emit_typed_branch(name, ty, s, same, tag, end, branches, Some(generic))?;
        }
        llvm(self.builder.build_unconditional_branch(generic))?;
        self.builder.position_at_end(generic);
        let symbol = self.var(name, 0)?.clone();
        let data =
            llvm(self.builder.build_load(self.ptrt, symbol.slot, "dyn_data"))?.into_pointer_value();
        match s {
            Stmt::Write {
                newline,
                value: Some(Expr::Var(v)),
                conversion: None,
                ..
            } if v == name => {
                if *newline {
                    self.call_void(self.rt.newline, &[])?;
                } else {
                    self.call_void(self.rt.newfield, &[])?;
                }
                self.call_void(self.rt.dyn_write, &[data.into(), tag.into()])?;
                llvm(self.builder.build_unconditional_branch(end))?;
                branches.succeeded = true;
            }
            Stmt::Clear {
                target: Target::Var(v),
                ..
            } if v == name => {
                self.call_void(self.rt.dyn_clear, &[data.into(), tag.into()])?;
                llvm(self.builder.build_unconditional_branch(end))?;
                branches.succeeded = true;
            }
            _ => self.emit_generic_branches(name, s, data, tag, end, branches)?,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::lower::parse_source;
    use inkwell::context::Context;

    /// Übersetzt bis zur Codeerzeugung (mit Prüfung des Moduls) und liefert die Fehlertexte; leer heißt Erfolg.
    fn codegen_messages(src: &str) -> Vec<String> {
        let ir = parse_source(src).unwrap_or_else(|e| panic!("{e:?}"));
        let ctx = Context::create();
        let mut cg = crate::codegen::Codegen::new(&ctx);
        match cg.emit_program(&ir) {
            Ok(()) => Vec::new(),
            Err(errors) => errors.into_iter().map(|e| e.message).collect(),
        }
    }

    #[test]
    fn statement_invalid_for_one_type_of_the_field_symbol_compiles() {
        // Text an `i` ist nicht übersetzbar; der Zweig endet zur Laufzeit mit einem Fehler, der Zweig `c` bleibt.
        let messages = codegen_messages(
            "DATA lv TYPE i.\nDATA lc TYPE c LENGTH 3.\nFIELD-SYMBOLS <dyn>.\n\
             ASSIGN lv TO <dyn>.\nASSIGN lc TO <dyn>.\n<dyn> = 'abc'.",
        );
        assert!(messages.is_empty(), "{messages:?}");
    }

    #[test]
    fn statement_invalid_for_every_type_stays_a_compile_error() {
        let messages = codegen_messages(
            "DATA lv TYPE i.\nFIELD-SYMBOLS <dyn>.\nASSIGN lv TO <dyn>.\n<dyn> = nowhere.",
        );
        assert_eq!(messages.len(), 1, "{messages:?}");
        assert!(messages[0].contains("nowhere"), "{messages:?}");
    }

    #[test]
    fn loop_and_read_into_an_untyped_field_symbol_compile() {
        let messages = codegen_messages(
            "DATA itab TYPE TABLE OF i.\nFIELD-SYMBOLS <r>.\nAPPEND 1 TO itab.\n\
             LOOP AT itab ASSIGNING <r>.\n  <r> = <r> + 1.\nENDLOOP.\n\
             READ TABLE itab INDEX 1 ASSIGNING <r>.\nWRITE <r>.",
        );
        assert!(messages.is_empty(), "{messages:?}");
    }

    #[test]
    fn loop_over_a_dynamic_table_with_other_field_symbols_in_the_body_compiles() {
        let messages = codegen_messages(
            "DATA dref TYPE REF TO data.\nFIELD-SYMBOLS <t>.\nFIELD-SYMBOLS <r>.\nFIELD-SYMBOLS <f>.\n\
             CREATE DATA dref TYPE TABLE OF ('ZT_X').\nASSIGN dref->* TO <t>.\n\
             LOOP AT <t> ASSIGNING <r>.\n  ASSIGN COMPONENT 1 OF STRUCTURE <r> TO <f>.\n  WRITE <f>.\nENDLOOP.",
        );
        assert!(messages.is_empty(), "{messages:?}");
    }

    #[test]
    fn create_data_needs_a_data_reference() {
        let messages = codegen_messages("DATA x TYPE i.\nCREATE DATA x TYPE i.");
        assert_eq!(
            messages,
            ["CREATE DATA expects a reference of type REF TO data: 'x'"]
        );
    }

    #[test]
    fn program_with_create_data_and_candidates_verifies() {
        let messages = codegen_messages(
            "TYPES: BEGIN OF ty_s,\n  a TYPE c LENGTH 4,\n  b TYPE i,\nEND OF ty_s.\n\
             DATA dref TYPE REF TO data.\nDATA s TYPE ty_s.\nFIELD-SYMBOLS <v>.\nFIELD-SYMBOLS <c>.\n\
             CREATE DATA dref TYPE ('I').\nASSIGN dref->* TO <v>.\n<v> = <v> + 1.\nWRITE <v>.\nCLEAR <v>.\n\
             IF <v> = 0.\n  WRITE 'zero'.\nENDIF.\nASSIGN COMPONENT 'A' OF STRUCTURE <v> TO <c>.",
        );
        assert!(messages.is_empty(), "{messages:?}");
    }
}
