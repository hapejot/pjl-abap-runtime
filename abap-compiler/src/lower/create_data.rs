//! `CREATE DATA dref TYPE (name)` und `ASSIGN dref->* TO <fs>` (FR-032, Stufe 1).
//!
//! Das Lowering parst die Anweisungen, legt bei Bedarf die eingebauten Ausnahmeklassen an und sammelt die Typwelt, gegen
//! die der Codegen ein Laufzeit-Tag vergleicht (`Ir::dyn_candidates`). Die Prüfung der Referenz (`TYPE REF TO data`) und
//! des Feldsymbols liegt im Codegen, der alle Gültigkeitsbereiche kennt.

use super::*;

/// Eingebaute Ausnahmeklassen in Definitionsreihenfolge: Name und Oberklasse. `CX_DYNAMIC_CHECK` bleibt extern, wie
/// `CX_STATIC_CHECK` bei eigenen Ausnahmen.
const BUILTIN_CLASSES: [(&str, &str); 2] = [
    ("cx_sy_create_error", "cx_dynamic_check"),
    ("cx_sy_create_data_error", "cx_sy_create_error"),
];

/// Eingebaute Typen für die Typwelt: `i`, `string`, `d`, `t`, `c` und `n` mit Länge 1, `p` mit 15 Stellen. Das sind
/// die Typen, die `CREATE DATA` für die eingebauten Namen anlegt (`abap_rt::dynamic`).
fn builtin_types() -> [Ty; 7] {
    [
        Ty::Int,
        Ty::Str,
        Ty::Date,
        Ty::Char(6, CharKind::T),
        Ty::Char(1, CharKind::C),
        Ty::Char(1, CharKind::N),
        Ty::Packed {
            digits: 15,
            scale: 0,
        },
    ]
}

/// Namen eingebauter Typen, die `CREATE DATA ... TYPE name` statisch annimmt (Kleinschreibung).
const BUILTIN_TYPE_NAMES: [&str; 7] = ["c", "n", "d", "t", "i", "p", "string"];

/// Trennt `LENGTH ...` und `DECIMALS ...` vom Rest einer Typangabe.
fn split_size(spec: &[Token]) -> (&[Token], &[Token]) {
    match spec
        .iter()
        .position(|t| t.is_word("LENGTH") || t.is_word("DECIMALS"))
    {
        Some(index) => (&spec[..index], &spec[index..]),
        None => (spec, &[]),
    }
}

/// Ausdrücke hinter `LENGTH` und `DECIMALS` (in beliebiger Reihenfolge).
fn size_exprs(size: &[Token], line: usize) -> Result<(Option<Expr>, Option<Expr>), CompileError> {
    let mut length = None;
    let mut decimals = None;
    let mut index = 0;
    while index < size.len() {
        let keyword = &size[index];
        let end = size[index + 1..]
            .iter()
            .position(|t| t.is_word("LENGTH") || t.is_word("DECIMALS"))
            .map_or(size.len(), |p| index + 1 + p);
        let operand = &size[index + 1..end];
        if operand.is_empty() {
            return err(
                line,
                format!("{} expects a value", keyword.text.to_uppercase()),
            );
        }
        let value = parse_expr(operand, line)?;
        if keyword.is_word("LENGTH") {
            length = Some(value);
        } else {
            decimals = Some(value);
        }
        index = end;
    }
    Ok((length, decimals))
}

fn is_create_data(statement: &Statement) -> bool {
    statement.tokens.len() >= 2
        && statement.tokens[0].is_word("CREATE")
        && statement.tokens[1].is_word("DATA")
}

fn items_use(items: &[Item]) -> bool {
    items.iter().any(|item| match item {
        Item::Statement(s) => is_create_data(s),
        Item::Block { head, body } => is_create_data(head) || items_use(body),
    })
}

fn top_items_use(items: &[TopItem]) -> bool {
    items.iter().any(|item| match item {
        TopItem::Statement(s) => is_create_data(s),
        TopItem::Block { head, body } => is_create_data(head) || items_use(body),
        TopItem::Class(c) => c.methods.iter().any(|m| items_use(&m.body)) || items_use(&c.other),
        TopItem::Routine { body, .. } => items_use(body),
    })
}

/// Das Programm enthält `CREATE DATA`, auch in Klassen, Routinen und Funktionsgruppen.
pub(super) fn program_uses_create_data(prog: &Program) -> bool {
    top_items_use(&prog.items)
        || prog
            .function_groups
            .iter()
            .any(|g| top_items_use(&g.top) || top_items_use(&g.functions))
}

