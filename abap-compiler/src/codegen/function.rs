//! Funktionsbausteine (FR-021 Stufe 1): Rumpf, `CALL FUNCTION` mit Schnittstellenprüfung und `RAISE`.
//!
//! Ein Baustein wird wie eine FORM mit Zeigern übergeben. Zusätzlich nimmt er einen Zeiger auf den Ausnahmecode
//! entgegen. `RAISE name` setzt den Code auf die Position der Ausnahme im Kopf und verlässt den Baustein. Der
//! Aufrufer setzt daraus `SY-SUBRC` anhand seiner EXCEPTIONS-Liste um. Ist die Ausnahme dort nicht genannt und
//! auch kein `OTHERS` vorhanden, endet das Programm mit einem Laufzeitfehler.

use crate::lower::{FuncActual, FuncException, FuncKw, FunctionDef};

use super::*;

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
    pub(super) fn emit_raise_function(&mut self, code: i32, line: usize) -> CResult<()> {
        let Some(exit) = self.exit_fn else {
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
                    // Nicht angegebener optionaler Parameter: Initialwert in einem Temporär
                    let tmp = llvm(
                        self.builder
                            .build_alloca(self.temp_type(p.ty), "fm_default"),
                    )?;
                    self.init_value(&self.builder, tmp, p.ty)?;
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
}
