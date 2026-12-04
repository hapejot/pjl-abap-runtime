//! Ganzzahl-Arithmetik. Alle Rechnungen laufen in `i64`, auch Zwischenergebnisse über den Bereich von `TYPE i`
//! hinaus (Projektfestlegung, siehe `doc/sprache.md`, Abschnitt Ganzzahlen). Überlauf der 64-Bit-Rechnung und
//! Division durch 0 brechen das Programm mit einer Laufzeitmeldung ab. Die Bereichsprüfung des Ziels findet beim
//! Speichern statt: `TYPE i` (4 Bytes), INT1, INT2 und INT8 (`int_range_check`).

use super::*;
use inkwell::intrinsics::Intrinsic;

/// Fehlerarten, die `abap_rt_arith_error` entgegennimmt.
pub(super) const ERR_OVERFLOW: u64 = 0;
pub(super) const ERR_DIV_ZERO: u64 = 1;

impl<'ctx> Codegen<'ctx> {
    /// Bricht bei `cond` mit dem Fehler `kind` ab, sonst geht es im Folgeblock weiter.
    pub(super) fn trap_if(&mut self, cond: IntValue<'ctx>, kind: u64) -> CResult<()> {
        // Die Blöcke gehören zu der Funktion, in der der Builder gerade steht. Der Wrapper des dynamischen Aufrufs
        // baut eine eigene Funktion, ohne `body` umzusetzen.
        let Some(f) = self.builder.get_insert_block().and_then(|b| b.get_parent()) else {
            return err(0, "no function context for arithmetic check");
        };
        let trap = self.ctx.append_basic_block(f, "arith_trap");
        let cont = self.ctx.append_basic_block(f, "arith_ok");
        llvm(self.builder.build_conditional_branch(cond, trap, cont))?;
        self.builder.position_at_end(trap);
        let code = self.i32t.const_int(kind, false);
        self.call_void(self.rt.arith_error, &[code.into()])?;
        llvm(self.builder.build_unreachable())?;
        self.builder.position_at_end(cont);
        Ok(())
    }

