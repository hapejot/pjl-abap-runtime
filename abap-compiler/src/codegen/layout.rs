//! Speicherlayout, LLVM-Typen und Initialwerte.

use super::*;

/// Typgleichheit für `ASSIGN` an Feldsymbole. Zeichenfelder gelten als gleich, wenn die Länge stimmt,
/// unabhängig von der Zeichenart (`c`, `n`, `t`). Das entspricht dem Verhalten vor FR-020.
pub(super) fn same_ty_ignoring_char_kind(a: Ty, b: Ty) -> bool {
    match (a, b) {
        (Ty::Char(x, _), Ty::Char(y, _)) => x == y,
        _ => a == b,
    }
}

impl<'ctx> Codegen<'ctx> {
    /// Baut die LLVM-Typen aller Strukturen (gepackt, damit die Größe der Summe der Komponenten entspricht).
    pub(super) fn build_layouts(&mut self, structs: &[crate::lower::StructDef]) {
        for def in structs {
            let field_tys: Vec<inkwell::types::BasicTypeEnum<'ctx>> =
                def.fields.iter().map(|(_, t)| self.llvm_ty(*t)).collect();
            let st = self.ctx.struct_type(&field_tys, true);
            self.layouts.push(Layout {
                st,
                fields: def.fields.clone(),
            });
        }
    }

