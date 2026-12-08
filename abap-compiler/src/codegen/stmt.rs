//! Statements und Kontrollfluss.

use super::create_data::Branches;
use super::layout::same_ty_ignoring_char_kind;
use super::*;
use crate::lower::{Routine, TableIndexOp};
use abap_rt::output::Conversion;

/// Text, in dem der Verteiler nach Feldsymbolen ohne festen Typ sucht. Bei Anweisungen mit Rumpf nur der Kopf: Die
/// Anweisungen im Rumpf werden einzeln verteilt, das Ziel von `LOOP ... ASSIGNING` und `READ TABLE` setzt die
/// Anweisung selbst (FR-032, Stufe 2).
fn header_text(s: &Stmt) -> String {
    match s {
        Stmt::Loop { table, .. } | Stmt::ReadTable { table, .. } => format!("{table:?}"),
        Stmt::If { branches, .. } => branches
            .iter()
            .map(|(condition, _)| format!("{condition:?}"))
            .collect(),
        Stmt::Case { subject, whens, .. } => {
            let values: Vec<&Vec<Expr>> = whens.iter().map(|(values, _)| values).collect();
            format!("{subject:?}{values:?}")
        }
        Stmt::Do { times, .. } => format!("{times:?}"),
        Stmt::While { cond, .. } => format!("{cond:?}"),
        Stmt::Try { .. } => String::new(),
        _ => format!("{s:?}"),
    }
}

impl<'ctx> Codegen<'ctx> {
    // --- Statements --------------------------------------------------------

    pub(super) fn emit_block(&mut self, stmts: &[Stmt]) -> CResult<()> {
        // Ein fehlerhaftes Statement wird gesammelt; die übrigen Statements werden weiter erzeugt.
        for s in stmts {
            trace!("emit statement {s:?}");
            let result = self.emit_stmt(s);
            self.collect(result);
            trace!("check pending");
            let check = self.check_pending_after_stmt();
            self.collect(check);
        }
        trace!("done with statements");
        Ok(())
    }

    /// Nach einer Anweisung: liegt eine Ausnahme vor (aus einem Methodenaufruf etwa), wird der Ablauf an dieser
    /// Stelle beendet und die Ausnahme weitergereicht. Die Anweisungen danach laufen nicht weiter
    /// (Spezifikation, Abschnitt 6.2 und 10).
    fn check_pending_after_stmt(&mut self) -> CResult<()> {
        self.check_pending()
    }

    /// Nach dem Aufruf einer FORM oder Methode: der Aufruf kann eine Ausnahme hinterlassen. Sie wird im Aufrufer
    /// behandelt oder weitergereicht; der Rest der Anweisung läuft dann nicht.
    pub(super) fn check_pending_after_call(&mut self) -> CResult<()> {
        self.check_pending()
    }

    /// Prüft das Ausnahme-Flag und reicht eine anstehende Ausnahme an dieser Stelle weiter.
    fn check_pending(&mut self) -> CResult<()> {
        if !self.current_open() {
            return Ok(());
        }
        let raised = self.new_block("exception_raised")?;
        let next = self.new_block("exception_next")?;
        let pending = self.call_int(self.rt.exception_pending, &[])?;
        let condition = llvm(self.builder.build_int_compare(
            IntPredicate::NE,
            pending,
            self.i32t.const_zero(),
            "exception_pending_check",
        ))?;
        llvm(
            self.builder
                .build_conditional_branch(condition, raised, next),
        )?;
        self.builder.position_at_end(raised);
        self.propagate_exception()?;
        self.builder.position_at_end(next);
        Ok(())
    }

    /// Reicht eine Ausnahme an der aktuellen Stelle weiter. Der Block endet danach.
    /// - Im TRY-Körper oder im CLEANUP eines inneren TRY: Cursor der Schleifen innerhalb des äußeren TRY
    ///   schließen, Sprung zur Behandlung.
    /// - Im Rumpf einer FORM oder Methode ohne TRY: alle Cursor der Routine schließen, Rumpf verlassen.
    /// - Im Hauptprogramm oder in einem MODULE: nicht behandelt, Laufzeitfehler (UNCAUGHT_EXCEPTION).
    pub(super) fn propagate_exception(&mut self) -> CResult<()> {
        if let Some(dispatch) = self.exception_target {
            let depth = self.exception_loop_depth;
            self.close_cursors(depth)?;
            llvm(self.builder.build_unconditional_branch(dispatch))?;
            return Ok(());
        }
        // Ausnahme verlässt den Rumpf: Austritt ohne Rückkopie der VALUE-Parameter (FR-028, R1)
        if let (true, Some(exit)) = (self.routine_exit, self.exception_exit_fn) {
            self.close_cursors(0)?;
            llvm(self.builder.build_unconditional_branch(exit))?;
            return Ok(());
        }
        self.call_void(self.rt.exception_unhandled, &[])?;
        llvm(self.builder.build_unreachable())?;
        Ok(())
    }

    /// Anweisung mit dynamischem Feldsymbol: je Typ der Typwelt ein Zweig mit festgelegtem Typ.
    /// Zur Laufzeit wählt der Typ-Tag den Zweig; passt keiner, meldet das Programm einen Typkonflikt.
    /// Jede Anweisung gibt am Ende ihre Zwischenwerte (DEC-Handles) frei. Nach einem Abschluss
    /// des Blocks (RETURN, EXIT) entfällt die Freigabe; der Speicher wird dann nicht zurückgegeben.
    pub(super) fn emit_stmt(&mut self, s: &Stmt) -> CResult<()> {
        let mark = self.call_int(self.rt.dec_mark, &[])?;
        self.stmt_marks.push(mark);
        let result = self.emit_stmt_dispatch(s);
        self.stmt_marks.pop();
        let open = self
            .builder
            .get_insert_block()
            .is_some_and(|b| b.get_terminator().is_none());
        if open {
            self.release_to(mark)?;
        }
        result
    }

    /// Gibt die Zwischenwerte seit der Marke frei. Vor jedem Sprung, der eine Anweisung verlässt,
    /// muss das geschehen, sonst bleiben ihre Zwischenwerte bis zum Programmende stehen.
    pub(super) fn release_to(&self, mark: IntValue<'ctx>) -> CResult<()> {
        self.call_void(self.rt.dec_release, &[mark.into()])
    }