    /// Ganzzahlwert auf i64 erweitern (Vorzeichen bleibt erhalten). Werte, die schon i64 sind, bleiben unverändert.
    pub(super) fn int64(&self, v: IntValue<'ctx>) -> CResult<IntValue<'ctx>> {
        if v.get_type().get_bit_width() == 64 {
            return Ok(v);
        }
        llvm(self.builder.build_int_s_extend(v, self.i64t, "x64"))
    }

    /// Bricht ab, wenn der i64-Wert `v` außerhalb von `[lo, hi]` liegt (`ERR_OVERFLOW`).
    pub(super) fn int_range_check(&mut self, v: IntValue<'ctx>, lo: i64, hi: i64) -> CResult<()> {
        let below = llvm(self.builder.build_int_compare(
            IntPredicate::SLT,
            v,
            self.i64t.const_int(lo as u64, true),
            "below",
        ))?;
        let above = llvm(self.builder.build_int_compare(
            IntPredicate::SGT,
            v,
            self.i64t.const_int(hi as u64, true),
            "above",
        ))?;
        let outside = llvm(self.builder.build_or(below, above, "outside"))?;
        self.trap_if(outside, ERR_OVERFLOW)
    }

    /// Schreibt einen i64-Wert in ein INT1-, INT2- oder INT8-Feld: Bereich des Formats prüfen, dann in dessen
    /// Speicherbreite schreiben. INT8 hat die volle i64-Spanne und braucht keine Prüfung.
    pub(super) fn store_int_n(
        &mut self,
        p: PointerValue<'ctx>,
        w: IntWidth,
        v: IntValue<'ctx>,
    ) -> CResult<()> {
        let v64 = self.int64(v)?;
        let stored = if w == IntWidth::I8 {
            v64
        } else {
            let (lo, hi) = w.range();
            self.int_range_check(v64, lo, hi)?;
            llvm(
                self.builder
                    .build_int_truncate(v64, self.int_storage(w), "narrow"),
            )?
        };
        llvm(self.builder.build_store(p, stored))?;
        Ok(())
    }

    /// Ergebnis einer 64-Bit-Rechnung für `TYPE i` (4 Bytes): Bereichsprüfung, dann abschneiden auf i32.
    pub(super) fn checked_i32(&mut self, v: IntValue<'ctx>) -> CResult<IntValue<'ctx>> {
        let v64 = self.int64(v)?;
        self.int_range_check(v64, i32::MIN as i64, i32::MAX as i64)?;
        llvm(self.builder.build_int_truncate(v64, self.i32t, "r32"))
    }

    /// Ganzzahlige Operation in i64 mit Überlauf- und Divisionsprüfung. Die Operanden dürfen i32 oder i64 sein,
    /// das Ergebnis ist immer i64.
    pub(super) fn checked_int(
        &mut self,
        op: BinOp,
        x: IntValue<'ctx>,
        y: IntValue<'ctx>,
    ) -> CResult<IntValue<'ctx>> {
        if op == BinOp::BitAnd {
            let (x, y) = (self.int64(x)?, self.int64(y)?);
            return llvm(self.builder.build_and(x, y, "bit_and"));
        }
        let x64 = self.int64(x)?;
        let y64 = self.int64(y)?;
        if matches!(op, BinOp::Div | BinOp::IntDiv | BinOp::Mod) {
            let is_zero = llvm(self.builder.build_int_compare(
                IntPredicate::EQ,
                y64,
                self.i64t.const_zero(),
                "divzero",
            ))?;
            self.trap_if(is_zero, ERR_DIV_ZERO)?;
        }
        match op {
            BinOp::Add => self.overflow_op("llvm.sadd.with.overflow", x64, y64),
            BinOp::Sub => self.overflow_op("llvm.ssub.with.overflow", x64, y64),
            BinOp::Mul => self.overflow_op("llvm.smul.with.overflow", x64, y64),
            // Projektfestlegung: kaufmännische Rundung (Hälfte von Null weg), siehe doc/sprache.md
            BinOp::Div => self.div_round_half_away(x64, y64),
            // ABAP DIV: ganzzahliger Quotient, Nachkommastellen werden abgeschnitten (zur Null hin)
            BinOp::IntDiv => {
                self.trap_min_div_minus_one(x64, y64)?;
                llvm(self.builder.build_int_signed_div(x64, y64, "int_div"))
            }
            // Rest: Division durch -1 ergibt immer 0. Mit dem Divisor 1 statt -1 bleibt das ohne Überlauf.
            BinOp::Mod => {
                let minus_one = self.i64t.const_all_ones();
                let is_minus_one =
                    llvm(
                        self.builder
                            .build_int_compare(IntPredicate::EQ, y64, minus_one, "m1"),
                    )?;
                let safe_y = llvm(self.builder.build_select(
                    is_minus_one,
                    self.i64t.const_int(1, false),
                    y64,
                    "safe_y",
                ))?
                .into_int_value();
                llvm(self.builder.build_int_signed_rem(x64, safe_y, "mod"))
            }
            BinOp::BitAnd => unreachable!("BitAnd is handled above"),
        }
    }

    /// Rechnet mit einer LLVM-Intrinsic, die Ergebnis und Überlaufbit liefert (`llvm.sadd.with.overflow` u. a.).
    /// Bei Überlauf bricht das Programm ab.
    fn overflow_op(
        &mut self,
        name: &str,
        x: IntValue<'ctx>,
        y: IntValue<'ctx>,
    ) -> CResult<IntValue<'ctx>> {
        let Some(intrinsic) = Intrinsic::find(name) else {
            return err(0, format!("LLVM intrinsic {name} not found"));
        };
        let Some(decl) = intrinsic.get_declaration(&self.module, &[self.i64t.into()]) else {
            return err(0, format!("LLVM intrinsic {name} has no i64 form"));
        };
        let call = llvm(
            self.builder
                .build_call(decl, &[x.into(), y.into()], "with_overflow"),
        )?;
        let pair = match call.try_as_basic_value().basic() {
            Some(v) => v.into_struct_value(),
            None => return err(0, format!("{name} returned no value")),
        };
        let value = llvm(self.builder.build_extract_value(pair, 0, "value"))?.into_int_value();
        let overflow =
            llvm(self.builder.build_extract_value(pair, 1, "overflow"))?.into_int_value();
        self.trap_if(overflow, ERR_OVERFLOW)?;
        Ok(value)
    }

