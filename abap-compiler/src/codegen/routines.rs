//! FORM, PERFORM, Methoden und Aufrufe.

use super::layout::same_ty_ignoring_char_kind;
use super::*;

/// Name, unter dem der Zeiger des Aufrufers zu einem `VALUE`-Parameter liegt (FR-028). ABAP-Namen enthalten kein `#`,
/// der Name kann also nicht mit einer Variablen des Programms kollidieren.
fn caller_alias(name: &str) -> String {
    format!("{name}#caller")
}

impl<'ctx> Codegen<'ctx> {
    pub(super) fn has_method(&self, class_idx: usize, method: &str) -> bool {
        let mut current = Some(class_idx);
        while let Some(index) = current {
            if self.classes[index]
                .methods
                .iter()
                .any(|candidate| candidate.name == method)
            {
                return true;
            }
            current = self.classes[index].parent;
        }
        false
    }

    /// Fordert den Rumpf einer Methode an (FR-008 Stufe 2). Methoden lokaler Klassen werden ohnehin erzeugt.
    /// Eine Methode globaler Klasse wird erzeugt, sobald ein Aufruf sie erreicht, und sonst nicht. Eine Methode,
    /// die nicht übersetzt werden konnte, weist der Aufruf mit dem Grund ab (Übersetzungsfehler an der Aufrufstelle).
    pub(super) fn request_method(&mut self, owner: usize, name: &str, line: usize) -> CResult<()> {
        let class = &self.classes[owner];
        if !class.global {
            return Ok(());
        }
        if let Some(reason) = class
            .methods
            .iter()
            .find(|m| m.name == name)
            .and_then(|m| m.unsupported.clone())
        {
            return err(
                line,
                format!(
                    "Method '{name}' of global class '{}' is not supported: {reason}",
                    class.name
                ),
            );
        }
        if self.global_requested.insert((owner, name.to_string())) {
            self.global_queue.push((owner, name.to_string()));
        }
        Ok(())
    }

    /// Erzeugt den Rumpf einer FORM als LLVM-Funktion mit Zeigern als Parametern.
    pub(super) fn emit_form(&mut self, f: &Form) -> CResult<()> {
        let sig = match self.forms.get(&f.name) {
            Some(s) => s.clone(),
            None => return err(f.line, "FORM not declared"),
        };
        self.emit_routine(sig.f, &f.params, &f.body, f.line, None, None)
    }

    /// MODULE-Funktion (Spec 8.2): ohne Parameter, aufgerufen von der Laufzeit. DATA im Modul ist
    /// programmglobal und wird schon in `hoist` des Programms angelegt, daher kein lokales Hoisting hier.
    pub(super) fn emit_module(
        &mut self,
        func: FunctionValue<'ctx>,
        body_stmts: &[Stmt],
    ) -> CResult<()> {
        let entry = self.ctx.append_basic_block(func, "entry");
        let body = self.ctx.append_basic_block(func, "body");
        let exit = self.ctx.append_basic_block(func, "exit");

        self.vars.clear();
        self.loops.clear();
        self.exception_target = None;
        self.exception_loop_depth = 0;
        self.in_form = false;
        self.routine_exit = false;
        self.body = Some(body);
        self.exit_fn = Some(exit);
        self.exception_exit_fn = None;
        self.self_ctx = None;

        self.alloca.position_at_end(entry);
        self.builder.position_at_end(body);
        let routine_mark = self.call_int(self.rt.dec_mark, &[])?;
        self.emit_block(body_stmts)?;
        self.br_if_open(exit)?;

        self.builder.position_at_end(exit);
        self.release_to(routine_mark)?;
        llvm(self.builder.build_return(None))?;
        llvm(self.alloca.build_unconditional_branch(body))?;

        self.vars.clear();
        self.self_ctx = None;
        Ok(())
    }

