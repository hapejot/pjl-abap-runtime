//! Funktionsbausteine (FR-021 Stufe 1): Rumpf, `CALL FUNCTION` mit Schnittstellenprüfung und `RAISE`.
//!
//! Ein Baustein wird wie eine FORM mit Zeigern übergeben. Zusätzlich nimmt er einen Zeiger auf den Ausnahmecode
//! entgegen. `RAISE name` setzt den Code auf die Position der Ausnahme im Kopf und verlässt den Baustein. Der
//! Aufrufer setzt daraus `SY-SUBRC` anhand seiner EXCEPTIONS-Liste um. Ist die Ausnahme dort nicht genannt und
//! auch kein `OTHERS` vorhanden, endet das Programm mit einem Laufzeitfehler.

use inkwell::types::StructType;
use inkwell::values::StructValue;

use crate::lower::{FuncActual, FuncException, FuncKw, FuncParam, FunctionDef};

use super::*;

/// Richtung eines Parameters für die Laufzeit (`DIR_*` in `abap-rt/src/function.rs`): 0 IMPORTING, 1 EXPORTING,
/// 2 CHANGING, 3 TABLES (FR-021 Stufe 2).
fn dyn_dir(kw: FuncKw) -> u64 {
    match kw {
        FuncKw::Importing => 0,
        FuncKw::Exporting => 1,
        FuncKw::Changing => 2,
        FuncKw::Tables => 3,
    }
}

/// Strukturtypen des dynamischen Aufrufs (FR-025). Die Feldfolge entspricht den `repr(C)`-Structs in
/// `abap-rt/src/function.rs`.
#[derive(Clone, Copy)]
struct DynTypes<'ctx> {
    /// Name eines Bausteins oder einer Ausnahme in der Liste des Bausteins: Zeiger, Länge
    name: StructType<'ctx>,
    /// Formalparameter: Name, Richtung, Optional-Kennzeichen, Typdeskriptor
    formal: StructType<'ctx>,
    /// Aktualparameter des Aufrufers: Name, Richtung, Zeiger auf die Daten, Typdeskriptor
    arg: StructType<'ctx>,
    /// Ausnahme in der EXCEPTIONS-Liste des Aufrufers: Name, Nummer
    exception: StructType<'ctx>,
    /// Baustein in der Tabelle: Name, Wrapper, Formaltabelle, Ausnahmeliste
    function: StructType<'ctx>,
}

/// Konstantes Array aus Strukturwerten; ohne Einträge ein Array der Länge 0.
fn const_array_of<'ctx>(
    ty: StructType<'ctx>,
    values: &[StructValue<'ctx>],
) -> inkwell::values::ArrayValue<'ctx> {
    if values.is_empty() {
        ty.array_type(0).const_zero()
    } else {
        ty.const_array(values)
    }
}

/// Name der lokalen Variablen, die den Ausnahmecode hält. Er kann nicht als ABAP-Name vorkommen.
const EXCEPTION_CODE_VAR: &str = "__fm_exc_code";

impl<'ctx> Codegen<'ctx> {
    /// Rumpf eines Funktionsbausteins. Der Ausnahmecode ist der letzte Parameter.
    pub(super) fn emit_function(&mut self, f: &FunctionDef) -> CResult<()> {
        let sig = match self.functions.get(&f.name) {
            Some(s) => s.clone(),
            None => return err(f.line, "Function module not declared"),
        };
        let params: Vec<crate::lower::Param> = f
            .params
            .iter()
            .map(|p| crate::lower::Param {
                name: p.name.clone(),
                ty: p.ty,
                changing: p.kw == FuncKw::Changing,
                importing: p.kw == FuncKw::Importing,
                exporting: p.kw == FuncKw::Exporting,
                value: p.value,
            })
            .collect();
        // Gruppenkontext (FR-024): der Rumpf sieht die statischen Attribute seiner Funktionsgruppe
        self.routine_class = f.group;
        let result = self.emit_routine(
            sig.f,
            &params,
            &f.body,
            f.line,
            None,
            Some((EXCEPTION_CODE_VAR, Ty::Int)),
        );
        self.routine_class = None;
        result
    }

    /// `RAISE name` im Rumpf: Code setzen, Baustein verlassen (wie RETURN, offene Cursor werden geschlossen).
    /// Die Ausnahme verlässt den Baustein: `VALUE`-Parameter werden nicht zurückkopiert (FR-028, P3).
    pub(super) fn emit_raise_function(&mut self, code: i32, line: usize) -> CResult<()> {
        let Some(exit) = self.exception_exit_fn else {
            return err(line, "RAISE without function module");
        };
        let (slot, _) = self.data(EXCEPTION_CODE_VAR, line)?;
        llvm(
            self.builder
                .build_store(slot, self.i32t.const_int(code as u64, false)),
        )?;
        self.close_cursors(0)?;
        llvm(self.builder.build_unconditional_branch(exit))?;
        self.open_dead_block()
    }

