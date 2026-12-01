//! Funktionsbausteine (FR-021 Stufe 1): Kopf mit `IMPORTING`/`EXPORTING`/`CHANGING`/`EXCEPTIONS`,
//! `CALL FUNCTION 'name' ...` und `RAISE` im Rumpf.
//!
//! Der Name des Aufrufs wird zur Übersetzungszeit gegen die Bausteine des Programms geprüft. Die übrige
//! Schnittstellenprüfung (Namen, Richtung, Pflichtparameter, Ausnahmen) findet beim Codegen statt, wo alle
//! Kopfzeilen bekannt sind, ebenso wie die Typprüfung der Aktualparameter.

use super::*;

/// Schlüsselwörter, die einen Abschnitt eines Bausteinkopfs oder eines `CALL FUNCTION` eröffnen.
const SECTION_KEYWORDS: [&str; 11] = [
    "EXPORTING",
    "IMPORTING",
    "CHANGING",
    "TABLES",
    "EXCEPTIONS",
    "RAISING",
    "DESTINATION",
    "STARTING",
    "PERFORMING",
    "CALLING",
    "RECEIVING",
];

/// Teilt Tokens an den Abschnittsschlüsselwörtern auf der obersten Klammerebene. Ergebnis: Schlüsselwort in
/// Großbuchstaben (leer vor dem ersten Abschnitt) und die Tokens bis zum nächsten Schlüsselwort.
fn split_sections(toks: &[Token]) -> Vec<(String, &[Token])> {
    let mut out = Vec::new();
    let mut keyword = String::new();
    let mut start = 0;
    let mut depth = 0i32;
    for (i, t) in toks.iter().enumerate() {
        if t.is_punct("(") {
            depth += 1;
        } else if t.is_punct(")") {
            depth -= 1;
        } else if depth == 0 && t.kind == Kind::Word {
            let upper = t.text.to_uppercase();
            if SECTION_KEYWORDS.contains(&upper.as_str()) {
                out.push((keyword.clone(), &toks[start..i]));
                keyword = upper;
                start = i + 1;
            }
        }
    }
    out.push((keyword, &toks[start..]));
    out
}

/// Liest `name = n`-Paare einer EXCEPTIONS-Liste. Die Nummer ist Pflicht (ABAP-Standard: die Kurzform ohne
/// Rückgabewert ist veraltet). `OTHERS = n` fängt alle nicht genannten Ausnahmen (Name `others`).
fn parse_call_exceptions(body: &[Token], line: usize) -> Result<Vec<FuncException>, CompileError> {
    let mut out: Vec<FuncException> = Vec::new();
    let mut i = 0;
    while i < body.len() {
        let t = &body[i];
        if t.kind != Kind::Word {
            return err(
                line,
                format!("Unexpected token in EXCEPTIONS: '{}'", t.text),
            );
        }
        if !body.get(i + 1).is_some_and(|token| token.is_punct("=")) {
            return err(
                line,
                format!(
                    "EXCEPTIONS entry '{}' needs a return code (name = n)",
                    t.text
                ),
            );
        }
        let Some(number) = body.get(i + 2).filter(|token| {
            token.kind == Kind::Word && token.text.chars().all(|c| c.is_ascii_digit())
        }) else {
            return err(
                line,
                format!(
                    "Return code of EXCEPTIONS entry '{}' must be a number",
                    t.text
                ),
            );
        };
        let number: i32 = number
            .text
            .parse()
            .or_else(|_| err(line, "Number too large"))?;
        let name = word(t);
        if out.iter().any(|e| e.name == name) {
            return err(
                line,
                format!("Exception '{name}' is listed twice in EXCEPTIONS"),
            );
        }
        out.push(FuncException { name, number });
        i += 3;
    }
    Ok(out)
}

impl Lowerer {
    /// Formalparameter eines Abschnitts `IMPORTING`, `EXPORTING` oder `CHANGING` im Kopf (ohne Schlüsselwort).
    fn function_params(
        &mut self,
        body: &[Token],
        kw: FuncKw,
        line: usize,
    ) -> Result<Vec<FuncParam>, CompileError> {
        if body.iter().any(|t| t.is_word("DEFAULT")) {
            return err(
                line,
                "DEFAULT is not supported for function module parameters yet",
            );
        }
        let params = self.parse_params(body, line)?;
        // OPTIONAL gehört zum Parameter, dessen `name TYPE|LIKE` davor steht
        let mut optional: Vec<String> = Vec::new();
        let mut current: Option<String> = None;
        for (i, t) in body.iter().enumerate() {
            if t.kind == Kind::Word
                && body
                    .get(i + 1)
                    .is_some_and(|n| n.is_word("TYPE") || n.is_word("LIKE"))
            {
                current = Some(word(t));
            }
            if t.is_word("OPTIONAL") {
                if let Some(name) = &current {
                    optional.push(name.clone());
                }
            }
        }
        Ok(params
            .into_iter()
            .map(|p| FuncParam {
                optional: optional.contains(&p.name),
                name: p.name,
                ty: p.ty,
                kw,
            })
            .collect())
    }