    /// Gemeinsamer Rumpf für FORMs und Methoden. Methoden erhalten den Objektzeiger als ersten Parameter.
    pub(super) fn emit_routine(
        &mut self,
        func: FunctionValue<'ctx>,
        params: &[crate::lower::Param],
        body_stmts: &[Stmt],
        line: usize,
        self_class: Option<usize>,
        ret: Option<(&str, Ty)>,
    ) -> CResult<()> {
        let entry = self.ctx.append_basic_block(func, "entry");
        let body = self.ctx.append_basic_block(func, "body");
        let exit = self.ctx.append_basic_block(func, "exit");

        self.vars.clear();
        self.loops.clear();
        self.exception_target = None;
        self.exception_loop_depth = 0;
        self.in_form = true;
        self.routine_exit = true;
        self.body = Some(body);
        self.exit_fn = Some(exit);
        // Ausnahme, die den Rumpf verlässt: eigener Austritt ohne Rückkopie (FR-028, R1)
        let exception_exit = self.ctx.append_basic_block(func, "exit_exception");
        self.exception_exit_fn = Some(exception_exit);
        self.self_ctx = None;

        self.alloca.position_at_end(entry);
        let mut offset = 0u32;
        if let Some(ci) = self_class {
            let obj = match func.get_nth_param(0) {
                Some(a) => a.into_pointer_value(),
                None => return err(line, "Object pointer missing"),
            };
            let slot = llvm(self.alloca.build_alloca(self.ptrt, "me"))?;
            llvm(self.alloca.build_store(slot, obj))?;
            self.self_ctx = Some((slot, ci));
            offset = 1;
        }
        // VALUE-Parameter: (Name, Typ, zurückkopieren) (FR-028)
        let mut value_params: Vec<(String, Ty, bool)> = Vec::new();
        for (i, p) in params.iter().enumerate() {
            let arg = match func.get_nth_param(i as u32 + offset) {
                Some(a) => a.into_pointer_value(),
                None => return err(line, "Parameter missing"),
            };
            // Parameter ist ein Zeiger auf den Speicher des Aufrufers; wie ein Feldsymbol abgelegt
            let slot = llvm(self.alloca.build_alloca(self.ptrt, &p.name))?;
            llvm(self.alloca.build_store(slot, arg))?;
            if p.value {
                // VALUE (FR-028): der Rumpf arbeitet auf einer lokalen Kopie. Der Zeiger des Aufrufers liegt unter
                // einem Namen, den ABAP nicht kennt. Hinein- und Zurückkopieren sind Zuweisungen (Eintritt, normales Ende).
                let local = self.alloca_slot(&p.name, p.ty)?;
                self.vars.insert(
                    caller_alias(&p.name),
                    Var {
                        slot,
                        ty: p.ty,
                        fs: true,
                        tag: None,
                    },
                );
                self.vars.insert(
                    p.name.clone(),
                    Var {
                        slot: local,
                        ty: p.ty,
                        fs: false,
                        tag: None,
                    },
                );
                value_params.push((p.name.clone(), p.ty, p.changing || p.exporting));
                continue;
            }
            self.vars.insert(
                p.name.clone(),
                Var {
                    slot,
                    ty: p.ty,
                    fs: true,
                    tag: None,
                },
            );
        }
        if let Some((rname, rty)) = ret {
            let idx = params.len() as u32 + offset;
            let arg = match func.get_nth_param(idx) {
                Some(a) => a.into_pointer_value(),
                None => return err(line, "Returning parameter missing"),
            };
            let slot = llvm(self.alloca.build_alloca(self.ptrt, rname))?;
            llvm(self.alloca.build_store(slot, arg))?;
            self.vars.insert(
                rname.to_string(),
                Var {
                    slot,
                    ty: rty,
                    fs: true,
                    tag: None,
                },
            );
        }

        // Statische Attribute der Funktionsgruppe (FR-024) sind Programmvariablen. Der Rumpf greift darauf über
        // dieselbe Variable zu wie auf lokale Namen. Parameter verdecken sie, lokale Deklarationen auch.
        if let (None, Some(class)) = (self_class, self.routine_class) {
            let attributes = self.classes[class].static_fields.clone();
            for name in attributes {
                let qualified = format!("{}=>{}", self.classes[class].name, name);
                if let Some(global) = self.globals.get(&qualified).cloned() {
                    self.vars.entry(name).or_insert(global);
                }
            }
        }

        self.hoist(body_stmts)?;
        self.builder.position_at_end(body);
        // Marke des Rumpfs: RETURN springt in den Austrittsblock, dort werden alle Zwischenwerte freigegeben
        let routine_mark = self.call_int(self.rt.dec_mark, &[])?;
        // VALUE-Parameter: beim Eintritt aus dem Aktualparameter in die lokale Kopie (FR-028)
        for (name, _, _) in &value_params {
            self.emit_stmt(&Stmt::Assign {
                target: Target::Var(name.clone()),
                value: Expr::Var(caller_alias(name)),
                line,
            })?;
        }
        // Startwerte (VALUE) der lokalen Deklarationen: bei jedem Aufruf neu (FR-027)
        self.emit_pending_values()?;
        self.emit_block(body_stmts)?;
        self.br_if_open(exit)?;

        self.builder.position_at_end(exit);
        // Normales Ende (RETURN und Rumpfende): EXPORTING und CHANGING mit VALUE zurück in den Aktualparameter (R1)
        for (name, _, copy_back) in &value_params {
            if *copy_back {
                self.emit_stmt(&Stmt::Assign {
                    target: Target::Var(caller_alias(name)),
                    value: Expr::Var(name.clone()),
                    line,
                })?;
            }
        }
        self.release_to(routine_mark)?;
        llvm(self.builder.build_return(None))?;
        llvm(self.alloca.build_unconditional_branch(body))?;

        // Ausnahme verlässt den Rumpf: nur freigeben, ohne Rückkopie (FR-028, R1)
        self.builder.position_at_end(exception_exit);
        self.release_to(routine_mark)?;
        llvm(self.builder.build_return(None))?;

        self.in_form = false;
        self.vars.clear();
        self.self_ctx = None;
        Ok(())
    }