    /// `CALL FUNCTION 'name'`: Aktualparameter den Formalparametern zuordnen (Name, Richtung, Pflicht, Doppelung),
    /// die Ausnahmen auf Codes abbilden und danach `SY-SUBRC` setzen.
    pub(super) fn emit_call_function(
        &mut self,
        name: &str,
        actuals: &[FuncActual],
        exceptions: &[FuncException],
        line: usize,
    ) -> CResult<()> {
        let Some(sig) = self.functions.get(name).cloned() else {
            return err(
                line,
                format!("Function module '{name}' is not defined in the sources"),
            );
        };
        let mut slots: Vec<Option<&Expr>> = vec![None; sig.params.len()];
        for actual in actuals {
            let Some(i) = sig.params.iter().position(|p| p.name == actual.name) else {
                return err(
                    line,
                    format!(
                        "Parameter '{}' is unknown for function module '{name}'",
                        actual.name
                    ),
                );
            };
            let formal = sig.params[i].kw;
            let expected = match actual.kw {
                FuncKw::Exporting => FuncKw::Importing,
                FuncKw::Importing => FuncKw::Exporting,
                FuncKw::Changing => FuncKw::Changing,
                FuncKw::Tables => FuncKw::Tables,
            };
            if formal != expected {
                return err(
                    line,
                    format!(
                        "Parameter '{}' of function module '{name}' is declared {} and cannot be passed with {}",
                        actual.name,
                        formal.keyword(),
                        actual.kw.keyword()
                    ),
                );
            }
            if slots[i].is_some() {
                return err(
                    line,
                    format!("Parameter '{}' is specified twice", actual.name),
                );
            }
            // Ausgabe- und Änderungsparameter schreiben in die Variable des Aufrufers
            if actual.kw != FuncKw::Exporting && !matches!(actual.expr, Expr::Var(_)) {
                return err(
                    line,
                    format!(
                        "{} parameter '{}' of function module '{name}' expects a variable",
                        actual.kw.keyword(),
                        actual.name
                    ),
                );
            }
            slots[i] = Some(&actual.expr);
        }
        // EXPORTING-Parameter sind immer optional (Festlegung FR-027): ein fehlender Ausgabeparameter ist kein Fehler.
        for (i, p) in sig.params.iter().enumerate() {
            if slots[i].is_none() && !p.optional && p.kw != FuncKw::Exporting {
                return err(
                    line,
                    format!(
                        "Mandatory parameter '{}' of function module '{name}' is not passed",
                        p.name
                    ),
                );
            }
        }

        // Ausnahmen: Code (Position im Kopf, 1-basiert) -> SY-SUBRC; OTHERS fängt den Rest
        let mut codes: Vec<(i32, i32)> = Vec::new();
        let mut others: Option<i32> = None;
        for exc in exceptions {
            if exc.name == "others" {
                if others.is_some() {
                    return err(line, "OTHERS is listed twice in EXCEPTIONS");
                }
                others = Some(exc.number);
                continue;
            }
            let Some(position) = sig.exceptions.iter().position(|e| *e == exc.name) else {
                return err(
                    line,
                    format!(
                        "Exception '{}' is not declared by function module '{name}'",
                        exc.name
                    ),
                );
            };
            codes.push((position as i32 + 1, exc.number));
        }

        let mut ptrs: Vec<BasicMetadataValueEnum<'ctx>> = Vec::new();
        for (i, p) in sig.params.iter().enumerate() {
            let changing = p.kw == FuncKw::Changing;
            match slots[i] {
                Some(expr) => ptrs.push(self.arg_ptr(expr, p.ty, changing, line)?.into()),
                None => {
                    // Nicht angegebener optionaler Parameter: Initialwert oder DEFAULT in einem Temporär
                    let tmp = self.missing_param_slot(p, line)?;
                    ptrs.push(tmp.into());
                }
            }
        }
        let code_slot = llvm(self.builder.build_alloca(self.i32t, "fm_exc_code"))?;
        llvm(self.builder.build_store(code_slot, self.i32t.const_zero()))?;
        ptrs.push(code_slot.into());
        self.call_void(sig.f, &ptrs)?;
        self.check_pending_after_call()?;
        let code = llvm(self.builder.build_load(self.i32t, code_slot, "fm_code"))?.into_int_value();

        // Je Code ein Fall: 0 = Erfolg (SY-SUBRC 0), sonst SY-SUBRC aus der Liste oder OTHERS.
        // Ohne Zuordnung ist die Ausnahme ein Laufzeitfehler.
        let mut arms: Vec<(i32, Option<i32>)> = vec![(0, Some(0))];
        for k in 1..=sig.exceptions.len() {
            let code_k = k as i32;
            let subrc = codes
                .iter()
                .find(|(c, _)| *c == code_k)
                .map(|(_, n)| *n)
                .or(others);
            arms.push((code_k, subrc));
        }
        let mut cases = Vec::new();
        let mut blocks = Vec::new();
        for (value, _) in &arms {
            let block = self.new_block("fm_case")?;
            cases.push((self.i32t.const_int(*value as u64, false), block));
            blocks.push(block);
        }
        let invalid = self.new_block("fm_invalid")?;
        llvm(self.builder.build_switch(code, invalid, &cases))?;
        self.builder.position_at_end(invalid);
        llvm(self.builder.build_unreachable())?;

        let end = self.new_block("fm_end")?;
        for ((value, subrc), block) in arms.iter().zip(blocks) {
            self.builder.position_at_end(block);
            match subrc {
                Some(rc) => {
                    self.set_sy_subrc(self.i32t.const_int(*rc as u64, false))?;
                    llvm(self.builder.build_unconditional_branch(end))?;
                }
                None => {
                    let exception = &sig.exceptions[(*value - 1) as usize];
                    let function_name = self.lit(name);
                    let function_len = self.len(name.encode_utf16().count());
                    let exception_name = self.lit(exception);
                    let exception_len = self.len(exception.encode_utf16().count());
                    self.call_void(
                        self.rt.function_exception_unhandled,
                        &[
                            function_name.into(),
                            function_len.into(),
                            exception_name.into(),
                            exception_len.into(),
                        ],
                    )?;
                    llvm(self.builder.build_unreachable())?;
                }
            }
        }
        self.builder.position_at_end(end);
        Ok(())
    }