    /// Kopf `FUNCTION name IMPORTING ... EXPORTING ... CHANGING ... EXCEPTIONS ...` (FR-021 Stufe 1). Der Rumpf
    /// wird hier nicht übersetzt; die Liste der Ausnahmen gilt für `RAISE` im Rumpf.
    pub(super) fn parse_function_header(
        &mut self,
        head: &Statement,
    ) -> Result<FunctionDef, CompileError> {
        let line = head.line;
        let name = match head.tokens.get(1) {
            Some(t) if t.kind == Kind::Word => word(t),
            _ => return err(line, "FUNCTION expects a name"),
        };
        let mut params: Vec<FuncParam> = Vec::new();
        let mut exceptions: Vec<String> = Vec::new();
        for (keyword, body) in split_sections(head.tokens.get(2..).unwrap_or(&[])) {
            match keyword.as_str() {
                "" => {
                    if !body.is_empty() {
                        return err(
                            line,
                            format!("Unexpected token in FUNCTION header: '{}'", body[0].text),
                        );
                    }
                }
                "IMPORTING" | "EXPORTING" | "CHANGING" => {
                    let kw = match keyword.as_str() {
                        "IMPORTING" => FuncKw::Importing,
                        "EXPORTING" => FuncKw::Exporting,
                        _ => FuncKw::Changing,
                    };
                    for p in self.function_params(body, kw, line)? {
                        if params.iter().any(|q| q.name == p.name) {
                            return err(
                                line,
                                format!(
                                    "Parameter '{}' is defined twice in function module '{name}'",
                                    p.name
                                ),
                            );
                        }
                        params.push(p);
                    }
                }
                "EXCEPTIONS" => {
                    for t in body {
                        if t.kind != Kind::Word {
                            return err(
                                line,
                                format!("Unexpected token in EXCEPTIONS: '{}'", t.text),
                            );
                        }
                        let exc = word(t);
                        if exceptions.contains(&exc) {
                            return err(
                                line,
                                format!("Exception '{exc}' is listed twice in EXCEPTIONS"),
                            );
                        }
                        exceptions.push(exc);
                    }
                }
                other => {
                    return err(
                        line,
                        format!(
                            "'{other}' is not supported in a FUNCTION header yet (FR-021 stage 1)"
                        ),
                    )
                }
            }
        }
        Ok(FunctionDef {
            name,
            params,
            exceptions,
            body: Vec::new(),
            line,
        })
    }

    /// `CALL FUNCTION 'name' ...` gegen einen bekannten Baustein. `toks` sind die Tokens nach dem Namen.
    pub(super) fn lower_call_function(
        &mut self,
        name: &str,
        toks: &[Token],
        line: usize,
    ) -> Result<Stmt, CompileError> {
        if !self.function_names.contains(name) {
            return err(
                line,
                format!("Function module '{name}' is not defined in the sources"),
            );
        }
        let mut params = Vec::new();
        let mut exceptions = Vec::new();
        for (keyword, body) in split_sections(toks) {
            let kw = match keyword.as_str() {
                "" if body.is_empty() => continue,
                "" => {
                    return err(
                        line,
                        "CALL FUNCTION: parameters need EXPORTING, IMPORTING or CHANGING",
                    )
                }
                "EXPORTING" => FuncKw::Exporting,
                "IMPORTING" => FuncKw::Importing,
                "CHANGING" => FuncKw::Changing,
                "EXCEPTIONS" => {
                    exceptions = parse_call_exceptions(body, line)?;
                    continue;
                }
                other => {
                    return err(
                        line,
                        format!("'{other}' is not supported in CALL FUNCTION yet"),
                    )
                }
            };
            let (args, _) = parse_call_args(body, line)?;
            for arg in args {
                let Some(pname) = arg.name else {
                    return err(
                        line,
                        format!(
                            "Parameters of function module '{name}' must be named (name = value)"
                        ),
                    );
                };
                params.push(FuncActual {
                    name: pname,
                    kw,
                    expr: arg.expr,
                });
            }
        }
        Ok(Stmt::CallFunction {
            name: name.to_string(),
            params,
            exceptions,
            line,
        })
    }

