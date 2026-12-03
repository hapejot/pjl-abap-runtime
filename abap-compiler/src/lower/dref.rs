//! Datenreferenzen (FR-032 Stufe 2, Teil 4): `dref->*` und `dref->komp` in Anweisungen, `<fs>-komp` an Feldsymbolen
//! ohne festen Typ, `GET REFERENCE OF` und `REF #( )`.
//!
//! Ein Zugriff wird vor der Anweisung in ein verborgenes Feldsymbol ohne festen Typ aufgelöst (`<%dN>`): erst
//! `ASSIGN dref->*`, dann je Komponente `ASSIGN COMPONENT`. Die Anweisung selbst sieht nur noch das Feldsymbol; den
//! Typ legt der Dispatcher des Codegens fest wie bei jedem Feldsymbol ohne festen Typ. Scheitert ein Schritt, folgt ein
//! Laufzeitfehler (`Stmt::Guarded`).

use super::*;

/// Anweisungen, deren Tokens nicht umgeschrieben werden: Deklarationen und Anweisungen mit eigener Form für Referenzen.
const NO_REWRITE: [&str; 15] = [
    "FIELD-SYMBOLS",
    "DATA",
    "TYPES",
    "CONSTANTS",
    "STATICS",
    "CLASS-DATA",
    "PARAMETERS",
    "SELECT-OPTIONS",
    "CREATE",
    "GET",
    "UNASSIGN",
    "METHODS",
    "CLASS-METHODS",
    "FORM",
    "METHOD",
];

impl Lowerer {
    /// `name` ist eine Datenreferenz (`TYPE REF TO data`).
    pub(super) fn is_data_ref_name(&self, name: &str) -> bool {
        matches!(
            self.data_types.get(name),
            Some(Ty::External(i)) if self.external_types.get(*i).is_some_and(|n| n == "data")
        )
    }

    /// Neues verborgenes Feldsymbol ohne festen Typ.
    fn hidden_symbol(&mut self, out: &mut Vec<Stmt>, line: usize) -> String {
        self.hidden_fs += 1;
        let name = format!("<%d{}>", self.hidden_fs);
        self.data_types.insert(name.clone(), Ty::Dynamic);
        out.push(Stmt::FieldSymbol {
            name: name.clone(),
            ty: Ty::Dynamic,
            line,
        });
        name
    }

    /// Komponenten `a-b-c` ab dem Feldsymbol `base`, je ein verborgenes Feldsymbol. Ergebnis: das letzte.
    fn component_chain(
        &mut self,
        mut base: String,
        components: &str,
        out: &mut Vec<Stmt>,
        line: usize,
    ) -> String {
        for component in components.split('-') {
            let target = self.hidden_symbol(out, line);
            out.push(Stmt::Guarded {
                inner: Box::new(Stmt::AssignComponent {
                    component: component.to_string(),
                    structure: base,
                    target: target.clone(),
                    line,
                }),
                kind: 1,
                line,
            });
            base = target;
        }
        self.component_access = true;
        base
    }

    /// Schreibt die Zugriffe einer Anweisung um. Die Zuweisungen an die verborgenen Feldsymbole kommen nach `out`;
    /// das Ergebnis ist die Anweisung mit den Feldsymbolen. `None`, wenn es nichts umzuschreiben gibt.
    pub(super) fn rewrite_access(
        &mut self,
        s: &Statement,
        out: &mut Vec<Stmt>,
    ) -> Option<Statement> {
        let kw = s.keyword();
        if NO_REWRITE.contains(&kw.as_str()) {
            return None;
        }
        // ASSIGN: nur `dref->*` in der Quelle (z. B. `ASSIGN COMPONENT .. OF STRUCTURE dref->*`); `ASSIGN dref->*` und
        // Komponenten behalten ihre Form mit `SY-SUBRC`
        let assign = kw == "ASSIGN";
        if assign && self.lower_assign_deref(&s.tokens, s.line).is_some() {
            return None;
        }
        let line = s.line;
        let toks = &s.tokens;
        let mut result = Vec::with_capacity(toks.len());
        let mut changed = false;
        let mut i = 0;
        while i < toks.len() {
            let token = &toks[i];
            let hidden = |name: String| Token {
                kind: Kind::Word,
                text: name,
                line: token.line,
                col: token.col,
            };
            if token.kind == Kind::Word
                && toks.get(i + 1).is_some_and(|t| t.is_punct("->"))
                && self.is_data_ref_name(&word(token))
            {
                if let Some(next) = toks.get(i + 2) {
                    let star = next.is_punct("*");
                    if star || (next.kind == Kind::Word && !assign) {
                        let target = self.hidden_symbol(out, line);
                        out.push(Stmt::Guarded {
                            inner: Box::new(Stmt::AssignDeref {
                                fs: target.clone(),
                                dref: word(token),
                                line,
                            }),
                            kind: 0,
                            line,
                        });
                        let name = if star {
                            target
                        } else {
                            self.component_chain(target, &word(next), out, line)
                        };
                        result.push(hidden(name));
                        changed = true;
                        i += 3;
                        continue;
                    }
                }
            }
            if !assign && token.kind == Kind::Word && token.text.starts_with('<') {
                if let Some((symbol, components)) = token.text.split_once(">-") {
                    let symbol = format!("{}>", symbol.to_lowercase());
                    if !components.is_empty() && self.data_types.get(&symbol) == Some(&Ty::Dynamic)
                    {
                        let name =
                            self.component_chain(symbol, &components.to_lowercase(), out, line);
                        result.push(hidden(name));
                        changed = true;
                        i += 1;
                        continue;
                    }
                }
            }
            result.push(token.clone());
            i += 1;
        }
        changed.then_some(Statement {
            tokens: result,
            line,
        })
    }