    /// Temporär für einen nicht übergebenen optionalen Parameter (FR-029). Ohne `DEFAULT` ist es der Initialwert des
    /// Typs (F1). Mit `DEFAULT` ist es das Literal, in den Typ übernommen wie eine Zuweisung (F2). Der Aufrufer und der
    /// Wrapper des dynamischen Aufrufs (FR-025) nutzen dieselbe Stelle.
    fn missing_param_slot(&mut self, p: &FuncParam, line: usize) -> CResult<PointerValue<'ctx>> {
        let tmp = llvm(
            self.builder
                .build_alloca(self.temp_type(p.ty), "fm_default"),
        )?;
        self.init_value(&self.builder, tmp, p.ty)?;
        if let Some(expr) = &p.default {
            let dst = self.dest_of(p.ty, tmp, line)?;
            let value = self.eval(expr, line)?;
            self.store(dst, value, line)?;
        }
        Ok(tmp)
    }

    /// Strukturtypen des dynamischen Aufrufs.
    fn dyn_types(&self) -> DynTypes<'ctx> {
        DynTypes {
            name: self
                .ctx
                .struct_type(&[self.ptrt.into(), self.i64t.into()], false),
            formal: self.ctx.struct_type(
                &[
                    self.ptrt.into(),
                    self.i64t.into(),
                    self.i32t.into(),
                    self.i32t.into(),
                    self.ptrt.into(),
                ],
                false,
            ),
            arg: self.ctx.struct_type(
                &[
                    self.ptrt.into(),
                    self.i64t.into(),
                    self.i32t.into(),
                    self.ptrt.into(),
                    self.ptrt.into(),
                ],
                false,
            ),
            exception: self.ctx.struct_type(
                &[self.ptrt.into(), self.i64t.into(), self.i32t.into()],
                false,
            ),
            function: self.ctx.struct_type(
                &[
                    self.ptrt.into(),
                    self.i64t.into(),
                    self.ptrt.into(),
                    self.ptrt.into(),
                    self.i64t.into(),
                    self.ptrt.into(),
                    self.i64t.into(),
                ],
                false,
            ),
        }
    }

    /// Schlüssel eines Typs für die Prüfung zur Laufzeit: Art, Länge, Struktur-Id. Entspricht
    /// `same_ty_ignoring_char_kind`: Zeichen gleicher Länge passen unabhängig von `c`, `n` oder `t`. Andere Typen
    /// haben keinen Schlüssel (`None`), sie passen zu nichts.
    fn dyn_key(&self, ty: Ty) -> Option<(u64, u64, u64)> {
        match ty {
            Ty::Int => Some((1, 4, 0)),
            Ty::Char(n, _) => Some((2, n as u64, 0)),
            Ty::Str => Some((3, 0, 0)),
            Ty::Struct(index) => Some((4, self.size_of(ty), index as u64)),
            Ty::Date => Some((5, DATE_LEN as u64, 0)),
            // Tabelle (FR-021 Stufe 2): Art 100 + Art des Zeilentyps, sonst wie der Zeilentyp. Ein Zeilentyp ohne
            // Schlüssel (z. B. externer Typ) macht die Tabelle ebenfalls nicht passend.
            Ty::Table(elem) => self
                .dyn_key(elem.ty())
                .map(|(kind, len, id)| (100 + kind, len, id)),
            _ => None,
        }
    }

    /// Konstanter Typdeskriptor (drei `i32`) eines Typs; `None` für einen nicht unterstützten Typ (Nullzeiger).
    fn dyn_descriptor(&self, ty: Ty) -> Option<PointerValue<'ctx>> {
        let (kind, len, id) = self.dyn_key(ty)?;
        let name = format!("abap_dtd_{kind}_{len}_{id}");
        if let Some(global) = self.module.get_global(&name) {
            return Some(global.as_pointer_value());
        }
        let global = self.module.add_global(self.i32t.array_type(3), None, &name);
        global.set_constant(true);
        global.set_initializer(&self.i32t.const_array(&[
            self.i32t.const_int(kind, false),
            self.i32t.const_int(len, false),
            self.i32t.const_int(id, false),
        ]));
        Some(global.as_pointer_value())
    }

    /// Laufzeitteile je Baustein (Wrapper, Formal- und Ausnahmeliste) und die Tabelle aller Bausteine anlegen
    /// (FR-025). Der Inhalt folgt in `finish_dyn_functions`, nach den Rümpfen.
    pub(super) fn declare_dyn_functions(&mut self, ir: &Ir) -> CResult<()> {
        let t = self.dyn_types();
        for f in &ir.functions {
            let Some(sig) = self.functions.get(&f.name) else {
                return err(f.line, "Function module not declared");
            };
            let formal_count = sig.params.len() as u32;
            let exception_count = sig.exceptions.len() as u32;
            let wrapper = self.module.add_function(
                &format!("abap_dyn_{}", f.name),
                self.i32t
                    .fn_type(&[self.ptrt.into(), self.i64t.into()], false),
                None,
            );
            let formals = self.module.add_global(
                t.formal.array_type(formal_count),
                None,
                &format!("abap_dyn_formals_{}", f.name),
            );
            let exceptions = self.module.add_global(
                t.name.array_type(exception_count),
                None,
                &format!("abap_dyn_exceptions_{}", f.name),
            );
            self.dyn_entries.insert(
                f.name.clone(),
                DynEntry {
                    wrapper,
                    formals,
                    exceptions,
                },
            );
        }
        let table = self.module.add_global(
            t.function.array_type(ir.functions.len() as u32),
            None,
            "abap_dyn_table",
        );
        self.dyn_table = Some((table, ir.functions.len() as u64));
        Ok(())
    }

    /// Wrapper eines Bausteins (FR-025): `abap_rt_dyn_bind` prüft Namen, Richtung, Typ, Länge, Doppelungen und
    /// Pflichtparameter gegen die Formaltabelle und legt die Zeiger ab. Fehlende optionale Parameter bekommen ihren
    /// Initialwert. Danach ruft der Wrapper den Baustein auf und liefert den Ausnahmecode.
    pub(super) fn emit_function_wrapper(&mut self, f: &FunctionDef) -> CResult<()> {
        let Some(sig) = self.functions.get(&f.name).cloned() else {
            return err(f.line, "Function module not declared");
        };
        let Some(entry) = self.dyn_entries.get(&f.name).copied() else {
            return err(f.line, "Function module wrapper not declared");
        };
        let (Some(args), Some(nargs)) = (
            entry.wrapper.get_nth_param(0),
            entry.wrapper.get_nth_param(1),
        ) else {
            return err(f.line, "Function module wrapper has no arguments");
        };
        let block = self.ctx.append_basic_block(entry.wrapper, "entry");
        self.builder.position_at_end(block);
        let count = sig.params.len() as u64;
        let slots = llvm(self.builder.build_array_alloca(
            self.ptrt,
            self.i32t.const_int(count, false),
            "dyn_slots",
        ))?;
        let name = self.lit(&f.name);
        let name_len = self.len(f.name.encode_utf16().count());
        self.call_void(
            self.rt.dyn_bind,
            &[
                name.into(),
                name_len.into(),
                entry.formals.as_pointer_value().into(),
                self.i64t.const_int(count, false).into(),
                args.into_pointer_value().into(),
                nargs.into_int_value().into(),
                slots.into(),
            ],
        )?;
        let mut call_args: Vec<BasicMetadataValueEnum<'ctx>> = Vec::new();
        for (i, p) in sig.params.iter().enumerate() {
            let index = self.i64t.const_int(i as u64, false);
            // SAFETY: `slots` ist ein Array aus `count` Zeigern, `i` liegt darin.
            let slot = unsafe {
                llvm(
                    self.builder
                        .build_gep(self.ptrt, slots, &[index], "dyn_slot"),
                )?
            };
            let passed =
                llvm(self.builder.build_load(self.ptrt, slot, "dyn_passed"))?.into_pointer_value();
            let default = self.missing_param_slot(p, f.line)?;
            let missing = llvm(self.builder.build_is_null(passed, "dyn_missing"))?;
            let chosen = llvm(
                self.builder
                    .build_select(missing, default, passed, "dyn_arg"),
            )?;
            call_args.push(chosen.into());
        }
        let code = llvm(self.builder.build_alloca(self.i32t, "dyn_code"))?;
        llvm(self.builder.build_store(code, self.i32t.const_zero()))?;
        call_args.push(code.into());
        self.call_void(sig.f, &call_args)?;
        let rc = llvm(self.builder.build_load(self.i32t, code, "dyn_rc"))?;
        llvm(self.builder.build_return(Some(&rc)))?;
        Ok(())
    }

    /// Inhalt der Laufzeittabellen (FR-025): Formal- und Ausnahmeliste je Baustein, dann die Tabelle aller Bausteine,
    /// sortiert nach Name. Die Suche in der Laufzeit setzt diese Sortierung voraus.
    pub(super) fn finish_dyn_functions(&mut self, ir: &Ir) -> CResult<()> {
        let Some((table, _)) = self.dyn_table else {
            return err(0, "Function module table missing");
        };
        let t = self.dyn_types();
        let mut order: Vec<&FunctionDef> = ir.functions.iter().collect();
        order.sort_by(|a, b| a.name.cmp(&b.name));
        let mut functions = Vec::new();
        for f in order {
            let Some(sig) = self.functions.get(&f.name).cloned() else {
                return err(f.line, "Function module not declared");
            };
            let Some(entry) = self.dyn_entries.get(&f.name).copied() else {
                return err(f.line, "Function module wrapper not declared");
            };
            let mut formals = Vec::new();
            for p in &sig.params {
                let desc = self
                    .dyn_descriptor(p.ty)
                    .unwrap_or_else(|| self.ptrt.const_null());
                // EXPORTING ist immer optional (FR-027), wie beim statischen Aufruf
                let optional = p.optional || p.kw == FuncKw::Exporting;
                formals.push(t.formal.const_named_struct(&[
                    self.lit(&p.name).into(),
                    self.len(p.name.encode_utf16().count()).into(),
                    self.i32t.const_int(dyn_dir(p.kw), false).into(),
                    self.i32t.const_int(optional as u64, false).into(),
                    desc.into(),
                ]));
            }
            entry
                .formals
                .set_initializer(&const_array_of(t.formal, &formals));
            let mut exceptions = Vec::new();
            for e in &sig.exceptions {
                exceptions.push(t.name.const_named_struct(&[
                    self.lit(e).into(),
                    self.len(e.encode_utf16().count()).into(),
                ]));
            }
            entry
                .exceptions
                .set_initializer(&const_array_of(t.name, &exceptions));
            functions.push(t.function.const_named_struct(&[
                self.lit(&f.name).into(),
                self.len(f.name.encode_utf16().count()).into(),
                entry.wrapper.as_global_value().as_pointer_value().into(),
                entry.formals.as_pointer_value().into(),
                self.len(sig.params.len()).into(),
                entry.exceptions.as_pointer_value().into(),
                self.len(sig.exceptions.len()).into(),
            ]));
        }
        table.set_initializer(&const_array_of(t.function, &functions));
        Ok(())
    }

    /// Schreibt die Felder eines Elements einer Laufzeitstruktur in Feldfolge.
    fn dyn_fill(
        &self,
        ty: StructType<'ctx>,
        element: PointerValue<'ctx>,
        values: &[BasicValueEnum<'ctx>],
    ) -> CResult<()> {
        for (k, value) in values.iter().enumerate() {
            let field = llvm(
                self.builder
                    .build_struct_gep(ty, element, k as u32, "dyn_field"),
            )?;
            llvm(self.builder.build_store(field, *value))?;
        }
        Ok(())
    }

    /// Aktualparameter eines dynamischen Aufrufs: Variablen per Zeiger, andere Ausdrücke in ein Temporär ihres
    /// Typs. Der Typ wird nicht gegen den Baustein geprüft; das geschieht zur Laufzeit.
    fn dyn_actual(&mut self, expr: &Expr, line: usize) -> CResult<(PointerValue<'ctx>, Ty)> {
        if let Expr::Var(name) = expr {
            if let Ok(found) = self.data(name, line) {
                return Ok(found);
            }
        }
        let value = self.eval(expr, line)?;
        let ty = match value {
            Val::Int(_) => Ty::Int,
            Val::Chars(_, n) => Ty::Char(n, CharKind::C),
            Val::Str(_) => Ty::Str,
            Val::Mem(_, index) => Ty::Struct(index),
            _ => {
                return err(
                    line,
                    "Argument of a dynamic CALL FUNCTION must be a variable or a character, integer, string or structure value (not supported yet)",
                )
            }
        };
        let tmp = llvm(self.builder.build_alloca(self.temp_type(ty), "dyn_arg_tmp"))?;
        let dst = self.dest_of(ty, tmp, line)?;
        self.store(dst, value, line)?;
        Ok((tmp, ty))
    }

    /// Art eines ABAP-Typs für den entfernten Aufruf (FR-023): Art, Länge in Zeichen und bei Strukturen die
    /// Komponenten (Name, Art, Länge, Versatz in Bytes). Andere Typen sind `AbapKind::Other`.
    fn remote_scalar_kind(ty: Ty) -> (crate::rfc::AbapKind, usize) {
        use crate::rfc::AbapKind;
        match ty {
            Ty::Char(n, CharKind::C) => (AbapKind::Char, n),
            Ty::Char(n, CharKind::N) => (AbapKind::Num, n),
            Ty::Char(n, CharKind::T) => (AbapKind::Time, n),
            Ty::Date => (AbapKind::Date, DATE_LEN),
            Ty::Int => (AbapKind::Int, 0),
            Ty::IntN(crate::lower::IntWidth::I1) => (AbapKind::Int1, 0),
            Ty::IntN(crate::lower::IntWidth::I2) => (AbapKind::Int2, 0),
            Ty::IntN(crate::lower::IntWidth::I8) => (AbapKind::Int8, 0),
            Ty::Bytes(n) => (AbapKind::Byte, n),
            Ty::Struct(_) => (AbapKind::Struct, 0),
            Ty::Str => (AbapKind::Other("string".to_string()), 0),
            Ty::Packed { digits, scale } => (AbapKind::Packed(scale), packed_bytes(digits)),
            Ty::Table(_) => (AbapKind::Other("table".to_string()), 0),
            _ => (AbapKind::Other("this type".to_string()), 0),
        }
    }

    /// Skala der Art für die Laufzeit: Nachkommastellen bei gepackten Feldern, sonst 0.
    fn remote_kind_scale(kind: &crate::rfc::AbapKind) -> usize {
        match kind {
            crate::rfc::AbapKind::Packed(scale) => *scale,
            _ => 0,
        }
    }

    /// Kennzahl der Art für die Laufzeit (`abap-rt/src/rfc.rs`, `KIND_*`).
    fn remote_kind_code(kind: &crate::rfc::AbapKind) -> u64 {
        use crate::rfc::AbapKind;
        match kind {
            AbapKind::Char => 1,
            AbapKind::Num => 2,
            AbapKind::Date => 3,
            AbapKind::Time => 4,
            AbapKind::Int => 5,
            AbapKind::Struct => 6,
            AbapKind::Table => 7,
            AbapKind::Int1 => 11,
            AbapKind::Int2 => 12,
            AbapKind::Int8 => 13,
            AbapKind::Byte => 14,
            AbapKind::Packed(_) => 15,
            AbapKind::Other(_) => 0,
        }
    }

    /// Typen der Übergabestrukturen des entfernten Aufrufs. Die Feldfolge entspricht `RemoteField` und
    /// `RemoteArg` in `abap-rt/src/rfc.rs` (alle Felder 8 Byte).
    fn remote_types(&self) -> (StructType<'ctx>, StructType<'ctx>) {
        let field = self.ctx.struct_type(
            &[
                self.ptrt.into(),
                self.i64t.into(),
                self.i64t.into(),
                self.i64t.into(),
                self.i64t.into(),
                self.i64t.into(),
            ],
            false,
        );
        let arg = self.ctx.struct_type(
            &[
                self.ptrt.into(),
                self.i64t.into(),
                self.i64t.into(),
                self.i64t.into(),
                self.i64t.into(),
                self.ptrt.into(),
                self.ptrt.into(),
                self.i64t.into(),
            ],
            false,
        );
        (field, arg)
    }

    /// `CALL FUNCTION 'name' DESTINATION 'dest' ...` (FR-023, Stufen 1 und 2). Der Baustein wird zur Übersetzungszeit im
    /// Zielsystem gelesen, außer die Schnittstelle liegt schon aus dem DDIC-Ordner vor (`interface`, FR-030 Stufe 1).
    /// Jeder Aktualparameter wird gegen seine Beschreibung geprüft (Name, Richtung, Typ, Länge).
    /// Die Laufzeitfunktion `abap_rt_rfc_call` setzt SY-SUBRC bzw. meldet einen Laufzeitfehler.
    pub(super) fn emit_call_function_remote(
        &mut self,
        name: &str,
        destination: &str,
        interface: Option<&[crate::rfc::RemoteParam]>,
        actuals: &[FuncActual],
        exceptions: &[FuncException],
        line: usize,
    ) -> CResult<()> {
        let system_interface;
        let interface: &[crate::rfc::RemoteParam] = match interface {
            Some(list) => list,
            None => {
                system_interface = match crate::rfc::remote_interface(destination, name) {
                    Ok(list) => list,
                    Err(message) => return err(line, message),
                };
                &system_interface
            }
        };
        // Schritt 1: alle Aktualparameter prüfen, bevor Code für den Aufruf entsteht.
        // Je Aktualparameter: Art des Aufrufers, Name, Datenzeiger, Art, Länge, Komponenten (Name, Art, Länge, Versatz).
        type RemoteComponent = (String, crate::rfc::AbapKind, usize, usize);
        let mut plans: Vec<(
            FuncKw,
            String,
            PointerValue<'ctx>,
            crate::rfc::AbapKind,
            usize,
            Vec<RemoteComponent>,
        )> = Vec::new();
        for actual in actuals {
            let upper = actual.name.to_uppercase();
            let Some(param) = interface.iter().find(|p| p.name == upper) else {
                return err(
                    line,
                    crate::rfc::unknown_parameter_message(destination, name, &actual.name),
                );
            };
            let is_variable = matches!(actual.expr, Expr::Var(_));
            if let Err(message) =
                crate::rfc::check_actual_is_variable(actual.kw, &actual.name, is_variable)
            {
                return err(line, message);
            }
            // TABLES (FR-023, Stufe 2): die Zeilen der lokalen Tabelle gehen als Handle, die Komponenten der Zeile
            // werden gegen den Zeilentyp des Bausteins geprüft.
            if actual.kw == FuncKw::Tables {
                let Expr::Var(var) = &actual.expr else {
                    return err(line, "TABLES parameter expects a variable");
                };
                let (handle, elem) = self.table(var, line)?;
                let Elem::Struct(index) = elem else {
                    return err(
                        line,
                        format!(
                            "TABLES parameter '{}' of CALL FUNCTION ... DESTINATION needs an internal table with a structure as row type",
                            actual.name
                        ),
                    );
                };
                let mut local = Vec::new();
                let mut offset = 0usize;
                for (field_name, field_ty) in self.layouts[index].fields.clone() {
                    let (field_kind, field_len) = Self::remote_scalar_kind(field_ty);
                    local.push(crate::rfc::LocalComponent {
                        name: field_name.to_uppercase(),
                        kind: field_kind,
                        len: field_len,
                        offset,
                    });
                    offset += self.size_of(field_ty) as usize;
                }
                let fields =
                    match crate::rfc::check_table_argument(destination, name, param, &local) {
                        Ok(fields) => fields,
                        Err(message) => return err(line, message),
                    };
                // Art der Komponente für die Laufzeit: NUM (Ziffern, führende Nullen) oder CHAR (R23).
                let components = fields
                    .into_iter()
                    .map(|f| {
                        // Ganzzahlen behalten die Art der lokalen Komponente: die Laufzeit wandelt sie um.
                        let local_kind = local
                            .iter()
                            .find(|l| l.name == f.name)
                            .map(|l| l.kind.clone());
                        let kind = match local_kind {
                            Some(
                                k @ (crate::rfc::AbapKind::Int
                                | crate::rfc::AbapKind::Int1
                                | crate::rfc::AbapKind::Int2
                                | crate::rfc::AbapKind::Int8
                                | crate::rfc::AbapKind::Byte
                                | crate::rfc::AbapKind::Packed(_)),
                            ) => k,
                            _ if f.numeric => crate::rfc::AbapKind::Num,
                            _ => crate::rfc::AbapKind::Char,
                        };
                        (f.name, kind, f.len, f.offset)
                    })
                    .collect();
                plans.push((
                    actual.kw,
                    upper,
                    handle,
                    crate::rfc::AbapKind::Table,
                    offset,
                    components,
                ));
                continue;
            }
            let (data, ty) = self.dyn_actual(&actual.expr, line)?;
            let (kind, len) = Self::remote_scalar_kind(ty);
            let mut components = Vec::new();
            if let Ty::Struct(index) = ty {
                let mut offset = 0usize;
                for (field_name, field_ty) in self.layouts[index].fields.clone() {
                    let (field_kind, field_len) = Self::remote_scalar_kind(field_ty);
                    let size = self.size_of(field_ty) as usize;
                    components.push((field_name.to_uppercase(), field_kind, field_len, offset));
                    offset += size;
                }
                let checked: Vec<(String, crate::rfc::AbapKind, usize)> = components
                    .iter()
                    .map(|(n, k, l, _)| (n.clone(), k.clone(), *l))
                    .collect();
                if let Err(message) = crate::rfc::check_struct_components(&upper, &checked) {
                    return err(line, message);
                }
            }
            if let Err(message) =
                crate::rfc::check_argument(destination, name, param, actual.kw, &kind, len)
            {
                return err(line, message);
            }
            plans.push((actual.kw, upper, data, kind, len, components));
        }

        // Schritt 2: Argumentarray, Komponenten je Struktur und EXCEPTIONS-Liste aufbauen.
        let (field_ty, arg_ty) = self.remote_types();
        let excs_ty = self.dyn_types().exception;
        let args = llvm(self.builder.build_array_alloca(
            arg_ty,
            self.i32t.const_int(plans.len() as u64, false),
            "rfc_args",
        ))?;
        for (i, (kw, upper, data, kind, len, components)) in plans.iter().enumerate() {
            let fields = if components.is_empty() {
                self.ptrt.const_null()
            } else {
                let arr = llvm(self.builder.build_array_alloca(
                    field_ty,
                    self.i32t.const_int(components.len() as u64, false),
                    "rfc_fields",
                ))?;
                for (k, (fname, fkind, flen, offset)) in components.iter().enumerate() {
                    // SAFETY: `arr` hat `components.len()` Einträge, `k` liegt darin.
                    let element = unsafe {
                        llvm(self.builder.build_gep(
                            field_ty,
                            arr,
                            &[self.i64t.const_int(k as u64, false)],
                            "rfc_field_elem",
                        ))?
                    };
                    self.dyn_fill(
                        field_ty,
                        element,
                        &[
                            self.lit(fname).into(),
                            self.len(fname.encode_utf16().count()).into(),
                            self.i64t
                                .const_int(Self::remote_kind_code(fkind), false)
                                .into(),
                            self.len(*flen).into(),
                            self.len(*offset).into(),
                            self.len(Self::remote_kind_scale(fkind)).into(),
                        ],
                    )?;
                }
                arr
            };
            // SAFETY: `args` hat `plans.len()` Einträge, `i` liegt darin.
            let element = unsafe {
                llvm(self.builder.build_gep(
                    arg_ty,
                    args,
                    &[self.i64t.const_int(i as u64, false)],
                    "rfc_arg_elem",
                ))?
            };
            let dir = match kw {
                FuncKw::Exporting => 0,
                FuncKw::Importing => 1,
                FuncKw::Changing | FuncKw::Tables => 2,
            };
            self.dyn_fill(
                arg_ty,
                element,
                &[
                    self.lit(upper).into(),
                    self.len(upper.encode_utf16().count()).into(),
                    self.i64t.const_int(dir, false).into(),
                    self.i64t
                        .const_int(Self::remote_kind_code(kind), false)
                        .into(),
                    self.len(*len).into(),
                    (*data).into(),
                    fields.into(),
                    self.len(components.len()).into(),
                ],
            )?;
        }
        let excs = llvm(self.builder.build_array_alloca(
            excs_ty,
            self.i32t.const_int(exceptions.len() as u64, false),
            "rfc_excs",
        ))?;
        for (i, exc) in exceptions.iter().enumerate() {
            // SAFETY: `excs` hat `exceptions.len()` Einträge, `i` liegt darin.
            let element = unsafe {
                llvm(self.builder.build_gep(
                    excs_ty,
                    excs,
                    &[self.i64t.const_int(i as u64, false)],
                    "rfc_exc_elem",
                ))?
            };
            self.dyn_fill(
                excs_ty,
                element,
                &[
                    self.lit(&exc.name).into(),
                    self.len(exc.name.encode_utf16().count()).into(),
                    self.i32t.const_int(exc.number as u64, false).into(),
                ],
            )?;
        }
        // Schritt 3: Aufruf. Die Laufzeit liefert SY-SUBRC.
        let rc = self.call_int(
            self.rt.rfc_call,
            &[
                self.lit(destination).into(),
                self.len(destination.encode_utf16().count()).into(),
                self.lit(name).into(),
                self.len(name.encode_utf16().count()).into(),
                args.into(),
                self.len(plans.len()).into(),
                excs.into(),
                self.len(exceptions.len()).into(),
            ],
        )?;
        self.set_sy_subrc(rc)?;
        self.check_pending_after_call()
    }

    /// `CALL FUNCTION lv_name ...` (FR-025): Argumentarray und EXCEPTIONS-Liste des Aufrufers aufbauen, den Namen zur
    /// Laufzeit suchen und den Wrapper aufrufen. Danach setzt der Aufruf SY-SUBRC und reicht eine anstehende
    /// Klassenausnahme weiter, wie beim statischen Aufruf.
    pub(super) fn emit_call_function_dynamic(
        &mut self,
        name: &Expr,
        actuals: &[FuncActual],
        exceptions: &[FuncException],
        line: usize,
    ) -> CResult<()> {
        let (name_ptr, name_len) = match self.eval(name, line)? {
            Val::Chars(p, n) => (p, n),
            _ => {
                return err(
                    line,
                    "CALL FUNCTION with a dynamic name needs a character field (strings are not supported yet)",
                )
            }
        };
        let Some((table, count)) = self.dyn_table else {
            return err(line, "Function module table missing");
        };
        let t = self.dyn_types();
        let args = llvm(self.builder.build_array_alloca(
            t.arg,
            self.i32t.const_int(actuals.len() as u64, false),
            "dyn_args",
        ))?;
        for (i, actual) in actuals.iter().enumerate() {
            if matches!(actual.kw, FuncKw::Changing | FuncKw::Tables)
                && !matches!(actual.expr, Expr::Var(_))
            {
                return err(
                    line,
                    format!(
                        "{} parameter '{}' of a dynamic CALL FUNCTION expects a variable",
                        actual.kw.keyword(),
                        actual.name
                    ),
                );
            }
            let (data, ty) = self.dyn_actual(&actual.expr, line)?;
            let desc = self
                .dyn_descriptor(ty)
                .unwrap_or_else(|| self.ptrt.const_null());
            // SAFETY: `args` ist ein Array aus `actuals.len()` Einträgen, `i` liegt darin.
            let element = unsafe {
                llvm(self.builder.build_gep(
                    t.arg,
                    args,
                    &[self.i64t.const_int(i as u64, false)],
                    "dyn_arg_elem",
                ))?
            };
            self.dyn_fill(
                t.arg,
                element,
                &[
                    self.lit(&actual.name).into(),
                    self.len(actual.name.encode_utf16().count()).into(),
                    self.i32t.const_int(dyn_dir(actual.kw), false).into(),
                    data.into(),
                    desc.into(),
                ],
            )?;
        }
        let excs = llvm(self.builder.build_array_alloca(
            t.exception,
            self.i32t.const_int(exceptions.len() as u64, false),
            "dyn_excs",
        ))?;
        for (i, exc) in exceptions.iter().enumerate() {
            // SAFETY: `excs` ist ein Array aus `exceptions.len()` Einträgen, `i` liegt darin.
            let element = unsafe {
                llvm(self.builder.build_gep(
                    t.exception,
                    excs,
                    &[self.i64t.const_int(i as u64, false)],
                    "dyn_exc_elem",
                ))?
            };
            self.dyn_fill(
                t.exception,
                element,
                &[
                    self.lit(&exc.name).into(),
                    self.len(exc.name.encode_utf16().count()).into(),
                    self.i32t.const_int(exc.number as u64, false).into(),
                ],
            )?;
        }
        let rc = self.call_int(
            self.rt.dyn_call,
            &[
                table.as_pointer_value().into(),
                self.i64t.const_int(count, false).into(),
                name_ptr.into(),
                self.len(name_len).into(),
                args.into(),
                self.len(actuals.len()).into(),
                excs.into(),
                self.len(exceptions.len()).into(),
            ],
        )?;
        self.set_sy_subrc(rc)?;
        self.check_pending_after_call()
    }
}