    /// Methodenrumpf einer Klasse.
    pub(super) fn emit_method(&mut self, ci: usize, m: &crate::lower::ClassMethod) -> CResult<()> {
        let func = match self.classes[ci].methods.iter().find(|x| x.name == m.name) {
            Some(mi) => mi.f,
            None => return err(m.line, "Method not declared"),
        };
        let ret = m.ret.as_ref().map(|r| (r.name.as_str(), r.ty));
        self.routine_class = Some(ci);
        let result = self.emit_routine(
            func,
            &m.params,
            &m.body,
            m.line,
            (!m.is_static).then_some(ci),
            ret,
        );
        self.routine_class = None;
        result
    }

    /// PERFORM: Aktualparameter per Referenz übergeben; Literale werden in Temporäre kopiert.
    pub(super) fn emit_perform(&mut self, name: &str, args: &[Arg], line: usize) -> CResult<()> {
        let Some(sig) = self.forms.get(name).cloned() else {
            return err(line, format!("FORM '{name}' is not defined"));
        };
        let ptrs = self.arg_ptrs(args, &sig.params, name, line)?;
        self.call_void(sig.f, &ptrs)?;
        self.check_pending_after_call()
    }

    /// Methodenaufruf als Statement: Rückgabewert (falls vorhanden) wird verworfen.
    /// Methodenaufruf als Statement. Ohne RECEIVING wird ein Rückgabewert verworfen.
    pub(super) fn emit_method_call(
        &mut self,
        recv: &str,
        method: &str,
        args: &[NamedArg],
        receiving: Option<&Target>,
        line: usize,
    ) -> CResult<()> {
        let v = self.emit_method_call_val(recv, method, args, line)?;
        match receiving {
            None => Ok(()),
            Some(t) => {
                let Some(v) = v else {
                    return err(line, format!("Method '{method}' returns no value"));
                };
                let dst = self.dest(t, line)?;
                self.store(dst, v, line)
            }
        }
    }