/// Definitionen der eingebauten Ausnahmeklassen, wenn das Programm `CREATE DATA` enthält. Eine Klasse, die das Programm
/// oder das Paket selbst definiert, wird nicht angelegt.
pub(super) fn builtin_classes(prog: &Program, globals: &[AbapClass]) -> Vec<AbapClass> {
    if !program_uses_create_data(prog) {
        return Vec::new();
    }
    let defined = |name: &str| {
        globals.iter().any(|c| c.name.eq_ignore_ascii_case(name))
            || prog
                .items
                .iter()
                .any(|item| matches!(item, TopItem::Class(c) if c.name.eq_ignore_ascii_case(name)))
    };
    let source: String = BUILTIN_CLASSES
        .iter()
        .filter(|(name, _)| !defined(name))
        .map(|(name, parent)| {
            format!("CLASS {name} DEFINITION INHERITING FROM {parent}.\nENDCLASS.\n")
        })
        .collect();
    parse_l1(&source)
        .items
        .into_iter()
        .filter_map(|item| match item {
            TopItem::Class(c) => Some(c),
            _ => None,
        })
        .collect()
}

/// Typ, den der Codegen mit einem Laufzeit-Tag vergleichen kann.
fn comparable(ty: Ty) -> bool {
    match ty {
        Ty::Int | Ty::Char(..) | Ty::Date | Ty::Str | Ty::Packed { .. } | Ty::Struct(_) => true,
        // Objektreferenz (Stufe 2, `TYPE REF TO`); nur aus Deklarationen, nicht jede Klasse des Programms
        Ty::Ref(_) | Ty::Iface(_) => true,
        // Interne Tabelle (Stufe 2): vergleichbar, wenn der Zeilentyp es ist
        Ty::Table(row) => !matches!(row, Elem::External(_)) && comparable(row.ty()),
        _ => false,
    }
}

fn push_with_components(ty: Ty, structs: &[StructDef], out: &mut Vec<Ty>) {
    if !comparable(ty) || out.contains(&ty) {
        return;
    }
    out.push(ty);
    match ty {
        Ty::Struct(i) => {
            for (_, field) in &structs[i].fields {
                push_with_components(*field, structs, out);
            }
        }
        Ty::Table(row) => push_with_components(row.ty(), structs, out),
        _ => {}
    }
}

/// Typwelt für `CREATE DATA`: eingebaute Typen, die deklarierten Typen und alle Typnamen (DDIC und `TYPES`), jeweils
/// mit den Komponenten ihrer Strukturen. Ohne Doppelte, in fester Reihenfolge.
pub(super) fn candidates(
    declared: &[Ty],
    names: &HashMap<String, Ty>,
    ddic: &HashMap<String, Ty>,
    structs: &[StructDef],
) -> Vec<Ty> {
    let mut out = Vec::new();
    for ty in builtin_types() {
        push_with_components(ty, structs, &mut out);
    }
    for ty in declared {
        push_with_components(*ty, structs, &mut out);
    }
    // Programmtypen verdecken DDIC-Typen gleichen Namens
    let mut named: std::collections::BTreeMap<&String, &Ty> = ddic.iter().collect();
    named.extend(names.iter());
    for (_, ty) in named {
        // Klassen und Interfaces stehen als Referenz im Namensverzeichnis; sie zählen nur, wenn deklariert
        if !matches!(ty, Ty::Ref(_) | Ty::Iface(_)) {
            push_with_components(*ty, structs, &mut out);
        }
    }
    out
}