    /// `RAISE name` im Rumpf des Bausteins `func` (klassische Ausnahme, FR-021). Der Name muss in der
    /// EXCEPTIONS-Liste der Kopfzeile stehen.
    pub(super) fn lower_function_raise(
        &self,
        func: usize,
        toks: &[Token],
        line: usize,
    ) -> Result<Stmt, CompileError> {
        let def = &self.functions[func];
        let exc = match toks {
            [_, t] if t.kind == Kind::Word => word(t),
            _ => return err(line, "RAISE in a function module expects an exception name"),
        };
        let Some(position) = def.exceptions.iter().position(|e| *e == exc) else {
            return err(
                line,
                format!(
                    "Exception '{exc}' is not declared in the EXCEPTIONS of function module '{}'",
                    def.name
                ),
            );
        };
        Ok(Stmt::RaiseFunction {
            code: position as i32 + 1,
            line,
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::lower::{parse_source, Stmt};

    fn parse(src: &str) -> crate::lower::Ir {
        parse_source(src).unwrap_or_else(|e| panic!("{e:?}"))
    }

    #[test]
    fn call_function_is_resolved_against_the_function_definition_ignoring_case() {
        let ir = parse(
            "FUNCTION zf_add IMPORTING a TYPE i.\nENDFUNCTION.\nCALL FUNCTION 'ZF_ADD' EXPORTING a = 1.\n",
        );
        assert!(ir.functions.iter().any(|f| f.name == "zf_add"));
        assert!(matches!(
            ir.stmts.last(),
            Some(Stmt::CallFunction { name, .. }) if name == "zf_add"
        ));
    }

    #[test]
    fn call_function_without_definition_is_a_translation_error() {
        let errors = crate::lower::parse_source("CALL FUNCTION 'NOPE' EXPORTING a = 1.\n")
            .expect_err("unknown function must fail");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("Function module 'nope' is not defined")),
            "{errors:?}"
        );
    }

    #[test]
    fn exception_numbers_must_be_explicit_return_codes() {
        let errors = crate::lower::parse_source(
            "FUNCTION zf.\nENDFUNCTION.\nCALL FUNCTION 'ZF' EXCEPTIONS fehler.\n",
        )
        .expect_err("missing return code must fail");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("needs a return code")),
            "{errors:?}"
        );
    }

    #[test]
    fn raise_in_function_uses_the_position_in_the_exception_list() {
        let ir = parse("FUNCTION zf EXCEPTIONS nicht_da leer.\n  RAISE leer.\nENDFUNCTION.\n");
        let body = &ir.functions[0].body;
        assert!(
            matches!(body[0], Stmt::RaiseFunction { code: 2, .. }),
            "{body:?}"
        );
    }

    #[test]
    fn raise_of_undeclared_exception_in_function_is_a_translation_error() {
        let errors = crate::lower::parse_source(
            "FUNCTION zf EXCEPTIONS nicht_da.\n  RAISE anders.\nENDFUNCTION.\n",
        )
        .expect_err("undeclared exception must fail");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("'anders' is not declared")),
            "{errors:?}"
        );
    }

    #[test]
    fn optional_and_direction_of_function_parameters_are_kept() {
        let ir = parse(
            "FUNCTION zf IMPORTING a TYPE i OPTIONAL EXPORTING b TYPE i CHANGING c TYPE i.\nENDFUNCTION.\n",
        );
        let params = &ir.functions[0].params;
        assert_eq!(params.len(), 3);
        assert!(params[0].optional);
        assert_eq!(params[0].kw, crate::lower::FuncKw::Importing);
        assert_eq!(params[1].kw, crate::lower::FuncKw::Exporting);
        assert!(!params[1].optional);
        assert_eq!(params[2].kw, crate::lower::FuncKw::Changing);
    }

    #[test]
    fn assignment_to_importing_parameter_of_function_is_a_translation_error() {
        let errors =
            crate::lower::parse_source("FUNCTION zf IMPORTING a TYPE i.\n  a = 1.\nENDFUNCTION.\n")
                .expect_err("IMPORTING is read-only");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("Importing parameter 'a' is read-only")),
            "{errors:?}"
        );
    }

    #[test]
    fn tables_parameters_are_rejected_until_stage_two() {
        let errors = crate::lower::parse_source("FUNCTION zf TABLES t TYPE i.\nENDFUNCTION.\n")
            .expect_err("TABLES is stage 2");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("'TABLES'") || e.message.contains("TABLES")),
            "{errors:?}"
        );
    }
}
