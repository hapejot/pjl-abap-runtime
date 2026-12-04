//! Bedingungen und Ausdrücke.

use super::*;

impl<'ctx> Codegen<'ctx> {
    // --- Bedingungen und Ausdrücke -----------------------------------------

    pub(super) fn cond(&mut self, c: &Cond, line: usize) -> CResult<IntValue<'ctx>> {
        match c {
            Cond::Cmp(op, a, b) => {
                let x = self.eval(a, line)?;
                let y = self.eval(b, line)?;
                self.compare(*op, x, y, line)
            }
            Cond::Initial(value) => {
                if let Some(pointer) = self.data_ref_value(value)? {
                    return llvm(self.builder.build_is_null(pointer, "dref_initial"));
                }
                if let Some(pointer) = self.date_ref(value)? {
                    return self.is_initial_date_at(pointer);
                }
                let kind = self.operand_char_kind(value, line);
                let value = self.eval(value, line)?;
                self.is_initial(value, kind, line)
            }
            Cond::Assigned(value) => self.is_assigned(value, line),
            Cond::Bound(value) => {
                if let Some(pointer) = self.data_ref_value(value)? {
                    let is_null = llvm(self.builder.build_is_null(pointer, "dref_null"))?;
                    return llvm(self.builder.build_not(is_null, "dref_bound"));
                }
                let (Val::Ref(pointer, _) | Val::Iface(pointer, _)) = self.eval(value, line)?
                else {
                    return err(line, "IS BOUND expects an object reference");
                };
                let is_null = llvm(self.builder.build_is_null(pointer, "bound_null"))?;
                llvm(self.builder.build_not(is_null, "is_bound"))
            }
            Cond::Supplied => Ok(self.i32t.const_int(1, false)),
            Cond::In(_, _) => Ok(self.i32t.const_int(0, false)),
            Cond::Truthy(expr) => match self.eval(expr, line)? {
                Val::Int(value) => llvm(self.builder.build_int_compare(
                    IntPredicate::NE,
                    value,
                    self.i64t.const_zero(),
                    "truthy_int",
                )),
                value => {
                    let kind = self.operand_char_kind(expr, line);
                    self.is_initial(value, kind, line)
                        .and_then(|initial| llvm(self.builder.build_not(initial, "truthy_value")))
                }
            },
            Cond::BitSet(value, mask) => {
                let value = self.int_operand(value, line)?;
                let mask = self.int_operand(mask, line)?;
                let bits = llvm(self.builder.build_and(value, mask, "bit_set"))?;
                llvm(self.builder.build_int_compare(
                    IntPredicate::NE,
                    bits,
                    self.i64t.const_zero(),
                    "is_bit_set",
                ))
            }
            Cond::BitClear(value, mask) => {
                let value = self.int_operand(value, line)?;
                let mask = self.int_operand(mask, line)?;
                let bits = llvm(self.builder.build_and(value, mask, "bit_clear"))?;
                llvm(self.builder.build_int_compare(
                    IntPredicate::EQ,
                    bits,
                    self.i64t.const_zero(),
                    "is_bit_clear",
                ))
            }
            Cond::Between(value, low, high) => {
                let value = self.eval(value, line)?;
                let low = self.eval(low, line)?;
                let high = self.eval(high, line)?;
                let lower = self.compare(CmpOp::Ge, value, low, line)?;
                let upper = self.compare(CmpOp::Le, value, high, line)?;
                llvm(self.builder.build_and(lower, upper, "between"))
            }
            Cond::Pattern {
                value,
                pattern,
                negated,
            } => {
                let value = self.eval(value, line)?;
                let value = self.as_handle_trimmed(value, line)?;
                let pattern = self.eval(pattern, line)?;
                let pattern = self.as_handle_trimmed(pattern, line)?;
                let result =
                    self.call_int(self.rt.pattern_match, &[value.into(), pattern.into()])?;
                if *negated {
                    llvm(self.builder.build_int_compare(
                        IntPredicate::EQ,
                        result,
                        self.i32t.const_zero(),
                        "np",
                    ))
                } else {
                    llvm(self.builder.build_int_compare(
                        IntPredicate::NE,
                        result,
                        self.i32t.const_zero(),
                        "cp",
                    ))
                }
            }
            Cond::Contains {
                value,
                needle,
                negated,
            } => {
                let value = self.eval(value, line)?;
                let value = self.as_handle_trimmed(value, line)?;
                let needle = self.eval(needle, line)?;
                let needle = self.as_handle_trimmed(needle, line)?;
                let result = self.call_int(self.rt.str_contains, &[value.into(), needle.into()])?;
                if *negated {
                    llvm(self.builder.build_int_compare(
                        IntPredicate::EQ,
                        result,
                        self.i32t.const_zero(),
                        "ns",
                    ))
                } else {
                    llvm(self.builder.build_int_compare(
                        IntPredicate::NE,
                        result,
                        self.i32t.const_zero(),
                        "cs",
                    ))
                }
            }
            Cond::ContainsAny {
                value,
                chars,
                negated,
            } => {
                let value = self.eval(value, line)?;
                let value = self.as_handle_trimmed(value, line)?;
                let chars = self.eval(chars, line)?;
                let chars = self.as_handle_trimmed(chars, line)?;
                let result =
                    self.call_int(self.rt.str_contains_any, &[value.into(), chars.into()])?;
                llvm(self.builder.build_int_compare(
                    if *negated {
                        IntPredicate::EQ
                    } else {
                        IntPredicate::NE
                    },
                    result,
                    self.i32t.const_zero(),
                    if *negated { "na" } else { "ca" },
                ))
            }
            Cond::ContainsOnly {
                value,
                chars,
                negated,
            } => {
                let value = self.eval(value, line)?;
                let value = self.as_handle_trimmed(value, line)?;
                let chars = self.eval(chars, line)?;
                let chars = self.as_handle_trimmed(chars, line)?;
                let result =
                    self.call_int(self.rt.str_contains_only, &[value.into(), chars.into()])?;
                llvm(self.builder.build_int_compare(
                    if *negated {
                        IntPredicate::EQ
                    } else {
                        IntPredicate::NE
                    },
                    result,
                    self.i32t.const_zero(),
                    if *negated { "cn" } else { "co" },
                ))
            }
            Cond::And(a, b) => {
                let x = self.cond(a, line)?;
                let y = self.cond(b, line)?;
                llvm(self.builder.build_and(x, y, "and"))
            }
            Cond::Or(a, b) => {
                let x = self.cond(a, line)?;
                let y = self.cond(b, line)?;
                llvm(self.builder.build_or(x, y, "or"))
            }
            Cond::Not(a) => {
                let x = self.cond(a, line)?;
                llvm(self.builder.build_not(x, "not"))
            }
        }
    }

    /// Vergleich zweier Werte. Zeichen gegen Zeichen mit Leerzeichen-Auffüllung,
    /// Strings exakt (Länge und Inhalt), Zahlen nur gegen Zahlen.
    pub(super) fn compare(
        &mut self,
        op: CmpOp,
        a: Val<'ctx>,
        b: Val<'ctx>,
        line: usize,
    ) -> CResult<IntValue<'ctx>> {
        let pred = match op {
            CmpOp::Eq => IntPredicate::EQ,
            CmpOp::Ne => IntPredicate::NE,
            CmpOp::Lt => IntPredicate::SLT,
            CmpOp::Gt => IntPredicate::SGT,
            CmpOp::Le => IntPredicate::SLE,
            CmpOp::Ge => IntPredicate::SGE,
        };
        let zero = self.i32t.const_zero();
        match (a, b) {
            (Val::Int(x), Val::Int(y)) => llvm(self.builder.build_int_compare(pred, x, y, "cmp")),
            (Val::Dec(_), _) | (_, Val::Dec(_)) => self.packed_compare(pred, a, b, line),
            (Val::Chars(p1, l1), Val::Chars(p2, l2)) => {
                let r = self.call_int(
                    self.rt.chars_cmp,
                    &[
                        p1.into(),
                        self.len(l1).into(),
                        p2.into(),
                        self.len(l2).into(),
                    ],
                )?;
                llvm(self.builder.build_int_compare(pred, r, zero, "ccmp"))
            }
            // Bytes: kürzere Seite mit X'00' auffüllen (FR-014, Festlegung in doc/sprache.md, 5z-2)
            (x @ (Val::Bytes(..) | Val::XStr(_)), y @ (Val::Bytes(..) | Val::XStr(_))) => {
                let (p1, l1) = self.bytes_view(x, line)?;
                let (p2, l2) = self.bytes_view(y, line)?;
                let r = self.call_int(
                    self.rt.bytes_cmp,
                    &[p1.into(), l1.into(), p2.into(), l2.into()],
                )?;
                llvm(self.builder.build_int_compare(pred, r, zero, "bcmp"))
            }
            _ => {
                // Zeichenfeld wird für den Vergleich mit String ohne nachgestellte Leerzeichen gelesen
                let x = self.as_handle_trimmed(a, line)?;
                let y = self.as_handle_trimmed(b, line)?;
                let r = self.call_int(self.rt.str_cmp, &[x.into(), y.into()])?;
                llvm(self.builder.build_int_compare(pred, r, zero, "scmp"))
            }
        }
    }

    /// Text als String-Handle; Zahlen werden abgelehnt.
    pub(super) fn as_handle(
        &mut self,
        v: Val<'ctx>,
        line: usize,
        what: &str,
    ) -> CResult<PointerValue<'ctx>> {
        match v {
            Val::Str(h) => Ok(h),
            Val::Chars(p, n) => self.call_ptr(self.rt.str_new, &[p.into(), self.len(n).into()]),
            Val::Int(_) | Val::Dec(_) => err(line, format!("Number cannot be {what} (text only)")),
            Val::Bytes(..) | Val::XStr(_) => {
                err(line, format!("Byte field cannot be {what} (text only)"))
            }
            Val::Mem(..) => err(line, format!("Structure cannot be {what} (text only)")),
            Val::Ref(..) | Val::Iface(..) => err(
                line,
                format!("Object reference cannot be {what} (text only)"),
            ),
            Val::Table(_) => err(line, format!("Table cannot be {what} (text only)")),
        }
    }

    /// Zeiger und Länge in Bytes eines Bytefelds oder `xstring` (FR-014). Der Zeiger eines leeren `xstring` ist null.
    pub(super) fn bytes_view(
        &mut self,
        v: Val<'ctx>,
        line: usize,
    ) -> CResult<(PointerValue<'ctx>, IntValue<'ctx>)> {
        match v {
            Val::Bytes(p, n) => Ok((p, self.len(n))),
            Val::XStr(h) => {
                let p = self.call_ptr(self.rt.xstr_data, &[h.into()])?;
                let n = self.call_int(self.rt.xstr_len, &[h.into()])?;
                Ok((p, n))
            }
            _ => err(line, "Byte value expected"),
        }
    }

    /// Wie `as_handle`, aber Zeichenfelder verlieren nachgestellte Leerzeichen.
    pub(super) fn as_handle_trimmed(
        &mut self,
        v: Val<'ctx>,
        line: usize,
    ) -> CResult<PointerValue<'ctx>> {
        match v {
            Val::Chars(p, n) => {
                self.call_ptr(self.rt.str_from_chars, &[p.into(), self.len(n).into()])
            }
            other => self.as_handle(other, line, "compared"),
        }
    }

    pub(super) fn eval(&mut self, e: &Expr, line: usize) -> CResult<Val<'ctx>> {
        match e {
            // Byteliteral: unveränderliche Konstante im Modul (FR-014)
            Expr::Bytes(bytes) => {
                let i8t = self.ctx.i8_type();
                let values: Vec<_> = bytes
                    .iter()
                    .map(|b| i8t.const_int(*b as u64, false))
                    .collect();
                let global = self.module.add_global(
                    i8t.array_type(bytes.len() as u32),
                    None,
                    "abap_bytes_lit",
                );
                global.set_constant(true);
                global.set_initializer(&i8t.const_array(&values));
                Ok(Val::Bytes(global.as_pointer_value(), bytes.len()))
            }
            // Literale rechnen in i64; die Bereichsprüfung des Ziels folgt beim Speichern
            Expr::Int(v) => Ok(Val::Int(self.i64t.const_int(*v as u64, true))),
            Expr::Lit(s) => Ok(Val::Chars(self.lit(s), s.encode_utf16().count())),
            Expr::Attr { obj, attr } => {
                let (p, c) = self.object(obj, line)?;
                let (fp, fty) = self.field_of(p, c, attr, line)?;
                self.load_val(fp, fty, line)
            }
            Expr::Call { recv, method, args } => {
                match self.emit_method_call_val(recv, method, args, line)? {
                    Some(v) => Ok(v),
                    None => err(
                        line,
                        format!("Method '{method}' returns no value (RETURNING missing)"),
                    ),
                }
            }
            Expr::StaticCall {
                class,
                method,
                args,
            } => match self.emit_method_call_val(class, method, args, line)? {
                Some(v) => Ok(v),
                None => err(
                    line,
                    format!("Method '{method}' returns no value (RETURNING missing)"),
                ),
            },
            Expr::Lines(table) => {
                let Expr::Var(name) = table.as_ref() else {
                    return err(line, "lines() expects an internal table");
                };
                let handle = match self.fs_tables.get(name) {
                    Some(handle) => *handle,
                    None => self.table(name, line)?.0,
                };
                let count = self.call_int(self.rt.table_count, &[handle.into()])?;
                Ok(Val::Int(self.int64(count)?))
            }
            // Jeder Schritt arbeitet auf dem Ergebnis des vorigen: Zwischenwerte müssen Objektreferenzen sein
            Expr::Chain { base, steps } => {
                let mut current = self.eval(base, line)?;
                for step in steps {
                    // Interface-Referenz: nur Methodenaufrufe, über die Methodentabelle
                    if let Val::Iface(obj, i) = current {
                        let Some(args) = &step.args else {
                            return err(
                                line,
                                "Interface attributes through a reference are not supported yet",
                            );
                        };
                        self.check_bound_object(obj)?;
                        current = match self.emit_iface_call(obj, i, &step.method, args, line)? {
                            Some(v) => v,
                            None => {
                                return err(
                                    line,
                                    format!(
                                        "Method '{}' returns no value (RETURNING missing)",
                                        step.method
                                    ),
                                )
                            }
                        };
                        continue;
                    }
                    let Val::Ref(obj, c) = current else {
                        return err(
                            line,
                            format!(
                                "'{}' is applied to a value that is not an object reference",
                                step.method
                            ),
                        );
                    };
                    self.check_bound_object(obj)?;
                    current = match &step.args {
                        Some(args) => {
                            match self.emit_call_on(Some(obj), c, None, &step.method, args, line)? {
                                Some(v) => v,
                                None => {
                                    return err(
                                        line,
                                        format!(
                                            "Method '{}' returns no value (RETURNING missing)",
                                            step.method
                                        ),
                                    )
                                }
                            }
                        }
                        None => {
                            let (fp, fty) = self.field_of(obj, c, &step.method, line)?;
                            self.load_val(fp, fty, line)?
                        }
                    };
                }
                Ok(current)
            }
            Expr::Bool(condition) => {
                let value = self.cond(condition, line)?;
                let true_value =
                    self.call_ptr(self.rt.str_new, &[self.lit("X").into(), self.len(1).into()])?;
                let false_value = self.empty_on(&self.builder)?;
                let selected =
                    llvm(
                        self.builder
                            .build_select(value, true_value, false_value, "boolc"),
                    )?
                    .into_pointer_value();
                Ok(Val::Str(selected))
            }
            Expr::StrLen(value) => {
                let handle = self.eval(value, line)?;
                let handle = self.as_handle_trimmed(handle, line)?;
                let length = self.call_int(self.rt.str_length, &[handle.into()])?;
                Ok(Val::Int(self.int64(length)?))
            }
            Expr::XStrLen(value) => {
                let v = self.eval(value, line)?;
                let (_, length) = match v {
                    Val::Bytes(..) | Val::XStr(_) => self.bytes_view(v, line)?,
                    _ => return err(line, "xstrlen expects a byte field or xstring"),
                };
                Ok(Val::Int(length))
            }
            Expr::DynamicSlice { name, off, len } => {
                let value = self.data(name, line)?;
                let handle = self.load_val(value.0, value.1, line)?;
                let handle = self.as_handle_trimmed(handle, line)?;
                let offset = self.int_operand(off, line)?;
                let length = self.int_operand(len, line)?;
                // Die Laufzeit nimmt Offset und Länge als i32 entgegen; größere Werte brechen ab
                let offset = self.checked_i32(offset)?;
                let length = self.checked_i32(length)?;
                let sliced = self.call_ptr(
                    self.rt.str_slice,
                    &[handle.into(), offset.into(), length.into()],
                )?;
                Ok(Val::Str(sliced))
            }
            Expr::Var(name) => {
                // Feldsymbol mit Laufzeit-Tag ohne gleichen Typ: Wert über die Laufzeit gelesen (FR-032, Stufe 2)
                if let Some(value) = self.fs_values.get(name) {
                    return Ok(*value);
                }
                // sy-ucomm, sy-dynnr, sy-subrc und sy-dbcnt sind Globals; die übrigen SY-Felder haben feste Werte
                if let Some(component) = name
                    .strip_prefix("sy-")
                    .filter(|_| !self.globals.contains_key(name))
                {
                    if matches!(component, "index" | "tabix" | "fdpos" | "dynnr") {
                        return Ok(Val::Int(self.i64t.const_zero()));
                    }
                    return Ok(Val::Chars(self.lit(""), 0));
                }
                let qualified = self
                    .self_ctx
                    .map(|(_, class)| format!("{}=>{}", self.classes[class].name, name));
                // Konstanten der Funktionsgruppe (FR-024) gehen vor den Programmkonstanten
                let group_key = self
                    .routine_class
                    .map(|class| format!("{}=>{}", self.classes[class].name, name.to_lowercase()));
                if let Some(constant) = group_key
                    .as_ref()
                    .and_then(|key| self.constants.get(key))
                    .or_else(|| self.constants.get(&name.to_lowercase()))
                    .or_else(|| qualified.as_ref().and_then(|key| self.constants.get(key)))
                    .cloned()
                {
                    return self.eval(&constant, line);
                }
                if qualified.as_ref().is_some_and(|prefix| {
                    self.constants
                        .keys()
                        .any(|key| key.starts_with(&format!("{prefix}-")))
                }) {
                    return Ok(Val::Str(self.empty_on(&self.builder)?));
                }
                match self.data(name, line) {
                    Ok((p, ty)) => self.load_val(p, ty, line),
                    Err(_) if name.contains("=>") => Ok(Val::Str(self.empty_on(&self.builder)?)),
                    Err(error) => Err(error),
                }
            }
            Expr::Slice { name, off, len } => {
                let (p, ty) = self.data(name, line)?;
                let n = match ty {
                    Ty::Char(n, _) => n,
                    Ty::Date => DATE_LEN,
                    _ => {
                        return err(
                            line,
                            format!("Substring only possible for character fields: '{name}'"),
                        )
                    }
                };
                if *off > n || *len > n - *off {
                    return err(
                        line,
                        format!("Substring {name}+{off}({len}) is outside the field"),
                    );
                }
                Ok(Val::Chars(self.slice_ptr(p, *off)?, *len))
            }
            Expr::Compressed(parts) => {
                // Zeichenfelder ohne nachgestellte Leerzeichen, dann verketten
                let mut acc: Option<PointerValue<'ctx>> = None;
                for p in parts {
                    let v = self.eval(p, line)?;
                    let h = match v {
                        Val::Int(_) => {
                            return err(line, "Number cannot be concatenated (text only)")
                        }
                        other => self.as_handle_trimmed(other, line)?,
                    };
                    acc = Some(match acc {
                        None => h,
                        Some(prev) => {
                            self.call_ptr(self.rt.str_concat, &[prev.into(), h.into()])?
                        }
                    });
                }
                match acc {
                    Some(h) => Ok(Val::Str(h)),
                    None => err(line, "empty concatenation"),
                }
            }
            Expr::Template(parts) => {
                let mut values = Vec::new();
                for part in parts {
                    let handle = match self.eval(part, line)? {
                        Val::Int(number) => self.call_ptr(self.rt.int_to_str, &[number.into()])?,
                        other if matches!(part, Expr::Lit(_)) => {
                            self.as_handle(other, line, "used in template")?
                        }
                        other => self.as_handle_trimmed(other, line)?,
                    };
                    values.push(handle);
                }
                let first = values.first().copied().ok_or_else(|| CompileError {
                    line,
                    message: "String template is empty".into(),
                })?;
                let mut result = first;
                for next in values.into_iter().skip(1) {
                    result = self.call_ptr(self.rt.str_concat, &[result.into(), next.into()])?;
                }
                Ok(Val::Str(result))
            }
            Expr::Concat(parts) => {
                let mut acc: Option<PointerValue<'ctx>> = None;
                for p in parts {
                    let v = self.eval(p, line)?;
                    let h = match v {
                        Val::Int(_) => {
                            return err(line, "Number cannot be concatenated (text only)")
                        }
                        other => self.as_handle(other, line, "concatenated")?,
                    };
                    acc = Some(match acc {
                        None => h,
                        Some(prev) => {
                            self.call_ptr(self.rt.str_concat, &[prev.into(), h.into()])?
                        }
                    });
                }
                match acc {
                    Some(h) => Ok(Val::Str(h)),
                    None => err(line, "empty concatenation"),
                }
            }
            Expr::Neg(inner) => match self.eval(inner, line)? {
                Val::Int(v) => Ok(Val::Int(self.checked_neg(v)?)),
                v @ Val::Dec(_) => self.packed_neg(v, line),
                _ => err(line, "Arithmetic only with integer fields or DEC"),
            },
            Expr::Bin(op, a, b) => {
                let va = self.eval(a, line)?;
                let vb = self.eval(b, line)?;
                if matches!(va, Val::Dec(_)) || matches!(vb, Val::Dec(_)) {
                    return self.packed_arith(*op, va, vb, line);
                }
                let (Val::Int(x), Val::Int(y)) = (va, vb) else {
                    return err(line, "Arithmetic only with integer fields or DEC");
                };
                Ok(Val::Int(self.checked_int(*op, x, y)?))
            }
        }
    }

    pub(super) fn int_operand(&mut self, e: &Expr, line: usize) -> CResult<IntValue<'ctx>> {
        match self.eval(e, line)? {
            Val::Int(i) => Ok(i),
            _ => err(line, "Arithmetic only with integer fields"),
        }
    }

    /// Zeiger auf den Speicher, wenn der Ausdruck ein Datum `d` (Variable, Attribut oder Teilfeld-freie
    /// Referenz) bezeichnet. `None` für alle anderen Ausdrücke (FR-011).
    pub(super) fn date_ref(&self, e: &Expr) -> CResult<Option<PointerValue<'ctx>>> {
        match e {
            Expr::Var(name) => match self.data(name, 0) {
                Ok((p, Ty::Date)) => Ok(Some(p)),
                _ => Ok(None),
            },
            Expr::Attr { obj, attr } => {
                let Ok((p, c)) = self.object(obj, 0) else {
                    return Ok(None);
                };
                match self.field_of(p, c, attr, 0) {
                    Ok((fp, Ty::Date)) => Ok(Some(fp)),
                    _ => Ok(None),
                }
            }
            _ => Ok(None),
        }
    }

    /// `IS INITIAL` für ein Datum im Speicher: wahr bei `00000000` (FR-011).
    pub(super) fn is_initial_date_at(
        &mut self,
        pointer: PointerValue<'ctx>,
    ) -> CResult<IntValue<'ctx>> {
        let result = self.call_int(
            self.rt.is_initial_date,
            &[pointer.into(), self.len(DATE_LEN).into()],
        )?;
        llvm(self.builder.build_int_compare(
            IntPredicate::NE,
            result,
            self.i32t.const_zero(),
            "is_initial_date",
        ))
    }

    /// Zeichenart des Operanden von `IS INITIAL` (FR-020). Feld und Attribut tragen ihre Art. Ein Teilfeld
    /// ist nach der Keyword-Doku `c` bei `c` und sonst `n` (auch bei `d` und `t`). Andere Ausdrücke zählen als `c`.
    /// Fehler des Ausdrucks meldet `eval` anschließend selbst, daher hier kein Fehlerpfad.
    fn operand_char_kind(&self, value: &Expr, line: usize) -> CharKind {
        let kind = match value {
            Expr::Var(name) => self
                .data(name, line)
                .ok()
                .map(|(_, ty)| Self::char_kind_of_ty(ty)),
            Expr::Slice { name, .. } => self
                .data(name, line)
                .ok()
                .map(|(_, ty)| Self::slice_char_kind(ty)),
            Expr::Attr { obj, attr } => self
                .object(obj, line)
                .ok()
                .and_then(|(p, c)| self.field_of(p, c, attr, line).ok())
                .map(|(_, ty)| Self::char_kind_of_ty(ty)),
            _ => None,
        };
        kind.unwrap_or(CharKind::C)
    }

    /// Zeichenart eines Teilfelds `name+off(len)` (FR-020): `c` bleibt `c`, `n`, `d` und `t` ergeben `n`.
    pub(super) fn slice_char_kind(ty: Ty) -> CharKind {
        match Self::char_kind_of_ty(ty) {
            CharKind::C => CharKind::C,
            CharKind::N | CharKind::T => CharKind::N,
        }
    }

    /// `IS INITIAL` für einen Wert der Zeichenart `kind` (FR-020): `c` vergleicht mit Leerzeichen, `n` und `t`
    /// mit Nullen über die ganze Länge.
    fn is_initial(
        &mut self,
        value: Val<'ctx>,
        kind: CharKind,
        line: usize,
    ) -> CResult<IntValue<'ctx>> {
        match value {
            Val::Int(value) => llvm(self.builder.build_int_compare(
                IntPredicate::EQ,
                value,
                self.i64t.const_zero(),
                "is_initial_int",
            )),
            // Bytefeld: initial, wenn alle Bytes Null sind. Bytestring: initial, wenn er leer ist (FR-014)
            Val::Bytes(p, n) => {
                let zero_bytes = llvm(self.builder.build_int_compare(
                    IntPredicate::NE,
                    self.call_int(self.rt.bytes_is_zero, &[p.into(), self.len(n).into()])?,
                    self.i32t.const_zero(),
                    "is_initial_bytes",
                ))?;
                Ok(zero_bytes)
            }
            Val::XStr(h) => {
                let n = self.call_int(self.rt.xstr_len, &[h.into()])?;
                llvm(self.builder.build_int_compare(
                    IntPredicate::EQ,
                    n,
                    self.i64t.const_zero(),
                    "is_initial_xstr",
                ))
            }
            v @ Val::Dec(_) => self.packed_is_zero(v, line),
            Val::Chars(pointer, length) => {
                let initial = kind.initial_text(length);
                let text = self.lit(&initial);
                let compared = self.call_int(
                    self.rt.chars_cmp,
                    &[
                        pointer.into(),
                        self.len(length).into(),
                        text.into(),
                        self.len(initial.encode_utf16().count()).into(),
                    ],
                )?;
                llvm(self.builder.build_int_compare(
                    IntPredicate::EQ,
                    compared,
                    self.i32t.const_zero(),
                    "is_initial_chars",
                ))
            }
            Val::Str(handle) => {
                let empty = self.empty_on(&self.builder)?;
                self.compare(CmpOp::Eq, Val::Str(handle), Val::Str(empty), line)
            }
            Val::Table(handle) => {
                let count = self.call_int(self.rt.table_count, &[handle.into()])?;
                llvm(self.builder.build_int_compare(
                    IntPredicate::EQ,
                    count,
                    self.i64t.const_zero(),
                    "is_initial_table",
                ))
            }
            Val::Ref(pointer, _) | Val::Iface(pointer, _) => {
                llvm(self.builder.build_is_null(pointer, "is_initial_ref"))
            }
            Val::Mem(pointer, structure) => {
                let layout = self.layouts[structure].clone();
                let mut result = self.i32t.const_int(1, false);
                for (index, (_, ty)) in layout.fields.iter().enumerate() {
                    let field = llvm(self.builder.build_struct_gep(
                        layout.st,
                        pointer,
                        index as u32,
                        "initial_field",
                    ))?;
                    let initial = if matches!(ty, Ty::Date) {
                        self.is_initial_date_at(field)?
                    } else {
                        let value = self.load_val(field, *ty, line)?;
                        self.is_initial(value, Self::char_kind_of_ty(*ty), line)?
                    };
                    result = llvm(self.builder.build_and(result, initial, "initial_and"))?;
                }
                Ok(result)
            }
        }
    }

    fn is_assigned(&mut self, value: &Expr, line: usize) -> CResult<IntValue<'ctx>> {
        let Expr::Var(name) = value else {
            return err(line, "IS ASSIGNED expects a field symbol");
        };
        let variable = self.var(name, line)?;
        if !variable.fs {
            return err(line, format!("'{name}' is not a field symbol"));
        }
        let pointer = llvm(
            self.builder
                .build_load(self.ptrt, variable.slot, "assigned_pointer"),
        )?
        .into_pointer_value();
        let is_null = llvm(self.builder.build_is_null(pointer, "assigned_null"))?;
        llvm(self.builder.build_not(is_null, "is_assigned"))
    }
}