/// Typen des Programms für dynamische Namen (`CREATE DATA ... TYPE (name)`, Stufe 2): alle Typnamen außer DDIC-Typen
/// des Projekts (die stehen in der Typtabelle des Projekts) und Klassen oder Interfaces. In fester Reihenfolge.
pub(super) fn program_types(
    names: &HashMap<String, Ty>,
    ddic_type_names: &std::collections::BTreeSet<String>,
) -> Vec<(String, Ty)> {
    let mut out: Vec<(String, Ty)> = names
        .iter()
        .filter(|(name, ty)| {
            !ddic_type_names.contains(*name) && !matches!(ty, Ty::Ref(_) | Ty::Iface(_))
        })
        .map(|(name, ty)| (name.clone(), *ty))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

impl Lowerer {
    /// Typ, der per `ASSIGN` oder `ASSIGN COMPONENT` in ein Feldsymbol ohne festen Typ gelangen kann (Typwelt der
    /// Feldsymbole, `Ir::dynamic_types`). Nur Typen mit Typdeskriptor im Codegen.
    pub(super) fn note_dynamic_type(&mut self, ty: Ty) {
        if matches!(ty, Ty::Int | Ty::Char(..) | Ty::Str | Ty::Struct(_))
            && !self.dynamic_types.contains(&ty)
        {
            self.dynamic_types.push(ty);
        }
    }

    /// Merkt einen deklarierten Typ für die Typwelt von `CREATE DATA`.
    pub(super) fn note_declared_type(&mut self, ty: Ty) {
        if comparable(ty) && !self.declared_types.contains(&ty) {
            self.declared_types.push(ty);
        }
    }

    /// `CREATE DATA`. Formen:
    ///
    /// - `TYPE (name)`, `TYPE [STANDARD] TABLE OF (name)`: Name zur Laufzeit (eingebaut, Programmtyp, DDIC).
    /// - `TYPE (name) LENGTH len [DECIMALS dec]` und `TYPE c|n|p LENGTH len` mit Länge aus einer Variablen: zur Laufzeit.
    /// - `TYPE name` und `TYPE [STANDARD] TABLE OF name` mit eingebautem oder DDIC-Typ: Name zur Laufzeit wie in Stufe 1.
    /// - jede andere statische Typangabe (`TYPES`, `LENGTH`/`DECIMALS` mit Zahl, `REF TO`, Tabelle eines Programmtyps)
    ///   und `LIKE dobj`: Typ zur Übersetzungszeit (`shape`).
    pub(super) fn lower_create_data(
        &mut self,
        toks: &[Token],
        line: usize,
        out: &mut Vec<Stmt>,
    ) -> Result<(), CompileError> {
        self.create_data = true;
        let Some(dref) = toks.get(2).filter(|t| t.kind == Kind::Word) else {
            return err(line, "CREATE DATA expects a reference name");
        };
        let dref = word(dref);
        let mut stmt = Stmt::CreateData {
            dref,
            name: Expr::Lit(String::new()),
            table: false,
            shape: None,
            length: None,
            decimals: None,
            line,
        };
        let Stmt::CreateData {
            name,
            table,
            shape,
            length,
            decimals,
            ..
        } = &mut stmt
        else {
            unreachable!("CreateData was built above");
        };
        match toks.get(3) {
            Some(t) if t.is_word("LIKE") => {
                let ty = self.ty_of_like(&toks[4..], line)?;
                *shape = Some(ty);
            }
            Some(t) if t.is_word("TYPE") && !toks.get(4).is_some_and(|t| t.is_word("HANDLE")) => {
                let spec = &toks[4..];
                let (head, size) = split_size(spec);
                let mut head = head;
                if head.first().is_some_and(|t| t.is_word("STANDARD")) {
                    head = &head[1..];
                }
                *table = head.len() > 2 && head[0].is_word("TABLE") && head[1].is_word("OF");
                if *table {
                    head = &head[2..];
                }
                let (size_length, size_decimals) = size_exprs(size, line)?;
                // Eingebauter Typ mit LENGTH/DECIMALS immer über die Laufzeit: `p` mit Nachkommastellen bildet `ty_of`
                // nicht ab (gepackte Zahlen kommen dort nur aus dem DDIC)
                let builtin_sized = !size.is_empty()
                    && matches!(head, [single] if BUILTIN_TYPE_NAMES.contains(&word(single).as_str()));
                if *table && builtin_sized {
                    return err(
                        line,
                        "CREATE DATA ... TABLE OF with LENGTH or DECIMALS is not supported yet",
                    );
                }
                match head {
                    // TYPE (name): Literal oder Variable in Klammern
                    [open, inner @ .., close]
                        if open.is_punct("(") && close.is_punct(")") && inner.len() == 1 =>
                    {
                        *name = parse_expr(inner, line)?;
                        *length = size_length;
                        *decimals = size_decimals;
                    }
                    [single] if single.kind == Kind::Word && builtin_sized => {
                        *name = Expr::Lit(word(single).to_uppercase());
                        *length = size_length;
                        *decimals = size_decimals;
                    }
                    [single] if single.kind == Kind::Word && size.is_empty() => {
                        let type_name = word(single);
                        self.ddic_ty(&type_name);
                        if let Some(message) = self.ddic_unsupported.get(&type_name) {
                            return err(line, message.clone());
                        }
                        if BUILTIN_TYPE_NAMES.contains(&type_name.as_str())
                            || self.ddic_type_names.contains(&type_name)
                        {
                            *name = Expr::Lit(type_name.to_uppercase());
                        } else if self.names.contains_key(&type_name)
                            || self.names.contains_key(&self.qualified_type(&type_name))
                        {
                            *shape = Some(self.ty_of(spec, line)?);
                            *table = false;
                        } else {
                            return err(line, format!("Type '{type_name}' is not defined"));
                        }
                    }
                    _ => {
                        *shape = Some(self.ty_of(spec, line)?);
                        *table = false;
                    }
                }
                if *table && (length.is_some() || decimals.is_some()) {
                    return err(
                        line,
                        "CREATE DATA ... TABLE OF with LENGTH or DECIMALS from a variable is not supported yet",
                    );
                }
            }
            _ => {
                out.push(Stmt::ExternalOperation {
                    name: "create_data".into(),
                    line,
                });
                return Ok(());
            }
        }
        if let Some(ty) = *shape {
            self.note_declared_type(ty);
        }
        out.push(stmt);
        Ok(())
    }

    /// `ASSIGN dref->* TO <fs>`. `None`, wenn die Anweisung keine Dereferenzierung ist.
    pub(super) fn lower_assign_deref(&self, toks: &[Token], line: usize) -> Option<Stmt> {
        match toks {
            [_, dref, arrow, star, to, fs]
                if dref.kind == Kind::Word
                    && arrow.is_punct("->")
                    && star.is_punct("*")
                    && to.is_word("TO")
                    && fs.kind == Kind::Word
                    && fs.text.starts_with('<') =>
            {
                Some(Stmt::AssignDeref {
                    fs: word(fs),
                    dref: word(dref),
                    line,
                })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lower::{parse_source, Expr, Stmt, Ty};

    fn first_create(src: &str) -> Stmt {
        let ir = parse_source(src).unwrap_or_else(|e| panic!("{e:?}"));
        ir.stmts
            .into_iter()
            .find(|s| matches!(s, Stmt::CreateData { .. }))
            .expect("CREATE DATA")
    }

    #[test]
    fn dynamic_name_from_variable_and_literal() {
        let stmt = first_create(
            "DATA dref TYPE REF TO data.\nDATA name TYPE c LENGTH 30.\nCREATE DATA dref TYPE (name).",
        );
        assert!(matches!(stmt, Stmt::CreateData { name: Expr::Var(ref n), .. } if n == "name"));
        let stmt = first_create("DATA dref TYPE REF TO data.\nCREATE DATA dref TYPE ('ZT_HEAD').");
        assert!(matches!(stmt, Stmt::CreateData { name: Expr::Lit(ref n), .. } if n == "ZT_HEAD"));
    }

    #[test]
    fn static_builtin_name_becomes_an_upper_case_literal() {
        let stmt = first_create("DATA dref TYPE REF TO data.\nCREATE DATA dref TYPE i.");
        assert!(matches!(stmt, Stmt::CreateData { name: Expr::Lit(ref n), .. } if n == "I"));
    }

    #[test]
    fn program_types_like_and_literal_length_are_known_at_compile_time() {
        let shape = |src: &str| match first_create(src) {
            Stmt::CreateData { shape, .. } => shape,
            _ => unreachable!(),
        };
        let head = "DATA dref TYPE REF TO data.\nTYPES ty_x TYPE i.\nDATA x TYPE c LENGTH 4.\n";
        assert_eq!(
            shape(&format!("{head}CREATE DATA dref TYPE ty_x.")),
            Some(Ty::Int)
        );
        assert_eq!(
            shape(&format!("{head}CREATE DATA dref LIKE x.")),
            Some(Ty::Char(4, crate::lower::CharKind::C))
        );
        // Eingebauter Typ mit LENGTH: zur Laufzeit, auch mit Zahl
        assert_eq!(
            shape(&format!("{head}CREATE DATA dref TYPE c LENGTH 37.")),
            None
        );
        assert_eq!(
            shape(&format!(
                "{head}CREATE DATA dref TYPE STANDARD TABLE OF ty_x."
            )),
            Some(Ty::Table(crate::lower::Elem::Int))
        );
    }

    #[test]
    fn length_from_a_variable_is_evaluated_at_runtime() {
        let stmt = first_create(
            "DATA dref TYPE REF TO data.\nDATA len TYPE i.\nCREATE DATA dref TYPE p LENGTH len DECIMALS 2.",
        );
        let Stmt::CreateData {
            name,
            shape,
            length,
            decimals,
            ..
        } = stmt
        else {
            unreachable!()
        };
        assert_eq!(name, Expr::Lit("P".into()));
        assert_eq!(shape, None);
        assert_eq!(length, Some(Expr::Var("len".into())));
        assert_eq!(decimals, Some(Expr::Int(2)));
    }

    #[test]
    fn unknown_static_type_is_a_compile_error() {
        let errors = parse_source("DATA dref TYPE REF TO data.\nCREATE DATA dref TYPE ty_nope.")
            .unwrap_err();
        assert!(
            errors[0].message.contains("Type 'ty_nope' is not defined"),
            "{errors:?}"
        );
    }

    #[test]
    fn other_forms_stay_external_operations() {
        let ir = parse_source(
            "DATA dref TYPE REF TO data.\nDATA h TYPE i.\nCREATE DATA dref TYPE HANDLE h.",
        )
        .unwrap();
        let external = ir
            .stmts
            .iter()
            .filter(|s| matches!(s, Stmt::ExternalOperation { name, .. } if name == "create_data"))
            .count();
        assert_eq!(external, 1);
    }

    #[test]
    fn table_of_static_and_dynamic_names() {
        let stmt = first_create("DATA dref TYPE REF TO data.\nCREATE DATA dref TYPE TABLE OF i.");
        assert!(
            matches!(stmt, Stmt::CreateData { name: Expr::Lit(ref n), table: true, .. } if n == "I")
        );
        let stmt = first_create(
            "DATA dref TYPE REF TO data.\nDATA name TYPE string.\n\
             CREATE DATA dref TYPE STANDARD TABLE OF (name).",
        );
        assert!(
            matches!(stmt, Stmt::CreateData { name: Expr::Var(ref n), table: true, .. } if n == "name")
        );
    }

    #[test]
    fn tables_with_comparable_rows_are_candidates() {
        let ir = parse_source(
            "DATA dref TYPE REF TO data.\nDATA itab TYPE TABLE OF i.\nCREATE DATA dref TYPE i.",
        )
        .unwrap();
        assert!(ir
            .dyn_candidates
            .contains(&Ty::Table(crate::lower::Elem::Int)));
    }

    #[test]
    fn builtin_exception_classes_only_with_create_data() {
        let ir = parse_source("DATA dref TYPE REF TO data.\nCREATE DATA dref TYPE i.").unwrap();
        let names: Vec<&str> = ir.classes.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["cx_sy_create_error", "cx_sy_create_data_error"]);
        assert!(!ir.dyn_candidates.is_empty());
        let ir = parse_source("DATA x TYPE i.").unwrap();
        assert!(ir.classes.is_empty());
        assert!(ir.dyn_candidates.is_empty());
    }

    #[test]
    fn candidates_hold_builtins_declared_types_and_components() {
        let ir = parse_source(
            "TYPES: BEGIN OF ty_s,\n  a TYPE c LENGTH 7,\n  b TYPE n LENGTH 3,\nEND OF ty_s.\n\
             DATA dref TYPE REF TO data.\nDATA s TYPE ty_s.\nCREATE DATA dref TYPE i.",
        )
        .unwrap();
        use crate::lower::CharKind;
        for ty in [
            Ty::Int,
            Ty::Str,
            Ty::Char(7, CharKind::C),
            Ty::Char(3, CharKind::N),
        ] {
            assert!(ir.dyn_candidates.contains(&ty), "{ty:?}");
        }
        assert!(ir.dyn_candidates.iter().any(|t| matches!(t, Ty::Struct(_))));
    }

    #[test]
    fn assign_deref_is_its_own_statement() {
        let ir =
            parse_source("DATA dref TYPE REF TO data.\nFIELD-SYMBOLS <v>.\nASSIGN dref->* TO <v>.")
                .unwrap();
        assert!(ir.stmts.iter().any(
            |s| matches!(s, Stmt::AssignDeref { fs, dref, .. } if fs == "<v>" && dref == "dref")
        ));
    }
}