    /// Marke der innersten Anweisung, die gerade übersetzt wird.
    pub(super) fn innermost_mark(&self) -> Option<IntValue<'ctx>> {
        self.stmt_marks.last().copied()
    }

    pub(super) fn emit_stmt_dispatch(&mut self, s: &Stmt) -> CResult<()> {
        // Deklarationen erzeugen keinen Code und brauchen keinen Typzweig
        if matches!(s, Stmt::FieldSymbol { .. } | Stmt::Data { .. }) {
            return self.emit_stmt_plain(s);
        }
        // ASSIGN dref->* setzt das Ziel selbst (FR-032); GET REFERENCE liest nur Zeiger und Tag
        if matches!(s, Stmt::AssignDeref { .. } | Stmt::GetReference { .. }) {
            return self.emit_stmt_plain(s);
        }
        // Geprüfter Zugriff: das innere ASSIGN geht durch den Dispatcher (Teil 4)
        if let Stmt::Guarded { inner, kind, line } = s {
            return self.emit_guarded(inner, *kind, *line);
        }
        // ASSIGN COMPONENT: das Ziel wird gesetzt, offen ist nur die Struktur (FR-032)
        if let Stmt::AssignComponent { structure, .. }
        | Stmt::AssignComponentDyn { structure, .. } = s
        {
            if self.is_open_fs(structure) {
                return self.emit_assign_component_open(&structure.clone(), s);
            }
            return self.emit_stmt_plain(s);
        }
        // ASSIGN setzt den Tag des Ziels selbst; nur die Quelle muss zur Laufzeit geprüft werden
        if let Stmt::AssignFs { fs, source, .. } = s {
            let source_open = self.dynamic_fs_names().contains(source);
            let target_open = self.var(fs, 0).is_ok_and(|v| v.ty == Ty::Dynamic);
            if source_open && !target_open {
                return self.emit_specialized(source, s);
            }
            return self.emit_stmt_plain(s);
        }
        let text = header_text(s);
        let used: Vec<String> = self
            .dynamic_fs_names()
            .into_iter()
            .filter(|n| text.contains(&format!("\"{n}\"")))
            .collect();
        // Mehrere offene Feldsymbole (FR-032 Stufe 2, Teil 4): eines nach dem anderen festlegen; im Zweig des ersten
        // geht die Anweisung wieder durch den Dispatcher. Das Ziel einer Zuweisung kommt zuletzt, damit sein
        // Schreibzweig die Werte der übrigen schon kennt.
        let target = match s {
            Stmt::Assign {
                target: Target::Var(v),
                ..
            } => Some(v.as_str()),
            _ => None,
        };
        let first = used
            .iter()
            .find(|n| Some(n.as_str()) != target)
            .or(used.first())
            .cloned();
        match first {
            None => self.emit_stmt_plain(s),
            Some(name) => self.emit_specialized(&name, s),
        }
    }

    /// Dynamische Feldsymbole im Gültigkeitsbereich, deren Typ in dieser Anweisung noch offen ist.
    fn dynamic_fs_names(&self) -> Vec<String> {
        let names: std::collections::BTreeSet<String> = self
            .vars
            .iter()
            .chain(self.globals.iter())
            .filter(|(n, v)| v.fs && v.ty == Ty::Dynamic && !self.fs_resolved(n))
            .map(|(n, _)| n.clone())
            .collect();
        names.into_iter().collect()
    }

    pub(super) fn emit_specialized(&mut self, name: &str, s: &Stmt) -> CResult<()> {
        // Eine innere Anweisung (im Rumpf von IF oder CASE) liest den Wert neu; ein Wert der äußeren Anweisung kann
        // inzwischen geändert sein (FR-032, Stufe 2)
        let outer = self.fs_values.remove(name);
        let result = self.emit_specialized_branches(name, s);
        if let Some(value) = outer {
            self.fs_values.insert(name.to_string(), value);
        }
        result
    }

    fn emit_specialized_branches(&mut self, name: &str, s: &Stmt) -> CResult<()> {
        let tag_slot = self.var(name, 0)?.tag.ok_or_else(|| CompileError {
            line: 0,
            message: format!("Field symbol '{name}' has no type tag"),
        })?;
        let tag =
            llvm(self.builder.build_load(self.ptrt, tag_slot, "spec_tag"))?.into_pointer_value();
        let end = self.new_block("fs_spec_end")?;
        // Ein Zweig, der für seinen Typ nicht übersetzbar ist, endet zur Laufzeit mit einem Fehler (FR-032). Scheitert
        // die Anweisung für jeden Typ, bleibt es beim Übersetzungsfehler.
        let mut branches = Branches::default();
        // Die Tags sind Laufzeitbeschreibungen (wie bei CREATE DATA): der generische Pfad entscheidet zur Laufzeit
        self.emit_runtime_fallback(name, s, tag, end, &mut branches)?;
        self.builder.position_at_end(end);
        branches.result()
    }

    pub(super) fn emit_stmt_plain(&mut self, s: &Stmt) -> CResult<()> {
        trace!("emit statement plain");
        match s {
            // Allokation erfolgt in `hoist`.
            Stmt::Data { .. } | Stmt::FieldSymbol { .. } => Ok(()),
            Stmt::Perform { name, args, line } => self.emit_perform(name, args, *line),
            Stmt::MethodCall {
                recv,
                method,
                args,
                receiving,
                line,
            } => self.emit_method_call(recv, method, args, receiving.as_ref(), *line),
            Stmt::CallFunction {
                name,
                params,
                exceptions,
                line,
            } => self.emit_call_function(name, params, exceptions, *line),
            Stmt::CallFunctionDynamic {
                name,
                params,
                exceptions,
                line,
            } => self.emit_call_function_dynamic(name, params, exceptions, *line),
            Stmt::CallFunctionRemote {
                name,
                destination,
                params,
                exceptions,
                interface,
                line,
            } => self.emit_call_function_remote(
                name,
                destination,
                interface.as_deref(),
                params,
                exceptions,
                *line,
            ),
            Stmt::RaiseFunction { code, line } => self.emit_raise_function(*code, *line),
            Stmt::CreateData {
                dref,
                shape: Some(ty),
                line,
                ..
            } => self.emit_create_data_shape(dref, *ty, *line),
            Stmt::CreateData {
                dref,
                name,
                length,
                decimals,
                line,
                ..
            } if length.is_some() || decimals.is_some() => {
                self.emit_create_data_sized(dref, name, length.as_ref(), decimals.as_ref(), *line)
            }
            Stmt::CreateData {
                dref,
                name,
                table,
                line,
                ..
            } => self.emit_create_data(dref, name, *table, *line),
            Stmt::AssignDeref { fs, dref, line } => self.emit_assign_deref(fs, dref, *line),
            Stmt::AssignComponentDyn {
                component,
                structure,
                target,
                line,
            } => self.emit_assign_component_dyn_static(component, structure, target, *line),
            Stmt::ExternalOperation { name, .. } => {
                let operation = self.lit(name);
                self.call_void(
                    self.rt.external_call,
                    &[
                        operation.into(),
                        self.len(name.encode_utf16().count()).into(),
                    ],
                )
            }
            Stmt::AssignFs { fs, source, line } => {
                let target = self.var(fs, *line)?.clone();
                if !target.fs {
                    return err(*line, format!("ASSIGN target '{fs}' is not a field symbol"));
                }
                let Some(tag_slot) = target.tag else {
                    return err(*line, format!("Field symbol '{fs}' has no type tag"));
                };
                let (p, ty) = self.data(source, *line)?;
                if ty == Ty::Dynamic {
                    // Quelle ist ein dynamisches Feldsymbol: Zeiger und Tag werden übernommen
                    let src = self.var(source, *line)?.clone();
                    let Some(src_tag) = src.tag else {
                        return err(*line, format!("Source '{source}' has no type tag"));
                    };
                    let tag = llvm(self.builder.build_load(self.ptrt, src_tag, "src_tag"))?
                        .into_pointer_value();
                    if target.ty != Ty::Dynamic {
                        // Typisiertes Ziel: Laufzeitprüfung des Aufbaus, sonst CASTING (wie bei ASSIGN in Ziel-Typen)
                        let Some(same) = self.tag_matches(tag, target.ty)? else {
                            return err(
                                *line,
                                format!("ASSIGN: no runtime check for field symbol '{fs}'"),
                            );
                        };
                        let ok = self.new_block("assign_dyn_ok")?;
                        let bad = self.new_block("assign_dyn_bad")?;
                        llvm(self.builder.build_conditional_branch(same, ok, bad))?;
                        self.builder.position_at_end(bad);
                        self.call_void(self.rt.type_mismatch, &[])?;
                        llvm(self.builder.build_unreachable())?;
                        self.builder.position_at_end(ok);
                        let descriptor = self.type_descriptor(target.ty, *line)?;
                        llvm(self.builder.build_store(target.slot, p))?;
                        llvm(self.builder.build_store(tag_slot, descriptor))?;
                        return Ok(());
                    }
                    llvm(self.builder.build_store(target.slot, p))?;
                    llvm(self.builder.build_store(tag_slot, tag))?;
                    return Ok(());
                }
                if target.ty != Ty::Dynamic
                    && !same_ty_ignoring_char_kind(target.ty, ty)
                    && self.fs_override.contains_key(source)
                {
                    // Spezialisierter Zweig mit anderem Typ: nur bei Erreichen zur Laufzeit ein Fehler
                    self.call_void(self.rt.type_mismatch, &[])?;
                    llvm(self.builder.build_unreachable())?;
                    let cont = self.new_block("fs_assign_cont")?;
                    self.builder.position_at_end(cont);
                    return Ok(());
                }
                if target.ty != Ty::Dynamic && !same_ty_ignoring_char_kind(target.ty, ty) {
                    return err(
                        *line,
                        format!("ASSIGN: '{source}' does not match field symbol '{fs}'"),
                    );
                }
                let descriptor = self.runtime_descriptor(ty, *line)?;
                llvm(self.builder.build_store(target.slot, p))?;
                llvm(self.builder.build_store(tag_slot, descriptor))?;
                Ok(())
            }
            Stmt::ExprStmt { expr, line } => {
                // Rückgabewert wird verworfen
                self.eval(expr, *line)?;
                Ok(())
            }
            Stmt::Raise { exception, line } => {
                let (pointer, ty) = self.data(exception, *line)?;
                let Ty::Ref(class_idx) = ty else {
                    return err(
                        *line,
                        format!("RAISE EXCEPTION expects an object reference: '{exception}'"),
                    );
                };
                let object = llvm(
                    self.builder
                        .build_load(self.ptrt, pointer, "exception_object"),
                )?
                .into_pointer_value();
                self.call_void(
                    self.rt.exception_raise,
                    &[
                        object.into(),
                        self.i64t.const_int(class_idx as u64 + 1, false).into(),
                    ],
                )?;
                self.propagate_exception()?;
                self.open_dead_block()
            }
            Stmt::Try {
                body,
                catches,
                cleanup,
                ..
            } => self.emit_try(body, catches, cleanup),
            Stmt::Return { .. } => {
                let Some(exit) = self.exit_fn else {
                    return err(0, "RETURN without routine");
                };
                // Offene Cursor aller Schleifen der Routine schließen (innerste zuerst)
                self.close_cursors(0)?;
                llvm(self.builder.build_unconditional_branch(exit))?;
                self.open_dead_block()
            }

            Stmt::Create {
                name,
                class,
                args,
                line,
            } => self.emit_create(name, class.as_deref(), args, *line),
            Stmt::Assign {
                target,
                value,
                line,
            } => {
                // Datenreferenz: Zeiger kopieren (FR-032 Stufe 2, Teil 4)
                if let Target::Var(name) = target {
                    if let Some(slot) = self.data_ref_slot_of(name) {
                        return self.emit_data_ref_assign(slot, value, *line);
                    }
                }
                self.assign_stmt(target, value, *line)
            }
            Stmt::AssignComponent {
                component,
                structure,
                target,
                line,
            } => {
                let (base, ty) = self.data(structure, *line)?;
                if !matches!(ty, Ty::Struct(_)) {
                    let target_symbol = self.var(target, *line)?.clone();
                    if !target_symbol.fs {
                        return err(
                            *line,
                            format!("ASSIGN target '{target}' is not a field symbol"),
                        );
                    }
                    llvm(
                        self.builder
                            .build_store(target_symbol.slot, self.ptrt.const_null()),
                    )?;
                    return Ok(());
                }
                let Ty::Struct(index) = ty else {
                    return err(
                        *line,
                        format!("'{structure}' is not a statically known structure"),
                    );
                };
                let layout = self.layouts[index].clone();
                let Some(field_index) =
                    layout.fields.iter().position(|(name, _)| name == component)
                else {
                    return err(
                        *line,
                        format!("Component '{component}' unknown in '{structure}'"),
                    );
                };
                let target_symbol = self.var(target, *line)?.clone();
                if !target_symbol.fs {
                    return err(
                        *line,
                        format!("ASSIGN target '{target}' is not a field symbol"),
                    );
                }
                let field_ty = layout.fields[field_index].1;
                // Feldsymbol ohne festen Typ: es bekommt den Tag der Komponente (FR-032)
                if let (Ty::Dynamic, Some(tag_slot)) = (target_symbol.ty, target_symbol.tag) {
                    let descriptor = self.runtime_descriptor(field_ty, *line)?;
                    let field = llvm(self.builder.build_struct_gep(
                        layout.st,
                        base,
                        field_index as u32,
                        "assigned_component",
                    ))?;
                    llvm(self.builder.build_store(target_symbol.slot, field))?;
                    llvm(self.builder.build_store(tag_slot, descriptor))?;
                    return Ok(());
                }
                if target_symbol.ty != field_ty {
                    return err(
                        *line,
                        format!(
                            "Component '{component}' has a different type than field symbol '{target}'"
                        ),
                    );
                }
                let field = llvm(self.builder.build_struct_gep(
                    layout.st,
                    base,
                    field_index as u32,
                    "assigned_component",
                ))?;
                llvm(self.builder.build_store(target_symbol.slot, field))?;
                Ok(())
            }
            Stmt::ReadTable {
                table,
                target,
                index,
                line,
            } => {
                let (handle, element) = self.table(table, *line)?;
                let target_symbol = self.var(target, *line)?.clone();
                // Feldsymbol ohne Typ: Typ-Tag des Zeilentyps (FR-032, Stufe 2)
                let open = target_symbol.fs && target_symbol.ty == Ty::Dynamic;
                if let (true, Some(tag_slot)) = (open, target_symbol.tag) {
                    let descriptor = self.runtime_descriptor(element.ty(), *line)?;
                    llvm(self.builder.build_store(tag_slot, descriptor))?;
                } else if !target_symbol.fs || target_symbol.ty != element.ty() {
                    return err(
                        *line,
                        format!("READ TABLE target '{target}' does not have the line type"),
                    );
                }
                let index = self.int_operand(index, *line)?;
                let index = self.int64(index)?;
                let zero_based = llvm(self.builder.build_int_sub(
                    index,
                    self.i64t.const_int(1, false),
                    "read_index",
                ))?;
                let row = self.call_ptr(self.rt.table_row, &[handle.into(), zero_based.into()])?;
                llvm(self.builder.build_store(target_symbol.slot, row))?;
                // SY-TABIX: die gelesene Zeile (`READ TABLE ... INDEX`, `doc/sprache.md`, 2a)
                self.set_sy_tabix(index)?;
                Ok(())
            }
            Stmt::ReadTableInto {
                table,
                target,
                index,
                line,
            } => self.emit_read_table_into(table, target, index, *line),
            Stmt::TableIndex {
                op,
                table,
                source,
                index,
                line,
            } => self.emit_table_index(*op, table, source.as_ref(), index, *line),
            Stmt::Clear { target, line } => {
                if let Target::Var(name) = target {
                    if let Ok((h, _)) = self.table(name, *line) {
                        return self.call_void(self.rt.table_clear, &[h.into()]);
                    }
                    if let Some(slot) = self.data_ref_slot_of(name) {
                        llvm(self.builder.build_store(slot, self.ptrt.const_null()))?;
                        return Ok(());
                    }
                }
                let dst = self.dest(target, *line)?;
                // CLEAR: Initialwert des Typs: Zahl 0, `c` Leerzeichen, `n`/`t` Nullen (FR-020), String leer
                match dst {
                    Dest::Ref(p, _) | Dest::Iface(p, _) => {
                        llvm(self.builder.build_store(p, self.ptrt.const_null()))?;
                    }
                    Dest::Mem(p, i) => self.init_value(&self.builder, p, Ty::Struct(i))?,
                    Dest::Int(p) => {
                        llvm(self.builder.build_store(p, self.i32t.const_zero()))?;
                    }
                    Dest::Bytes(p, n) => {
                        let zeros = self.ctx.i8_type().array_type(n as u32).const_zero();
                        llvm(self.builder.build_store(p, zeros))?;
                    }
                    Dest::XStr(p) => {
                        llvm(self.builder.build_store(p, self.ptrt.const_null()))?;
                    }
                    Dest::IntN(p, w) => {
                        llvm(
                            self.builder
                                .build_store(p, self.int_storage(w).const_zero()),
                        )?;
                    }
                    Dest::Packed(p, bytes, _) => {
                        llvm(self.builder.build_store(p, self.packed_zero(bytes)))?;
                    }
                    Dest::Chars(p, n, _) => {
                        let kind = self.target_char_kind(target, *line)?;
                        llvm(
                            self.builder
                                .build_store(p, self.const_chars(&kind.initial_text(n), n)),
                        )?;
                    }
                    Dest::Date(p) => {
                        llvm(
                            self.builder
                                .build_store(p, self.const_chars(DATE_INITIAL, DATE_LEN)),
                        )?;
                    }
                    Dest::Str(p) => {
                        let empty = self.empty_string_now()?;
                        llvm(self.builder.build_store(p, empty))?;
                    }
                }
                Ok(())
            }
            Stmt::Write {
                newline,
                value,
                conversion,
                line,
            } => {
                if *newline {
                    self.call_void(self.rt.newline, &[])?;
                } else {
                    self.call_void(self.rt.newfield, &[])?;
                }
                let Some(value) = value else {
                    return Ok(());
                };
                // Klassenroutine (FR-005 Stufe 2): Ausgabe über die statische Methode `output` der Klasse
                if let Some(Routine::Class(routine)) = conversion {
                    let call = Expr::StaticCall {
                        class: routine.to_lowercase(),
                        method: "output".into(),
                        args: vec![NamedArg {
                            name: None,
                            changing: None,
                            expr: value.clone(),
                        }],
                    };
                    let v = self.eval(&call, *line)?;
                    return self.write_value(v, *line);
                }
                let builtin = match conversion {
                    Some(Routine::Builtin(c)) => Some(*c),
                    _ => None,
                };
                // Datum `d` wird immer als TT.MM.JJJJ ausgegeben (FR-011), auch ohne Konvertierungsroutine
                let is_date = self.date_ref(value)?.is_some();
                let v = self.eval(value, *line)?;
                match v {
                    // Zeichenartige Werte: eine Laufzeitfunktion, die Konvertierung kommt als Code (`output`)
                    Val::Chars(p, n) => {
                        let code = builtin.or(is_date.then_some(Conversion::Datum));
                        let code = self
                            .i32t
                            .const_int(u64::from(Conversion::abi_code(code)), false);
                        self.call_void(
                            self.rt.write_chars,
                            &[p.into(), self.len(n).into(), code.into()],
                        )
                    }
                    v => match builtin {
                        Some(c) => err(
                            *line,
                            format!("Conversion routine '{}' needs a character field", c.name()),
                        ),
                        None => self.write_value(v, *line),
                    },
                }
            }
            Stmt::If {
                branches,
                otherwise,
                line,
            } => self.emit_if(branches, otherwise, *line),
            Stmt::Case {
                subject,
                whens,
                other,
                line,
            } => self.emit_case(subject, whens, other, *line),
            Stmt::Do { times, body, line } => self.emit_do(times.as_ref(), body, *line),
            Stmt::While { cond, body, line } => self.emit_while(cond, body, *line),
            Stmt::Exit { line } => {
                let Some(lp) = self.loops.last().copied() else {
                    return err(*line, "EXIT outside a loop");
                };
                llvm(self.builder.build_unconditional_branch(lp.exit))?;
                self.open_dead_block()
            }
            Stmt::Continue { line } => {
                let Some(lp) = self.loops.last().copied() else {
                    return err(*line, "CONTINUE outside a loop");
                };
                llvm(self.builder.build_unconditional_branch(lp.next))?;
                self.open_dead_block()
            }
            Stmt::Check { cond, line } => {
                let c = self.cond(cond, *line)?;
                // Nicht erfüllt: nächster Durchlauf (Schleife) bzw. Programmende (außerhalb)
                let target = match self.loops.last().copied() {
                    Some(lp) => lp.next,
                    None => self.exit_fn.expect("exit block missing"),
                };
                let cont = self.new_block("check_ok")?;
                llvm(self.builder.build_conditional_branch(c, cont, target))?;
                self.builder.position_at_end(cont);
                Ok(())
            }
            Stmt::Assert { cond, line } => {
                let condition = self.cond(cond, *line)?;
                let success = self.new_block("assert_ok")?;
                let failure = self.new_block("assert_failed")?;
                llvm(
                    self.builder
                        .build_conditional_branch(condition, success, failure),
                )?;
                self.builder.position_at_end(failure);
                self.call_void(self.rt.unbound, &[])?;
                llvm(self.builder.build_unreachable())?;
                self.builder.position_at_end(success);
                Ok(())
            }
            Stmt::Append { table, value, line } => {
                let (h, e) = self.table_target(table, *line)?;
                // Wert in einen temporären Speicherplatz bringen, dann die Bytes der Zeile anhängen
                let (tmp, tmp_dst) = self.temp(e)?;
                match value {
                    Some(value) => {
                        let v = self.eval(value, *line)?;
                        // Zeilenstruktur nur aus einer Struktur gleichen Typs. Die Zuweisung an eine
                        // Struktur verwirft Zeichenwerte sonst nicht mehr stillschweigend (B-5).
                        if let Elem::Struct(i) = e {
                            if !matches!(v, Val::Mem(_, j) if j == i) {
                                return err(*line, "Work area does not match the table type");
                            }
                        }
                        self.store(tmp_dst, v, *line)?;
                    }
                    // APPEND INITIAL LINE (B-4): Zeile mit den Initialwerten des Zeilentyps
                    None => self.init_value(&self.builder, tmp, e.ty())?,
                }
                self.call_void(
                    self.rt.table_append,
                    &[
                        h.into(),
                        tmp.into(),
                        self.len(self.elem_size(e) as usize).into(),
                    ],
                )?;
                // SY-TABIX: Zeilenindex der zuletzt angehängten Zeile (1-basiert) = Zeilenzahl nach dem Anhängen
                let count = self.call_int(self.rt.table_count, &[h.into()])?;
                self.set_sy_tabix(count)
            }
            Stmt::Loop {
                table,
                target,
                filter,
                body,
                line,
            } => self.emit_loop(table, target, filter.as_ref(), body, *line),
            Stmt::Describe {
                table,
                target,
                line,
            } => {
                let (h, _) = self.table(table, *line)?;
                let n = self.call_int(self.rt.table_count, &[h.into()])?;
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
            Stmt::Sql {
                id,
                params,
                target,
                line,
            } => self.emit_sql_select(*id, params, target, *line),
            Stmt::SqlLoop {
                id,
                params,
                target,
                body,
                line,
            } => self.emit_sql_loop(*id, params, target, body, *line),
            Stmt::SqlWrite {
                id,
                params,
                target,
                line,
            } => self.emit_sql_write(*id, params, target, *line),
            Stmt::SqlCommit { rollback, line } => self.emit_sql_commit(*rollback, *line),
            Stmt::Screen { op, line } => self.emit_screen_op(op, *line),
            Stmt::GetReference { dref, source, line } => {
                self.emit_get_reference(dref, source, *line)
            }
            Stmt::Guarded { inner, kind, line } => self.emit_guarded(inner, *kind, *line),
            Stmt::NotSupported { tokens } => {
                let keyword = tokens
                    .first()
                    .map(|t| t.text.to_uppercase())
                    .unwrap_or_default();
                let line = tokens.first().map_or(0, |t| t.line);
                err(line, format!("Unsupported statement: {keyword}"))
            }
        }
    }

    /// Schreibt einen Wert in ein Ziel, mit ABAP-Konvertierung.
    /// Typdeskriptor zur Laufzeit: {Art, Länge}. Art: 1 Ganzzahl, 2 Zeichen, 3 String, 4 Struktur.
    pub(super) fn type_descriptor(&self, ty: Ty, line: usize) -> CResult<PointerValue<'ctx>> {
        let (kind, len): (u64, u64) = match ty {
            Ty::Int => (1, 4),
            Ty::Char(n, _) => (2, n as u64),
            Ty::Date => (2, DATE_LEN as u64),
            Ty::Str => (3, 0),
            Ty::Struct(_) => (4, self.size_of(ty)),
            _ => return err(line, "ASSIGN to this type is not supported yet"),
        };
        let name = format!("abap_td_{kind}_{len}");
        if let Some(global) = self.module.get_global(&name) {
            return Ok(global.as_pointer_value());
        }
        let descriptor_ty = self.i32t.array_type(2);
        let global = self.module.add_global(descriptor_ty, None, &name);
        global.set_constant(true);
        global.set_initializer(&self.i32t.const_array(&[
            self.i32t.const_int(kind, false),
            self.i32t.const_int(len, false),
        ]));
        Ok(global.as_pointer_value())
    }

    /// Gibt einen Wert aus; Objekte, Strukturen und Tabellen sind nicht ausgabefähig.
    pub(super) fn write_value(&mut self, v: Val<'ctx>, line: usize) -> CResult<()> {
        match v {
            Val::Ref(..) | Val::Iface(..) => return err(line, "Object reference cannot be output"),
            Val::Mem(..) => return err(line, "Structure cannot be output (components only)"),
            Val::Table(_) => return err(line, "Internal table cannot be output"),
            Val::Int(i) => self.call_void(self.rt.write_int, &[i.into()])?,
            v @ Val::Dec(_) => {
                let h = self.dec_handle(v, line)?;
                self.write_packed(h)?
            }
            Val::Chars(p, n) => {
                // Ohne Konvertierungsroutine: Code 0 (siehe `abap_rt::output::Conversion::abi_code`)
                let plain = self.i32t.const_zero();
                self.call_void(
                    self.rt.write_chars,
                    &[p.into(), self.len(n).into(), plain.into()],
                )?
            }
            Val::Str(h) => self.call_void(self.rt.write_str, &[h.into()])?,
            // Bytes als Hex, je Byte zwei Großbuchstaben (FR-014, Festlegung in doc/sprache.md)
            Val::Bytes(p, n) => {
                self.call_void(self.rt.bytes_write, &[p.into(), self.len(n).into()])?
            }
            Val::XStr(h) => self.call_void(self.rt.xstr_write, &[h.into()])?,
        }
        Ok(())
    }

    /// Zuweisung. Dynamische Feldsymbole werden zur Laufzeit gegen ihren Typ-Tag geprüft.
    pub(super) fn assign_stmt(
        &mut self,
        target: &Target,
        value: &Expr,
        line: usize,
    ) -> CResult<()> {
        trace!(?target, ?value, "assign statement");
        if let Some(name) = self.table_target_name(target) {
            // Tabellenzuweisung: Zeilen der Quelle ersetzen den Inhalt des Ziels
            let dst = self.table(&name, line)?.0;
            let v = self.eval(value, line)?;
            let Val::Table(src) = v else {
                return err(
                    line,
                    format!("Internal table '{name}' can only be assigned a table"),
                );
            };
            return self.call_void(self.rt.table_assign, &[dst.into(), src.into()]);
        }
        // Der Wert zuerst: ein Fehler im Ausdruck (z. B. unbekannter Name) geht vor dem Ziel
        let v = self.eval(value, line)?;
        let dst = self.dest(target, line)?;
        self.store(dst, v, line)
    }

    /// Name eines Schreibziels, wenn es eine interne Tabelle ist. Erzeugt keinen Code.
    /// Suchreihenfolge wie in `data_base`: lokal, Attribut des Objekts, Programmvariable.
    fn table_target_name(&self, target: &Target) -> Option<String> {
        let Target::Var(name) = target else {
            return None;
        };
        let ty = if let Some(v) = self.vars.get(name) {
            v.ty
        } else if let Some((_, c)) = self.self_ctx {
            let layout = &self.layouts[self.classes[c].struct_idx];
            layout.fields.iter().find(|(n, _)| n == name)?.1
        } else {
            self.globals.get(name)?.ty
        };
        matches!(ty, Ty::Table(_)).then(|| name.clone())
    }

    pub(super) fn store(&mut self, dst: Dest<'ctx>, v: Val<'ctx>, line: usize) -> CResult<()> {
        match dst {
            Dest::Ref(slot, c) => match v {
                Val::Ref(obj, c2) if c == c2 => {
                    llvm(self.builder.build_store(slot, obj))?;
                    Ok(())
                }
                Val::Iface(..) => err(
                    line,
                    "Interface reference cannot be assigned to a class reference (CAST not supported yet)",
                ),
                _ => err(line, "Object reference does not match the target type"),
            },
            // Upcast: Objekt einer Klasse, die das Interface implementiert; Interface-Referenz nur gleichen Typs
            Dest::Iface(slot, i) => match v {
                Val::Ref(obj, c) if self.implements(c, i) => {
                    llvm(self.builder.build_store(slot, obj))?;
                    Ok(())
                }
                Val::Ref(_, c) => err(
                    line,
                    format!(
                        "Class '{}' does not implement interface '{}'",
                        self.classes[c].name, self.ifaces[i].name
                    ),
                ),
                Val::Iface(obj, j) if i == j => {
                    llvm(self.builder.build_store(slot, obj))?;
                    Ok(())
                }
                _ => err(line, "Object reference does not match the target type"),
            },
            Dest::Mem(p, i) => match v {
                // Struktur-Zuweisung kopiert alle Komponenten (gleicher Typ)
                Val::Mem(src, j) if i == j => {
                    let val = llvm(self.builder.build_load(
                        self.llvm_ty(Ty::Struct(i)),
                        src,
                        "cp",
                    ))?;
                    llvm(self.builder.build_store(p, val))?;
                    Ok(())
                }
                Val::Mem(..) => err(
                    line,
                    "Structure can only be assigned to a structure of the same type",
                ),
                // Zeichenwert an eine flache Struktur (B-5): links beginnend auf die Länge der Struktur
                // gebracht und auf die Komponenten verteilt, statt wie früher stillschweigend verworfen
                Val::Chars(sp, sl) => self.store_chars_to_struct(p, i, sp, sl, line),
                Val::Str(_) => err(
                    line,
                    "String cannot be assigned to a structure (not supported yet)",
                ),
                _ => err(line, "Value cannot be assigned to a structure"),
            },
            Dest::Packed(p, bytes, scale) => self.store_packed(p, bytes, scale, v, line),
            // TYPE i: 64-Bit-Ergebnis wird auf i32 geprüft, sonst Abbruch (Überlauf)
            Dest::Int(p) => match v {
                Val::Int(i) => {
                    let i32v = self.checked_i32(i)?;
                    llvm(self.builder.build_store(p, i32v))?;
                    Ok(())
                }
                // DEC -> ganze Zahl: Nachkommastellen fallen weg (zur Null hin), dann Bereichsprüfung
                Val::Dec(h) => {
                    let i = self.dec_to_int64(h)?;
                    let i32v = self.checked_i32(i)?;
                    llvm(self.builder.build_store(p, i32v))?;
                    Ok(())
                }
                Val::Mem(..) => err(line, "Structure cannot be assigned to an integer field"),
                _ => err(line, "Text cannot be assigned to an integer field"),
            },
            // INT1, INT2, INT8: Bereichsprüfung des Formats, dann Speicherbreite des Formats
            Dest::IntN(p, w) => match v {
                Val::Int(i) => self.store_int_n(p, w, i),
                Val::Dec(h) => {
                    let i = self.dec_to_int64(h)?;
                    self.store_int_n(p, w, i)
                }
                Val::Mem(..) => err(line, "Structure cannot be assigned to an integer field"),
                _ => err(line, "Text cannot be assigned to an integer field"),
            },
            // Datum (FR-011): Zuweisung wie an ein Zeichenfeld der Länge 8, danach Regel für Leerzeichen
            Dest::Date(p) => {
                // Ganze Zahl an d: Verhalten nicht belegt (nur 0 ist in der Doku genannt), daher kein stiller Wert
                if matches!(v, Val::Int(_)) {
                    return err(line, "Assignment of an integer to a date field is not supported yet");
                }
                self.store(Dest::Chars(p, DATE_LEN, CharKind::C), v, line)?;
                self.call_void(
                    self.rt.date_normalize,
                    &[p.into(), self.len(DATE_LEN).into()],
                )
            }
            Dest::Chars(p, n, kind) => match v {
                Val::Ref(..) | Val::Iface(..) => err(
                    line,
                    "Object reference cannot be assigned to a character field",
                ),
                Val::Table(_) => err(line, "Table cannot be assigned to a character field"),
                // Zuweisung kürzt bzw. füllt mit Leerzeichen auf
                Val::Chars(sp, sl) => self.call_void(
                    self.rt.chars_move,
                    &[p.into(), self.len(n).into(), sp.into(), self.len(sl).into()],
                ),
                Val::Str(h) => self.call_void(
                    self.rt.str_to_chars,
                    &[p.into(), self.len(n).into(), h.into()],
                ),
                // Ganze Zahl an `n`: Betrag mit führenden Nullen, links abgeschnitten (ABAP-Regel i → n)
                Val::Int(i) if kind == CharKind::N => self.call_void(
                    self.rt.int_to_num,
                    &[p.into(), self.len(n).into(), i.into()],
                ),
                // Ganze Zahl (FR-004): Ziffern und Vorzeichen nach der Regel aus FR-004, kein Fehler bei Überlauf
                Val::Int(i) => self.call_void(
                    self.rt.int_to_chars,
                    &[p.into(), self.len(n).into(), i.into()],
                ),
                // Dezimalzahl -> Zeichenfeld: Regel nicht belegt, daher weiter nicht unterstützt
                Val::Dec(_) => err(
                    line,
                    "Number cannot be assigned to a character field (not supported yet)",
                ),
                Val::Mem(..) => err(line, "Structure cannot be assigned to a character field"),
                Val::Bytes(..) | Val::XStr(_) => {
                    err(line, "Byte field cannot be assigned to a character field (not supported yet)")
                }
            },
            // Bytefeld: rechts abschneiden bzw. mit X'00' auffüllen. Zeichen und Zahlen sind nicht belegt (FR-014).
            Dest::Bytes(p, n) => {
                let (sp, sl) = match v {
                    v @ (Val::Bytes(..) | Val::XStr(_)) => self.bytes_view(v, line)?,
                    Val::Chars(..) => {
                        return err(line, "Character field cannot be assigned to a byte field (not supported yet)")
                    }
                    Val::Int(_) | Val::Dec(_) => {
                        return err(line, "Number cannot be assigned to a byte field (not supported yet)")
                    }
                    Val::Str(_) => {
                        return err(line, "String cannot be assigned to a byte field (not supported yet)")
                    }
                    Val::Mem(..) => return err(line, "Structure cannot be assigned to a byte field"),
                    Val::Ref(..) | Val::Iface(..) => {
                        return err(line, "Object reference cannot be assigned to a byte field")
                    }
                    Val::Table(_) => return err(line, "Table cannot be assigned to a byte field"),
                };
                self.call_void(
                    self.rt.bytes_move,
                    &[p.into(), self.len(n).into(), sp.into(), sl.into()],
                )
            }
            // xstring: Bytefeld wird vollständig übernommen, Handle wird geteilt (Werte sind unveränderlich)
            Dest::XStr(slot) => {
                let h = match v {
                    Val::XStr(h) => h,
                    Val::Bytes(sp, sn) => {
                        self.call_ptr(self.rt.xstr_new, &[sp.into(), self.len(sn).into()])?
                    }
                    Val::Chars(..) => {
                        return err(line, "Character field cannot be assigned to a xstring (not supported yet)")
                    }
                    Val::Int(_) | Val::Dec(_) => {
                        return err(line, "Number cannot be assigned to a xstring (not supported yet)")
                    }
                    Val::Str(_) => {
                        return err(line, "String cannot be assigned to a xstring (not supported yet)")
                    }
                    Val::Mem(..) => return err(line, "Structure cannot be assigned to a xstring"),
                    Val::Ref(..) | Val::Iface(..) => {
                        return err(line, "Object reference cannot be assigned to a xstring")
                    }
                    Val::Table(_) => return err(line, "Table cannot be assigned to a xstring"),
                };
                llvm(self.builder.build_store(slot, h))?;
                Ok(())
            }
            Dest::Str(slot) => {
                let h = match v {
                    Val::Str(h) => h,
                    Val::Bytes(..) | Val::XStr(_) => {
                        return err(line, "Byte field cannot be assigned to a string (not supported yet)")
                    }
                    // Zeichenfeld -> String: nachgestellte Leerzeichen entfallen
                    Val::Chars(sp, sl) => {
                        self.call_ptr(self.rt.str_from_chars, &[sp.into(), self.len(sl).into()])?
                    }
                    Val::Int(_) | Val::Dec(_) => {
                        return err(
                            line,
                            "Number cannot be assigned to a string (not supported yet)",
                        )
                    }
                    Val::Mem(..) => return err(line, "Structure cannot be assigned to a string"),
                    Val::Ref(..) | Val::Iface(..) => {
                        return err(line, "Object reference cannot be assigned to a string")
                    }
                    Val::Table(_) => return err(line, "Table cannot be assigned to a string"),
                };
                llvm(self.builder.build_store(slot, h))?;
                Ok(())
            }
        }
    }

    /// Zeichenlänge einer flachen Struktur (B-5): Summe der Längen aller Komponenten, wenn jede
    /// zeichenartig ist (`c`, `d` oder eine verschachtelte flache Struktur). Sonst `None`.
    fn flat_char_len(&self, i: usize) -> Option<usize> {
        let mut total = 0;
        for (_, fty) in &self.layouts[i].fields {
            total += match fty {
                Ty::Char(n, _) => *n,
                Ty::Date => DATE_LEN,
                Ty::Struct(j) => self.flat_char_len(*j)?,
                _ => return None,
            };
        }
        Some(total)
    }

    /// Zeichenwert an eine flache Struktur (B-5): Der Wert wird linksbündig auf die volle Länge der
    /// Struktur gebracht (gekürzt bzw. mit Leerzeichen aufgefüllt) und danach auf die Komponenten verteilt.
    fn store_chars_to_struct(
        &mut self,
        p: PointerValue<'ctx>,
        i: usize,
        sp: PointerValue<'ctx>,
        sl: usize,
        line: usize,
    ) -> CResult<()> {
        let Some(total) = self.flat_char_len(i) else {
            return err(
                line,
                "Character value can only be assigned to a flat structure of character fields (not supported yet)",
            );
        };
        let (tmp, tmp_dst) = self.temp(Elem::Char(total, CharKind::C))?;
        self.store(tmp_dst, Val::Chars(sp, sl), line)?;
        self.distribute_chars(p, i, tmp, line)
    }

    /// Verteilt ein Zeichenfeld der Länge der Struktur `i` von links nach rechts auf die Komponenten.
    fn distribute_chars(
        &mut self,
        p: PointerValue<'ctx>,
        i: usize,
        src: PointerValue<'ctx>,
        line: usize,
    ) -> CResult<()> {
        let layout = self.layouts[i].clone();
        let mut off = 0usize;
        for (k, (_, fty)) in layout.fields.iter().enumerate() {
            let fp = llvm(
                self.builder
                    .build_struct_gep(layout.st, p, k as u32, "flat_comp"),
            )?;
            let sub = self.slice_ptr(src, off)?;
            let n = match fty {
                Ty::Char(n, kind) => {
                    self.store(Dest::Chars(fp, *n, *kind), Val::Chars(sub, *n), line)?;
                    *n
                }
                Ty::Date => {
                    self.store(Dest::Date(fp), Val::Chars(sub, DATE_LEN), line)?;
                    DATE_LEN
                }
                Ty::Struct(j) => {
                    let Some(n) = self.flat_char_len(*j) else {
                        return err(
                            line,
                            "Character value can only be assigned to a flat structure of character fields (not supported yet)",
                        );
                    };
                    self.distribute_chars(fp, *j, sub, line)?;
                    n
                }
                _ => {
                    return err(
                        line,
                        "Character value can only be assigned to a flat structure of character fields (not supported yet)",
                    )
                }
            };
            off += n;
        }
        Ok(())
    }

    pub(super) fn emit_if(
        &mut self,
        branches: &[(Cond, Vec<Stmt>)],
        otherwise: &[Stmt],
        line: usize,
    ) -> CResult<()> {
        let merge = self.new_block("endif")?;
        for (cond, body) in branches {
            let result = self.cond(cond, line);
            let fallback = self.ctx.bool_type().const_zero();
            let c = self.defer(result, fallback);
            let then = self.new_block("then")?;
            let next = self.new_block("elif")?;
            llvm(self.builder.build_conditional_branch(c, then, next))?;
            self.builder.position_at_end(then);
            self.emit_block(body)?;
            self.br_if_open(merge)?;
            self.builder.position_at_end(next);
        }
        self.emit_block(otherwise)?;
        self.br_if_open(merge)?;
        self.builder.position_at_end(merge);
        Ok(())
    }

    pub(super) fn emit_case(
        &mut self,
        subject: &Expr,
        whens: &[(Vec<Expr>, Vec<Stmt>)],
        other: &[Stmt],
        line: usize,
    ) -> CResult<()> {
        let subj = self.eval(subject, line)?;
        let merge = self.new_block("endcase")?;
        for (values, body) in whens {
            // Bedingung: subject = v1 OR subject = v2 ...
            let mut any: Option<IntValue<'ctx>> = None;
            for v in values {
                let result = self
                    .eval(v, line)
                    .and_then(|rhs| self.compare(CmpOp::Eq, subj, rhs, line));
                let fallback = self.ctx.bool_type().const_zero();
                let eq = self.defer(result, fallback);
                any = Some(match any {
                    None => eq,
                    Some(prev) => llvm(self.builder.build_or(prev, eq, "when_or"))?,
                });
            }
            let c = any.expect("WHEN without values is caught in lowering");
            let then = self.new_block("when")?;
            let next = self.new_block("when_next")?;
            llvm(self.builder.build_conditional_branch(c, then, next))?;
            self.builder.position_at_end(then);
            self.emit_block(body)?;
            self.br_if_open(merge)?;
            self.builder.position_at_end(next);
        }
        self.emit_block(other)?;
        self.br_if_open(merge)?;
        self.builder.position_at_end(merge);
        Ok(())
    }

    pub(super) fn emit_do(
        &mut self,
        times: Option<&Expr>,
        body: &[Stmt],
        line: usize,
    ) -> CResult<()> {
        // Anzahl wird einmal ausgewertet und in einem versteckten Zähler gehalten.
        let counter_limit = match times {
            Some(e) => {
                let n = match self.eval(e, line)? {
                    Val::Int(i) => i,
                    _ => return err(line, "DO count must be an integer"),
                };
                let limit = llvm(self.alloca.build_alloca(self.i32t, "do_limit"))?;
                let cnt = llvm(self.alloca.build_alloca(self.i32t, "do_counter"))?;
                // Zähler bei jedem Eintritt zurücksetzen (wichtig bei Verschachtelung)
                llvm(self.builder.build_store(cnt, self.i32t.const_zero()))?;
                // Die Schleifenzähler sind 32 Bit; eine Anzahl außerhalb von i32 bricht ab
                let n32 = self.checked_i32(n)?;
                llvm(self.builder.build_store(limit, n32))?;
                Some((cnt, limit))
            }
            None => None,
        };

        let head = self.new_block("do_head")?;
        let bodyb = self.new_block("do_body")?;
        let latch = self.new_block("do_latch")?;
        let exit = self.new_block("do_exit")?;
        self.br_if_open(head)?;

        self.builder.position_at_end(head);
        match counter_limit {
            Some((cnt, limit)) => {
                let cur = llvm(self.builder.build_load(self.i32t, cnt, "cnt"))?.into_int_value();
                let lim = llvm(self.builder.build_load(self.i32t, limit, "lim"))?.into_int_value();
                let more =
                    llvm(
                        self.builder
                            .build_int_compare(IntPredicate::SLT, cur, lim, "more"),
                    )?;
                llvm(self.builder.build_conditional_branch(more, bodyb, exit))?;
            }
            None => {
                llvm(self.builder.build_unconditional_branch(bodyb))?;
            }
        }

        self.builder.position_at_end(bodyb);
        self.loops.push(LoopCtx {
            exit,
            next: latch,
            cursor: None,
        });
        self.emit_block(body)?;
        self.loops.pop();
        self.br_if_open(latch)?;

        self.builder.position_at_end(latch);
        if let Some(mark) = self.innermost_mark() {
            self.release_to(mark)?;
        }
        if let Some((cnt, _)) = counter_limit {
            let cur = llvm(self.builder.build_load(self.i32t, cnt, "cnt"))?.into_int_value();
            let inc = llvm(
                self.builder
                    .build_int_add(cur, self.i32t.const_int(1, false), "inc"),
            )?;
            llvm(self.builder.build_store(cnt, inc))?;
        }
        llvm(self.builder.build_unconditional_branch(head))?;

        self.builder.position_at_end(exit);
        Ok(())
    }

    pub(super) fn emit_while(&mut self, cond: &Cond, body: &[Stmt], line: usize) -> CResult<()> {
        let head = self.new_block("while_head")?;
        let bodyb = self.new_block("while_body")?;
        let exit = self.new_block("while_exit")?;
        self.br_if_open(head)?;

        self.builder.position_at_end(head);
        // Rücksprung zum Kopf (auch CONTINUE): Zwischenwerte des vorigen Durchlaufs freigeben
        if let Some(mark) = self.innermost_mark() {
            self.release_to(mark)?;
        }
        let c = self.cond(cond, line)?;
        llvm(self.builder.build_conditional_branch(c, bodyb, exit))?;

        self.builder.position_at_end(bodyb);
        self.loops.push(LoopCtx {
            exit,
            next: head,
            cursor: None,
        });
        self.emit_block(body)?;
        self.loops.pop();
        self.br_if_open(head)?;

        self.builder.position_at_end(exit);
        Ok(())
    }

    /// SY-TABIX auf `index` setzen, wenn `ok` gilt; sonst bleibt der bisherige Wert (FR-033).
    fn set_sy_tabix_if(&self, ok: IntValue<'ctx>, index: IntValue<'ctx>) -> CResult<()> {
        let slot = self.sy_slot("sy-tabix")?;
        let before =
            llvm(self.builder.build_load(self.i32t, slot, "tabix_before"))?.into_int_value();
        let before = llvm(
            self.builder
                .build_int_s_extend(before, self.i64t, "tabix_before64"),
        )?;
        let value =
            llvm(self.builder.build_select(ok, index, before, "tabix_sel"))?.into_int_value();
        self.set_sy_tabix(value)
    }

    /// READ TABLE itab INDEX n INTO wa (FR-033). Der Index ist 1-basiert; `SY-SUBRC` 4 heißt: Zeile fehlt,
    /// `wa` bleibt dann unverändert.
    pub(super) fn emit_read_table_into(
        &mut self,
        table: &str,
        target: &str,
        index: &Expr,
        line: usize,
    ) -> CResult<()> {
        let (handle, element) = self.table(table, line)?;
        if self.var(target, line)?.fs {
            return err(
                line,
                format!("READ TABLE INTO target '{target}' must be a work area"),
            );
        }
        let (dst, ty) = self.data(target, line)?;
        if ty != element.ty() {
            return err(
                line,
                format!("READ TABLE target '{target}' does not have the line type"),
            );
        }
        let index = self.int_operand(index, line)?;
        let index = self.int64(index)?;
        let zero_based = llvm(self.builder.build_int_sub(
            index,
            self.i64t.const_int(1, false),
            "read_index",
        ))?;
        let size = self.len(self.elem_size(element) as usize);
        let rc = self.call_int(
            self.rt.table_read_index,
            &[handle.into(), zero_based.into(), dst.into(), size.into()],
        )?;
        self.set_read_result(rc, index)
    }

    /// DELETE, INSERT und MODIFY mit `INDEX` auf einer internen Tabelle (FR-033). Der Index ist 1-basiert.
    pub(super) fn emit_table_index(
        &mut self,
        op: TableIndexOp,
        table: &str,
        source: Option<&Expr>,
        index: &Expr,
        line: usize,
    ) -> CResult<()> {
        let (handle, element) = self.table(table, line)?;
        let index = self.int_operand(index, line)?;
        let index = self.int64(index)?;
        let zero_based = llvm(self.builder.build_int_sub(
            index,
            self.i64t.const_int(1, false),
            "index_zero_based",
        ))?;
        let rc = match op {
            TableIndexOp::Delete => self.call_int(
                self.rt.table_delete_index,
                &[handle.into(), zero_based.into()],
            )?,
            TableIndexOp::Insert | TableIndexOp::Modify => {
                let Some(source) = source else {
                    return err(line, "Table operation expects a work area");
                };
                // Wie bei APPEND: Zeile in einen temporären Speicherplatz bringen, dann die Bytes übernehmen
                let v = self.eval(source, line)?;
                if let Elem::Struct(i) = element {
                    if !matches!(v, Val::Mem(_, j) if j == i) {
                        return err(line, "Work area does not match the table type");
                    }
                }
                let (tmp, tmp_dst) = self.temp(element)?;
                self.store(tmp_dst, v, line)?;
                let size = self.len(self.elem_size(element) as usize);
                let f = match op {
                    TableIndexOp::Insert => self.rt.table_insert_index,
                    _ => self.rt.table_modify_index,
                };
                self.call_int(
                    f,
                    &[handle.into(), tmp.into(), size.into(), zero_based.into()],
                )?
            }
        };
        let subrc = llvm(self.builder.build_int_truncate(rc, self.i32t, "subrc"))?;
        self.set_sy_subrc(subrc)?;
        if op != TableIndexOp::Delete {
            let ok = llvm(self.builder.build_int_compare(
                IntPredicate::EQ,
                rc,
                self.i64t.const_zero(),
                "index_ok",
            ))?;
            self.set_sy_tabix_if(ok, index)?;
        }
        Ok(())
    }

    /// SY-SUBRC aus dem Ergebnis der Laufzeit setzen; bei Erfolg wird SY-TABIX auf den Index gesetzt.
    fn set_read_result(&self, rc: IntValue<'ctx>, index: IntValue<'ctx>) -> CResult<()> {
        let subrc = llvm(self.builder.build_int_truncate(rc, self.i32t, "subrc"))?;
        self.set_sy_subrc(subrc)?;
        let ok = llvm(self.builder.build_int_compare(
            IntPredicate::EQ,
            rc,
            self.i64t.const_zero(),
            "read_ok",
        ))?;
        self.set_sy_tabix_if(ok, index)
    }

    /// LOOP AT tabelle INTO wa | ASSIGNING <fs>: Index läuft von 0 bis zur aktuellen Zeilenanzahl.
    pub(super) fn emit_loop(
        &mut self,
        table: &str,
        target: &LoopTarget,
        filter: Option<&LoopFilter>,
        body: &[Stmt],
        line: usize,
    ) -> CResult<()> {
        let (h, e) = self.table(table, line)?;
        self.emit_row_loop(h, body, &mut |cg, row, latch| {
            cg.enter_loop_row(row, e, target, filter, latch, line)
        })
    }

    /// Schleife über die Zeilen der Tabelle `h`. `enter` setzt das Ziel für die Zeile `row`; mit einem Sprung nach
    /// `latch` überspringt es die Zeile (`WHERE`). Danach folgt der Rumpf.
    pub(super) fn emit_row_loop(
        &mut self,
        h: PointerValue<'ctx>,
        body: &[Stmt],
        enter: &mut dyn FnMut(&mut Self, PointerValue<'ctx>, BasicBlock<'ctx>) -> CResult<()>,
    ) -> CResult<()> {
        let idx = llvm(self.alloca.build_alloca(self.i64t, "loop_idx"))?;
        llvm(self.builder.build_store(idx, self.i64t.const_zero()))?;
        // Anzahl der Zeilen wird beim Start festgelegt; in der Schleife angehängte Zeilen werden nicht durchlaufen
        let limit = llvm(self.alloca.build_alloca(self.i64t, "loop_limit"))?;
        let n0 = self.call_int(self.rt.table_count, &[h.into()])?;
        llvm(self.builder.build_store(limit, n0))?;
        // SY-TABIX vor der Schleife: nach ENDLOOP steht wieder dieser Wert (`doc/sprache.md`, 2a)
        let sy_tabix = self.sy_slot("sy-tabix")?;
        let tabix_before = llvm(self.builder.build_load(self.i32t, sy_tabix, "tabix_before"))?;

        let head = self.new_block("loop_head")?;
        let bodyb = self.new_block("loop_body")?;
        let latch = self.new_block("loop_latch")?;
        let exit = self.new_block("loop_exit")?;
        self.br_if_open(head)?;

        self.builder.position_at_end(head);
        let cur = llvm(self.builder.build_load(self.i64t, idx, "li"))?.into_int_value();
        let cnt = llvm(self.builder.build_load(self.i64t, limit, "lim"))?.into_int_value();
        let more = llvm(
            self.builder
                .build_int_compare(IntPredicate::SLT, cur, cnt, "more"),
        )?;
        llvm(self.builder.build_conditional_branch(more, bodyb, exit))?;

        self.builder.position_at_end(bodyb);
        let cur_b = llvm(self.builder.build_load(self.i64t, idx, "lb"))?.into_int_value();
        // SY-TABIX: Zeilenindex der aktuellen Zeile, 1-basiert
        let row_number = llvm(self.builder.build_int_add(
            cur_b,
            self.i64t.const_int(1, false),
            "tabix_row",
        ))?;
        self.set_sy_tabix(row_number)?;
        let row = self.call_ptr(self.rt.table_row, &[h.into(), cur_b.into()])?;
        enter(self, row, latch)?;
        self.loops.push(LoopCtx {
            exit,
            next: latch,
            cursor: None,
        });
        self.emit_block(body)?;
        self.loops.pop();
        self.br_if_open(latch)?;

        self.builder.position_at_end(latch);
        if let Some(mark) = self.innermost_mark() {
            self.release_to(mark)?;
        }
        let cur_l = llvm(self.builder.build_load(self.i64t, idx, "ll"))?.into_int_value();
        let inc = llvm(
            self.builder
                .build_int_add(cur_l, self.i64t.const_int(1, false), "linc"),
        )?;
        llvm(self.builder.build_store(idx, inc))?;
        llvm(self.builder.build_unconditional_branch(head))?;

        self.builder.position_at_end(exit);
        llvm(self.builder.build_store(sy_tabix, tabix_before))?;
        Ok(())
    }

    /// Setzt `SY-TABIX` auf den 1-basierten Zeilenindex `index` (`doc/sprache.md`, 2a).
    pub(super) fn set_sy_tabix(&self, index: IntValue<'ctx>) -> CResult<()> {
        let slot = self.sy_slot("sy-tabix")?;
        let narrow = llvm(
            self.builder
                .build_int_truncate(index, self.i32t, "tabix_narrow"),
        )?;
        llvm(self.builder.build_store(slot, narrow))?;
        Ok(())
    }

    /// Ziel einer `LOOP`-Zeile setzen (Arbeitsbereich oder Feldsymbol) und `WHERE` prüfen.
    fn enter_loop_row(
        &mut self,
        row: PointerValue<'ctx>,
        e: Elem,
        target: &LoopTarget,
        filter: Option<&LoopFilter>,
        latch: BasicBlock<'ctx>,
        line: usize,
    ) -> CResult<()> {
        match target {
            LoopTarget::Into(wa) => {
                let (wp, wty) = self.data(wa, line)?;
                if wty != e.ty() {
                    return err(
                        line,
                        format!("Work area does not match the table type: '{wa}'"),
                    );
                }
                let v = self.read_row(row, e)?;
                let dst = self.dest_of(wty, wp, line)?;
                self.store(dst, v, line)?;
            }
            LoopTarget::Assigning(fs) => {
                let v = self.var(fs, line)?;
                if !v.fs {
                    return err(line, format!("ASSIGNING expects a field symbol: '{fs}'"));
                }
                // Feldsymbol ohne Typ: Typ-Tag des Zeilentyps (FR-032, Stufe 2)
                if let (Ty::Dynamic, Some(tag_slot)) = (v.ty, v.tag) {
                    let slot = v.slot;
                    let descriptor = self.runtime_descriptor(e.ty(), line)?;
                    llvm(self.builder.build_store(tag_slot, descriptor))?;
                    llvm(self.builder.build_store(slot, row))?;
                    return self.loop_filter(row, e, filter, latch, line);
                }
                if v.ty != e.ty() {
                    return err(
                        line,
                        format!("Field symbol does not match the table type: '{fs}'"),
                    );
                }
                llvm(self.builder.build_store(v.slot, row))?;
            }
        }
        self.loop_filter(row, e, filter, latch, line)
    }

    /// `LOOP ... WHERE komp = wert`: Zeilen, die nicht passen, springen nach `latch`.
    fn loop_filter(
        &mut self,
        row: PointerValue<'ctx>,
        e: Elem,
        filter: Option<&LoopFilter>,
        latch: BasicBlock<'ctx>,
        line: usize,
    ) -> CResult<()> {
        if let Some(filter) = filter {
            let Elem::Struct(structure) = e else {
                return err(line, "LOOP WHERE requires structured table lines");
            };
            let layout = self.layouts[structure].clone();
            let Some(field_index) = layout
                .fields
                .iter()
                .position(|(name, _)| name == &filter.component)
            else {
                return err(
                    line,
                    format!("LOOP WHERE: component '{}' unknown", filter.component),
                );
            };
            let field = llvm(self.builder.build_struct_gep(
                layout.st,
                row,
                field_index as u32,
                "loop_filter_field",
            ))?;
            let actual = self.load_val(field, layout.fields[field_index].1, line)?;
            let expected = self.eval(&filter.value, line)?;
            let matches = self.compare(CmpOp::Eq, actual, expected, line)?;
            let filtered_body = self.new_block("loop_filter_body")?;
            llvm(
                self.builder
                    .build_conditional_branch(matches, filtered_body, latch),
            )?;
            self.builder.position_at_end(filtered_body);
        }
        Ok(())
    }

    pub(super) fn emit_try(
        &mut self,
        body: &[Stmt],
        catches: &[CatchClause],
        cleanup: &[Stmt],
    ) -> CResult<()> {
        let dispatch = self.new_block("exception_dispatch")?;
        let continuation = self.new_block("try_done")?;
        let outer_target = self.exception_target;
        let outer_depth = self.exception_loop_depth;
        self.exception_target = Some(dispatch);
        self.exception_loop_depth = self.loops.len();
        let try_mark = self.innermost_mark();

        for statement in body {
            self.emit_stmt(statement)?;
            self.check_pending_after_stmt()?;
        }
        // Ab hier gilt der Körper nicht mehr: CATCH und CLEANUP springen zum äußeren Ziel
        self.exception_target = outer_target;
        self.exception_loop_depth = outer_depth;
        self.br_if_open(continuation)?;
        self.builder.position_at_end(dispatch);
        // Ausnahme: Zwischenwerte der auslösenden Anweisungen im TRY-Block freigeben
        if let Some(mark) = try_mark {
            self.release_to(mark)?;
        }

        let pending_class = self.call_int(self.rt.exception_class, &[])?;
        let mut next_test = dispatch;
        for (catch_index, catch) in catches.iter().enumerate() {
            let match_block = self.new_block("catch_match")?;
            let fallback = self.new_block("catch_test_next")?;
            self.builder.position_at_end(next_test);
            let ids = self.catch_class_ids(&catch.class);
            if ids.is_empty() {
                llvm(self.builder.build_unconditional_branch(fallback))?;
            } else {
                let mut matches = self.i32t.const_zero();
                for id in ids {
                    let equal = llvm(self.builder.build_int_compare(
                        IntPredicate::EQ,
                        pending_class,
                        self.i64t.const_int(id, false),
                        "catch_class",
                    ))?;
                    let extended = llvm(self.builder.build_int_z_extend(
                        equal,
                        self.i32t,
                        "catch_bit",
                    ))?;
                    matches = llvm(self.builder.build_or(matches, extended, "catch_any"))?;
                }
                let condition = llvm(self.builder.build_int_compare(
                    IntPredicate::NE,
                    matches,
                    self.i32t.const_zero(),
                    "catch_condition",
                ))?;
                llvm(
                    self.builder
                        .build_conditional_branch(condition, match_block, fallback),
                )?;
            }

            self.builder.position_at_end(match_block);
            if let Some(target) = &catch.target {
                let (slot, ty) = self.data(target, catch.line)?;
                let Ty::Ref(_) = ty else {
                    return err(
                        catch.line,
                        format!("CATCH INTO expects object reference: '{target}'"),
                    );
                };
                let object = self.call_ptr(self.rt.exception_object, &[])?;
                llvm(self.builder.build_store(slot, object))?;
            }
            self.call_void(self.rt.exception_clear, &[])?;
            self.emit_block(&catch.body)?;
            self.br_if_open(continuation)?;
            next_test = fallback;
            if catch_index + 1 == catches.len() {
                self.builder.position_at_end(fallback);
            }
        }

        if catches.is_empty() {
            self.builder.position_at_end(dispatch);
        } else {
            self.builder.position_at_end(next_test);
        }
        self.emit_block(cleanup)?;
        // Nicht behandelt: an das äußere TRY weiterreichen, sonst an den Rumpf-Ausgang oder als Laufzeitfehler
        if self.current_open() {
            self.propagate_exception()?;
        }
        self.builder.position_at_end(continuation);
        Ok(())
    }

    fn catch_class_ids(&self, name: &str) -> Vec<u64> {
        // CX_ROOT ist die Wurzel aller Ausnahmeklassen (FR-032 Stufe 2, Teil 4); auslösbar sind nur Ausnahmen
        if name == "cx_root" {
            return (1..=self.classes.len() as u64).collect();
        }
        self.classes
            .iter()
            .enumerate()
            .filter(|(index, _)| {
                let mut current = Some(*index);
                while let Some(class_index) = current {
                    let candidate = &self.classes[class_index];
                    if candidate.name == name || candidate.external_parent.as_deref() == Some(name)
                    {
                        return true;
                    }
                    current = candidate.parent;
                }
                false
            })
            .map(|(index, _)| index as u64 + 1)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::lower::parse_source;
    use inkwell::context::Context;

    /// Übersetzt bis zur Codeerzeugung und liefert die gemeldeten Fehlertexte (leer heißt Erfolg).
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
    fn failed_call_in_if_condition_inside_case_reports_only_the_source_error() {
        // Der Typfehler im IF-Zweig eines WHEN darf nicht zusätzlich als LLVM-Fehler (ohne Terminator) erscheinen.
        let messages = codegen_messages(
            "CLASS worker DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS getp IMPORTING iv TYPE c RETURNING VALUE(rv) TYPE c LENGTH 1.\n\
                 METHODS run.\n\
             ENDCLASS.\n\
             CLASS worker IMPLEMENTATION.\n\
               METHOD getp.\n\
                 rv = iv.\n\
               ENDMETHOD.\n\
               METHOD run.\n\
                 DATA ok_code TYPE sy-ucomm.\n\
                 CASE ok_code.\n\
                   WHEN 'SAVE'.\n\
                     IF getp( ok_code ) = 'X'.\n\
                       WRITE / 'x'.\n\
                     ENDIF.\n\
                   WHEN OTHERS.\n\
                     WRITE / 'other'.\n\
                 ENDCASE.\n\
               ENDMETHOD.\n\
             ENDCLASS.\n\
             DATA o TYPE REF TO worker.\n\
             START-OF-SELECTION.\n\
               CREATE OBJECT o.\n\
               o->run( ).\n",
        );
        assert!(
            messages
                .iter()
                .any(|m| m == "Type does not match formal parameter: 'ok_code'"),
            "{messages:?}"
        );
        assert!(
            messages
                .iter()
                .all(|m| !m.contains("LLVM") && !m.contains("terminator")),
            "{messages:?}"
        );
    }

    #[test]
    fn valid_if_with_method_call_inside_case_translates() {
        let messages = codegen_messages(
            "CLASS worker DEFINITION.\n\
               PUBLIC SECTION.\n\
                 METHODS get RETURNING VALUE(rv) TYPE c LENGTH 1.\n\
                 METHODS run IMPORTING iv TYPE i.\n\
             ENDCLASS.\n\
             CLASS worker IMPLEMENTATION.\n\
               METHOD get.\n\
                 rv = 'X'.\n\
               ENDMETHOD.\n\
               METHOD run.\n\
                 CASE iv.\n\
                   WHEN 2.\n\
                     IF me->get( ) = 'X'.\n\
                       WRITE / 'yes'.\n\
                     ENDIF.\n\
                   WHEN OTHERS.\n\
                     WRITE / 'other'.\n\
                 ENDCASE.\n\
               ENDMETHOD.\n\
             ENDCLASS.\n\
             DATA o TYPE REF TO worker.\n\
             START-OF-SELECTION.\n\
               CREATE OBJECT o.\n\
               o->run( 2 ).\n",
        );
        assert!(messages.is_empty(), "{messages:?}");
    }
}