    /// `MIN / -1` passt nicht in i64 und bricht ab (Überlauf). Die Division selbst wäre undefiniert.
    fn trap_min_div_minus_one(&mut self, x: IntValue<'ctx>, y: IntValue<'ctx>) -> CResult<()> {
        let x_min = llvm(self.builder.build_int_compare(
            IntPredicate::EQ,
            x,
            self.i64t.const_int(i64::MIN as u64, true),
            "x_min",
        ))?;
        let y_m1 = llvm(self.builder.build_int_compare(
            IntPredicate::EQ,
            y,
            self.i64t.const_all_ones(),
            "y_m1",
        ))?;
        let both = llvm(self.builder.build_and(x_min, y_m1, "min_div"))?;
        self.trap_if(both, ERR_OVERFLOW)
    }

    /// Ganzzahlige Division mit kaufmännischer Rundung (Hälfte von Null weg). Ausgangspunkt ist die abgeschnittene
    /// Division `q = x / y` mit Rest `r`. Aufgerundet wird um eins in Richtung des Vorzeichens von `x / y`, wenn
    /// `2 |r| >= |y|` gilt. Die Prüfung nutzt `|r| >= |y| - |r|` statt `2 |r|`, damit sie nicht überläuft. Die
    /// Beträge werden vorzeichenlos gerechnet, so dass auch `|MIN|` ohne Überlauf gilt. `y = 0` wird vom Aufrufer
    /// vorher abgefangen.
    fn div_round_half_away(
        &mut self,
        x: IntValue<'ctx>,
        y: IntValue<'ctx>,
    ) -> CResult<IntValue<'ctx>> {
        self.trap_min_div_minus_one(x, y)?;
        let zero = self.i64t.const_zero();
        let q = llvm(self.builder.build_int_signed_div(x, y, "q"))?;
        let r = llvm(self.builder.build_int_signed_rem(x, y, "r"))?;
        let r_neg = llvm(
            self.builder
                .build_int_compare(IntPredicate::SLT, r, zero, "r_neg"),
        )?;
        let y_neg = llvm(
            self.builder
                .build_int_compare(IntPredicate::SLT, y, zero, "y_neg"),
        )?;
        let x_neg = llvm(
            self.builder
                .build_int_compare(IntPredicate::SLT, x, zero, "x_neg"),
        )?;
        // Beträge als vorzeichenlose Werte: `0 - v` bleibt auch für MIN korrekt
        let r_abs_neg = llvm(self.builder.build_int_neg(r, "r_abs_neg"))?;
        let y_abs_neg = llvm(self.builder.build_int_neg(y, "y_abs_neg"))?;
        let ar = llvm(self.builder.build_select(r_neg, r_abs_neg, r, "ar"))?.into_int_value();
        let ay = llvm(self.builder.build_select(y_neg, y_abs_neg, y, "ay"))?.into_int_value();
        let rest = llvm(self.builder.build_int_sub(ay, ar, "rest"))?;
        let half_or_more =
            llvm(
                self.builder
                    .build_int_compare(IntPredicate::UGE, ar, rest, "half_or_more"),
            )?;
        // Richtung: Das Ergebnis ist negativ, wenn genau einer der Operanden negativ ist
        let flip = llvm(self.builder.build_xor(x_neg, y_neg, "flip"))?;
        let one = self.i64t.const_int(1, false);
        let neg_one = self.i64t.const_all_ones();
        let step = llvm(self.builder.build_select(flip, neg_one, one, "step"))?.into_int_value();
        let rounded = llvm(self.builder.build_int_add(q, step, "rounded"))?;
        Ok(llvm(
            self.builder
                .build_select(half_or_more, rounded, q, "round_div"),
        )?
        .into_int_value())
    }

    /// Negation mit Überlaufprüfung (`-(-2^63)` passt nicht in i64).
    pub(super) fn checked_neg(&mut self, x: IntValue<'ctx>) -> CResult<IntValue<'ctx>> {
        self.checked_int(BinOp::Sub, self.i64t.const_zero(), x)
    }
}