    /// Methodenaufruf mit Rückgabewert: Objektzeiger vorne, Rückgabe-Temporär hinten.
    pub(super) fn emit_method_call_val(
        &mut self,
        recv: &str,
        method: &str,
        args: &[NamedArg],
        line: usize,
    ) -> CResult<Option<Val<'ctx>>> {
        if recv.eq_ignore_ascii_case("super") {
            return Ok(None);
        }
        let static_call = self
            .classes
            .iter()
            .position(|class| class.name == recv)
            .and_then(|class_idx| {
                self.classes[class_idx]
                    .methods
                    .iter()
                    .find(|candidate| candidate.name == method && candidate.is_static)
                    .cloned()
                    .map(|method| (method, class_idx))
            });
        // Interface-Referenz: Aufruf über die Methodentabelle des Objekts
        if static_call.is_none() {
            if let Some((obj, i)) = self.iface_object(recv, line)? {
                return self.emit_iface_call(obj, i, method, args, line);
            }
        }
        let (object, c, inherited) = if let Some((method, class_idx)) = &static_call {
            (None, *class_idx, Some(method.clone()))
        } else {
            let (object, class_idx) = self.object(recv, line)?;
            (Some(object), class_idx, None)
        };
        self.emit_call_on(object, c, inherited, method, args, line)
    }

    /// Methodenaufruf auf einem aufgelösten Ziel: Objektzeiger (None bei statischen Aufrufen),
    /// Klassenindex des Ziels und, bei statischen Aufrufen, die gefundene Methode.
    /// Eine Methode mit `inherited` ist statisch, sonst Instanzmethode.
    pub(super) fn emit_call_on(
        &mut self,
        object: Option<PointerValue<'ctx>>,
        c: usize,
        inherited: Option<MethodInfo<'ctx>>,
        method: &str,
        args: &[NamedArg],
        line: usize,
    ) -> CResult<Option<Val<'ctx>>> {
        let is_static = inherited.is_some();
        let resolved_method = self.classes[c]
            .aliases
            .get(method)
            .cloned()
            .unwrap_or_else(|| method.to_string());
        let method = resolved_method.as_str();
        let mut class = Some(c);
        let mut mi = inherited;
        while let Some(class_idx) = class {
            if let Some(found) = self.classes[class_idx]
                .methods
                .iter()
                .find(|candidate| candidate.name == method && candidate.is_static == is_static)
            {
                mi = Some(found.clone());
                break;
            }
            class = self.classes[class_idx].parent;
        }
        let Some(mi) = mi else {
            return err(line, format!("Method '{method}' unknown"));
        };
        self.request_method(mi.owner, &mi.name, line)?;
        let mut ptrs: Vec<BasicMetadataValueEnum<'ctx>> = match object {
            Some(object) => vec![object.into()],
            None => Vec::new(),
        };
        ptrs.extend(self.bind_method_args(&mi.pnames, &mi.params, method, args, line)?);
        match mi.ret {
            None => {
                self.call_void(mi.f, &ptrs)?;
                self.check_pending_after_call()?;
                Ok(None)
            }
            Some(rty) => {
                let tmp = llvm(self.builder.build_alloca(self.llvm_ty(rty), "ret_tmp"))?;
                self.init_value(&self.builder, tmp, rty)?;
                ptrs.push(tmp.into());
                self.call_void(mi.f, &ptrs)?;
                self.check_pending_after_call()?;
                Ok(Some(self.load_val(tmp, rty, line)?))
            }
        }
    }

    /// Ordnet Aktualparameter den Formalparametern zu. Benannt (`p = a`) oder einzeln positional.
    /// Nicht belegte Parameter erhalten ihren Initialwert.
    pub(super) fn bind_method_args(
        &mut self,
        pnames: &[String],
        params: &[(Ty, bool)],
        method: &str,
        args: &[NamedArg],
        line: usize,
    ) -> CResult<Vec<BasicMetadataValueEnum<'ctx>>> {
        let n = params.len();
        let mut slots: Vec<Option<(Expr, Option<bool>)>> = vec![None; n];

        let has_named = args.iter().any(|a| a.name.is_some());
        let has_positional = args.iter().any(|a| a.name.is_none());
        if has_named && has_positional {
            return err(
                line,
                format!("'{method}': positional and named parameters must not be mixed"),
            );
        }
        if has_positional {
            if args.len() > 1 || n != 1 || params[0].1 {
                return err(
                    line,
                    format!("'{method}': parameters must be named (name = value)"),
                );
            }
            slots[0] = Some((args[0].expr.clone(), args[0].changing));
        }
        for a in args.iter().filter(|a| a.name.is_some()) {
            let pname = a.name.as_deref().unwrap_or("");
            let Some(i) = pnames.iter().position(|x| x == pname) else {
                return err(line, format!("'{method}': parameter '{pname}' unknown"));
            };
            if slots[i].is_some() {
                return err(
                    line,
                    format!("'{method}': parameter '{pname}' specified twice"),
                );
            }
            slots[i] = Some((a.expr.clone(), a.changing));
        }

        let mut ptrs = Vec::new();
        for (i, (ty, changing)) in params.iter().enumerate() {
            match slots[i].clone() {
                Some((e, kw)) => {
                    if let Some(k) = kw {
                        if k != *changing {
                            return err(
                                line,
                                format!("'{method}': EXPORTING/CHANGING does not match the declaration of '{}'", pnames[i]),
                            );
                        }
                    }
                    ptrs.push(self.arg_ptr(&e, *ty, *changing, line)?.into());
                }
                None => {
                    // Nicht angegeben: Initialwert in einem Temporär
                    let tmp = llvm(
                        self.builder
                            .build_alloca(self.temp_type(*ty), "param_default"),
                    )?;
                    self.init_value(&self.builder, tmp, *ty)?;
                    ptrs.push(tmp.into());
                }
            }
        }
        Ok(ptrs)
    }

    /// Ein Aktualparameter als Zeiger: Variablen per Referenz, Ausdrücke in ein Temporär kopiert.
    pub(super) fn arg_ptr(
        &mut self,
        expr: &Expr,
        ty: Ty,
        changing: bool,
        line: usize,
    ) -> CResult<PointerValue<'ctx>> {
        match expr {
            Expr::Var(n) => {
                if n.contains("=>") && self.data(n, line).is_err() {
                    if changing {
                        return err(line, "external static value is not a CHANGING parameter");
                    }
                    let tmp = llvm(
                        self.builder
                            .build_alloca(self.temp_type(ty), "external_const"),
                    )?;
                    let value = self.eval(expr, line)?;
                    let destination = self.dest_of(ty, tmp, line)?;
                    self.store(destination, value, line)?;
                    return Ok(tmp);
                }
                let (p, t) = self.data(n, line)?;
                // Klassenreferenz an einen Interface-Parameter (Upcast). Bei CHANGING gilt Typgleichheit.
                let upcast = !changing
                    && matches!((ty, t), (Ty::Iface(i), Ty::Ref(c)) if self.implements(c, i));
                // Zeichenfelder gleicher Länge passen unabhängig von `c`, `n` oder `t` (wie vor FR-020)
                if !same_ty_ignoring_char_kind(t, ty) && !upcast {
                    return err(line, format!("Type does not match formal parameter: '{n}'"));
                }
                Ok(p)
            }
            other => {
                if changing {
                    return err(line, "CHANGING expects a variable");
                }
                // Tabellen werden nur als Variable übergeben: nur so ist der Zeilentyp prüfbar
                if matches!(ty, Ty::Table(_)) {
                    return err(
                        line,
                        "Internal table argument must be a variable (not supported yet)",
                    );
                }
                let tmp = llvm(self.builder.build_alloca(self.temp_type(ty), "arg_tmp"))?;
                let v = self.eval(other, line)?;
                let dst = self.dest_of(ty, tmp, line)?;
                self.store(dst, v, line)?;
                Ok(tmp)
            }
        }
    }

    /// Aktualparameter als Zeiger: Variablen per Referenz, Ausdrücke in Temporäre kopiert.
    /// Aktualparameter einer FORM (positional, USING/CHANGING wie in der Deklaration).
    pub(super) fn arg_ptrs(
        &mut self,
        args: &[Arg],
        params: &[(Ty, bool)],
        name: &str,
        line: usize,
    ) -> CResult<Vec<BasicMetadataValueEnum<'ctx>>> {
        if args.len() != params.len() {
            return err(
                line,
                format!("'{name}': number of parameters does not match"),
            );
        }
        let mut ptrs: Vec<BasicMetadataValueEnum<'ctx>> = Vec::new();
        for (arg, (ty, changing)) in args.iter().zip(params.iter()) {
            if arg.changing != *changing {
                return err(
                    line,
                    format!("'{name}': USING/CHANGING does not match the declaration"),
                );
            }
            ptrs.push(self.arg_ptr(&arg.expr, *ty, *changing, line)?.into());
        }
        Ok(ptrs)
    }
}