    /// LLVM-Typ eines ABAP-Typs. Zeiger für Strings und Tabellen.
    pub(super) fn llvm_ty(&self, ty: Ty) -> inkwell::types::BasicTypeEnum<'ctx> {
        match ty {
            Ty::Dynamic => self.ptrt.into(),
            Ty::Int => self.i32t.into(),
            // Speicher mit der Breite des Formats (INT1: 1 Byte, INT2: 2 Bytes, INT8: 8 Bytes)
            Ty::IntN(w) => self.int_storage(w).into(),
            // Bytefeld: ein Array aus Bytes; xstring: Handle (null ist der leere Wert)
            Ty::Bytes(n) => self.ctx.i8_type().array_type(n as u32).into(),
            Ty::XStr => self.ptrt.into(),
            Ty::Char(n, _) => self.char_array(n).into(),
            Ty::Date => self.char_array(DATE_LEN).into(),
            // Speicher in Bytes, aus den Stellen (`packed_bytes`)
            Ty::Packed { digits, .. } => self
                .ctx
                .i8_type()
                .array_type(packed_bytes(digits) as u32)
                .into(),
            Ty::Str | Ty::Table(_) | Ty::Ref(_) | Ty::Iface(_) | Ty::External(_) => {
                self.ptrt.into()
            }
            Ty::Struct(i) => self.layouts[i].st.into(),
        }
    }

    /// Speichertyp einer Ganzzahl mit der Breite des Formats. Die Rechnung läuft in i64 (`int_value_i64`).
    pub(super) fn int_storage(&self, w: IntWidth) -> inkwell::types::IntType<'ctx> {
        match w {
            IntWidth::I1 => self.ctx.i8_type(),
            IntWidth::I2 => self.ctx.i16_type(),
            IntWidth::I8 => self.ctx.i64_type(),
        }
    }

    /// Initialwert einer gepackten Zahl: Ziffer 0, Vorzeichen positiv (`C`) im letzten Halbbyte.
    pub(super) fn packed_zero(&self, bytes: usize) -> inkwell::values::ArrayValue<'ctx> {
        let i8t = self.ctx.i8_type();
        let mut values: Vec<_> = (0..bytes).map(|_| i8t.const_zero()).collect();
        if let Some(last) = values.last_mut() {
            *last = i8t.const_int(0x0C, false);
        }
        i8t.const_array(&values)
    }

    /// Zeichenart eines Typs für `IS INITIAL` und `CLEAR` (FR-020). Zeichenfelder tragen ihre Art,
    /// Datum `d` ist ziffernartig (Initialwert `00000000`), alle übrigen Typen zählen als `c`.
    pub(super) fn char_kind_of_ty(ty: Ty) -> CharKind {
        match ty {
            Ty::Char(_, kind) => kind,
            Ty::Date => CharKind::N,
            _ => CharKind::C,
        }
    }

    /// Speicherbedarf eines Werts in Bytes (entspricht dem gepackten Layout).
    pub(super) fn size_of(&self, ty: Ty) -> u64 {
        match ty {
            Ty::Dynamic => 8,
            Ty::Int => 4,
            Ty::IntN(w) => w.bytes() as u64,
            Ty::Bytes(n) => n as u64,
            Ty::Char(n, _) => 2 * n as u64,
            Ty::Date => 2 * DATE_LEN as u64,
            Ty::Packed { digits, .. } => packed_bytes(digits) as u64,
            Ty::Str | Ty::XStr | Ty::Table(_) | Ty::Ref(_) | Ty::Iface(_) | Ty::External(_) => 8,
            Ty::Struct(i) => self.layouts[i]
                .fields
                .iter()
                .map(|(_, t)| self.size_of(*t))
                .sum(),
        }
    }

    pub(super) fn elem_size(&self, e: Elem) -> u64 {
        self.size_of(e.ty())
    }

    /// Leerer String, aufgerufen mit dem angegebenen Builder.
    pub(super) fn empty_on(&self, b: &Builder<'ctx>) -> CResult<PointerValue<'ctx>> {
        match self.call_on(
            b,
            self.rt.str_new,
            &[self.ptrt.const_null().into(), self.len(0).into()],
        )? {
            Some(v) => Ok(v.into_pointer_value()),
            None => err(0, "str_new without return value"),
        }
    }

    /// Setzt einen Speicherplatz auf den Initialwert seines Typs: Zahl 0, `c` Leerzeichen, `n` und `t` Nullen (FR-020),
    /// String leer, Tabelle neu angelegt, Struktur mit den Initialwerten der Komponenten.
    pub(super) fn init_value(
        &self,
        b: &Builder<'ctx>,
        slot: PointerValue<'ctx>,
        ty: Ty,
    ) -> CResult<()> {
        match ty {
            Ty::Dynamic => {
                llvm(b.build_store(slot, self.ptrt.const_null()))?;
            }
            Ty::Int => {
                llvm(b.build_store(slot, self.i32t.const_zero()))?;
            }
            Ty::IntN(w) => {
                llvm(b.build_store(slot, self.int_storage(w).const_zero()))?;
            }
            Ty::Bytes(n) => {
                let zeros = self.ctx.i8_type().array_type(n as u32).const_zero();
                llvm(b.build_store(slot, zeros))?;
            }
            Ty::XStr => {
                llvm(b.build_store(slot, self.ptrt.const_null()))?;
            }
            Ty::Char(n, kind) => {
                llvm(b.build_store(slot, self.const_chars(&kind.initial_text(n), n)))?;
            }
            Ty::Date => {
                llvm(b.build_store(slot, self.const_chars(DATE_INITIAL, DATE_LEN)))?;
            }
            Ty::Packed { digits, .. } => {
                llvm(b.build_store(slot, self.packed_zero(packed_bytes(digits))))?;
            }
            Ty::Str => {
                let e = self.empty_on(b)?;
                llvm(b.build_store(slot, e))?;
            }
            Ty::Table(e) => {
                let size = self.len(self.elem_size(e) as usize);
                let t = match self.call_on(b, self.rt.table_new, &[size.into()])? {
                    Some(v) => v.into_pointer_value(),
                    None => return err(0, "table_new without return value"),
                };
                llvm(b.build_store(slot, t))?;
            }
            Ty::Ref(_) | Ty::Iface(_) | Ty::External(_) => {
                llvm(b.build_store(slot, self.ptrt.const_null()))?;
            }
            Ty::Struct(i) => {
                let layout = self.layouts[i].clone();
                llvm(b.build_store(slot, layout.st.const_zero()))?;
                for (k, (_, fty)) in layout.fields.iter().enumerate() {
                    if matches!(
                        fty,
                        Ty::Str
                            | Ty::Char(..)
                            | Ty::Date
                            | Ty::Packed { .. }
                            | Ty::Table(_)
                            | Ty::Struct(_)
                    ) {
                        let fp = llvm(b.build_struct_gep(layout.st, slot, k as u32, "fi"))?;
                        self.init_value(b, fp, *fty)?;
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn temp_type(&self, ty: Ty) -> inkwell::types::BasicTypeEnum<'ctx> {
        self.llvm_ty(ty)
    }

    /// Leerer String zur Laufzeit (nicht im Einstieg).
    pub(super) fn empty_string_now(&self) -> CResult<PointerValue<'ctx>> {
        self.call_ptr(
            self.rt.str_new,
            &[self.ptrt.const_null().into(), self.len(0).into()],
        )
    }

    /// Temporärer Speicherplatz für einen Zeilenwert, im Einstieg angelegt.
    pub(super) fn temp(&self, e: Elem) -> CResult<(PointerValue<'ctx>, Dest<'ctx>)> {
        match e {
            Elem::Int => {
                let p = llvm(self.alloca.build_alloca(self.i32t, "tmp"))?;
                Ok((p, Dest::Int(p)))
            }
            Elem::IntN(w) => {
                let p = llvm(self.alloca.build_alloca(self.int_storage(w), "tmp"))?;
                Ok((p, Dest::IntN(p, w)))
            }
            Elem::Bytes(n) => {
                let ty = self.ctx.i8_type().array_type(n as u32);
                let p = llvm(self.alloca.build_alloca(ty, "tmp"))?;
                llvm(self.builder.build_store(p, ty.const_zero()))?;
                Ok((p, Dest::Bytes(p, n)))
            }
            Elem::XStr => {
                let p = llvm(self.alloca.build_alloca(self.ptrt, "tmp"))?;
                llvm(self.builder.build_store(p, self.ptrt.const_null()))?;
                Ok((p, Dest::XStr(p)))
            }
            Elem::Packed { digits, scale } => {
                let bytes = packed_bytes(digits);
                let ty = self.ctx.i8_type().array_type(bytes as u32);
                let p = llvm(self.alloca.build_alloca(ty, "tmp"))?;
                llvm(self.builder.build_store(p, self.packed_zero(bytes)))?;
                Ok((p, Dest::Packed(p, bytes, scale)))
            }
            Elem::Char(n, kind) => {
                let p = llvm(self.alloca.build_alloca(self.char_array(n), "tmp"))?;
                Ok((p, Dest::Chars(p, n, kind)))
            }
            Elem::Date => {
                let p = llvm(self.alloca.build_alloca(self.char_array(DATE_LEN), "tmp"))?;
                Ok((p, Dest::Date(p)))
            }
            Elem::Str => {
                let p = llvm(self.alloca.build_alloca(self.ptrt, "tmp"))?;
                Ok((p, Dest::Str(p)))
            }
            Elem::Struct(i) => {
                let p = llvm(self.alloca.build_alloca(self.llvm_ty(Ty::Struct(i)), "tmp"))?;
                Ok((p, Dest::Mem(p, i)))
            }
            Elem::External(_) => {
                let p = llvm(self.alloca.build_alloca(self.ptrt, "tmp"))?;
                Ok((p, Dest::Str(p)))
            }
        }
    }
}