    /// `GET REFERENCE OF source INTO dref` mit einer Datenreferenz als Ziel. `None` bei einer anderen Form; die bleibt
    /// eine externe Operation wie bisher.
    pub(super) fn lower_get_reference(&self, toks: &[Token], line: usize) -> Option<Stmt> {
        match toks {
            [_, reference, of, source, into, dref]
                if reference.is_word("REFERENCE")
                    && of.is_word("OF")
                    && source.kind == Kind::Word
                    && into.is_word("INTO")
                    && dref.kind == Kind::Word
                    && self.is_data_ref_name(&word(dref)) =>
            {
                Some(Stmt::GetReference {
                    dref: word(dref),
                    source: word(source),
                    line,
                })
            }
            _ => None,
        }
    }

    /// `dref = REF #( source )` (auch `REF data( source )`). `None` bei einer anderen Form.
    pub(super) fn lower_ref_constructor(&self, toks: &[Token], line: usize) -> Option<Stmt> {
        match toks {
            [dref, eq, op, ty, open, source, close]
                if dref.kind == Kind::Word
                    && eq.is_punct("=")
                    && op.is_word("REF")
                    && (ty.is_punct("#") || ty.is_word("data"))
                    && open.is_punct("(")
                    && source.kind == Kind::Word
                    && close.is_punct(")")
                    && self.is_data_ref_name(&word(dref)) =>
            {
                Some(Stmt::GetReference {
                    dref: word(dref),
                    source: word(source),
                    line,
                })
            }
            _ => None,
        }
    }

    /// Nach dem Lowering (Teil 4): Komponenten der Strukturen in der Typwelt der Feldsymbole gehören selbst dazu, denn
    /// `<fs>-komp` legt die Komponente in ein verborgenes Feldsymbol ohne festen Typ.
    pub(super) fn note_component_types(&mut self) {
        let mut i = 0;
        while i < self.dynamic_types.len() {
            if let Ty::Struct(index) = self.dynamic_types[i] {
                let fields: Vec<Ty> = self.structs[index].fields.iter().map(|(_, t)| *t).collect();
                for ty in fields {
                    self.note_dynamic_type(ty);
                }
            }
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lower::{parse_source, Stmt};

    fn stmts(src: &str) -> Vec<Stmt> {
        parse_source(src).unwrap_or_else(|e| panic!("{e:?}")).stmts
    }

    #[test]
    fn deref_in_expression_uses_hidden_field_symbol() {
        let ir = stmts(
            "DATA dref TYPE REF TO data.\nDATA x TYPE i.\nCREATE DATA dref TYPE i.\nx = dref->* + 1.\n",
        );
        assert!(ir.iter().any(|s| matches!(
            s,
            Stmt::Guarded { inner, kind: 0, .. }
                if matches!(&**inner, Stmt::AssignDeref { fs, dref, .. } if fs == "<%d1>" && dref == "dref")
        )));
        assert!(ir.iter().any(
            |s| matches!(s, Stmt::Assign { value, .. } if format!("{value:?}").contains("<%d1>"))
        ));
    }

    #[test]
    fn component_of_reference_assigns_component() {
        let ir = stmts(
            "TYPES: BEGIN OF ty_s, a TYPE i, END OF ty_s.\nDATA dref TYPE REF TO data.\nDATA x TYPE i.\n\
             CREATE DATA dref TYPE ty_s.\nx = dref->a.\n",
        );
        assert!(ir.iter().any(|s| matches!(
            s,
            Stmt::Guarded { inner, kind: 1, .. }
                if matches!(&**inner, Stmt::AssignComponent { component, structure, target, .. }
                    if component == "a" && structure == "<%d1>" && target == "<%d2>")
        )));
    }

    #[test]
    fn reference_forms() {
        let ir = stmts(
            "DATA dref TYPE REF TO data.\nDATA x TYPE i.\nGET REFERENCE OF x INTO dref.\ndref = REF #( x ).\n",
        );
        let count = ir
            .iter()
            .filter(|s| matches!(s, Stmt::GetReference { dref, source, .. } if dref == "dref" && source == "x"))
            .count();
        assert_eq!(count, 2);
    }

    #[test]
    fn typed_field_symbol_component_is_unchanged() {
        let ir = stmts(
            "TYPES: BEGIN OF ty_s, a TYPE i, END OF ty_s.\nDATA s TYPE ty_s.\nDATA x TYPE i.\n\
             FIELD-SYMBOLS <s> TYPE ty_s.\nASSIGN s TO <s>.\nx = <s>-a.\n",
        );
        assert!(!ir.iter().any(|s| matches!(s, Stmt::Guarded { .. })));
    }
}
