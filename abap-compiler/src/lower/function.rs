//! Funktionsbausteine (FR-021 Stufe 1): Kopf mit `IMPORTING`/`EXPORTING`/`CHANGING`/`EXCEPTIONS`,
//! `CALL FUNCTION 'name' ...` und `RAISE` im Rumpf.
//!
//! Der Name des Aufrufs wird zur Übersetzungszeit gegen die Bausteine des Programms geprüft. Die übrige
//! Schnittstellenprüfung (Namen, Richtung, Pflichtparameter, Ausnahmen) findet beim Codegen statt, wo alle
//! Kopfzeilen bekannt sind, ebenso wie die Typprüfung der Aktualparameter.

use super::*;
use crate::inspect::abap::{FunctionGroup, InterfaceMark, Member, MemberKind, Visibility};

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

/// `CALL FUNCTION 'name' DESTINATION 'dest' ...` (FR-023, Stufe 1). `toks` beginnen beim Schlüsselwort `DESTINATION`.
/// Der Baustein ist nicht in den Quellen definiert, daher gibt es hier keine Prüfung gegen lokale Bausteine. Die
/// Destination muss ein Zeichenliteral sein; Variablen sind offen (siehe FR-023). `interface` ist die Schnittstelle aus
/// dem DDIC-Ordner (FR-030, Stufe 1) oder `None`, wenn der Codegen sie am System liest.
fn lower_call_function_remote(
    name: &str,
    toks: &[Token],
    line: usize,
    interface: Option<Vec<crate::rfc::RemoteParam>>,
) -> Result<Stmt, CompileError> {
    let Some(destination) = toks.get(1).and_then(|token| literal_content(&token.text)) else {
        return err(
            line,
            "DESTINATION needs a character literal with the destination name (variables are not supported yet)",
        );
    };
    let (params, exceptions) = lower_call_args(&toks[2..], Some(name), line)?;
    Ok(Stmt::CallFunctionRemote {
        name: name.to_uppercase(),
        destination: destination.to_string(),
        params,
        exceptions,
        interface,
        line,
    })
}

/// Abschnitte `EXPORTING`, `IMPORTING`, `CHANGING`, `TABLES` und `EXCEPTIONS` eines `CALL FUNCTION` (FR-021, FR-025). `name`
/// ist der Name des Bausteins beim statischen Aufruf, `None` beim dynamischen (nur für Meldungen).
fn lower_call_args(
    toks: &[Token],
    name: Option<&str>,
    line: usize,
) -> Result<(Vec<FuncActual>, Vec<FuncException>), CompileError> {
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
            "TABLES" => FuncKw::Tables,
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
                    match name {
                        Some(name) => format!(
                            "Parameters of function module '{name}' must be named (name = value)"
                        ),
                        None => {
                            "Parameters of a dynamic CALL FUNCTION must be named (name = value)"
                                .to_string()
                        }
                    },
                );
            };
            params.push(FuncActual {
                name: pname,
                kw,
                expr: arg.expr,
            });
        }
    }
    Ok((params, exceptions))
}

/// Je Parameter, der `DEFAULT` trägt: Name und Literal als Ausdruck (FR-029).
type DefaultList = Vec<(String, Expr)>;

/// Entnimmt `DEFAULT literal` aus einem Abschnitt des Kopfs (FR-029, Stufe 1). Liefert die Tokens ohne die
/// DEFAULT-Angaben und je Parameter den Namen mit dem Literal als Ausdruck. Ein Name oder eine Konstante nach
/// `DEFAULT` ist ein Übersetzungsfehler, bis ihre Auswertung geklärt ist (FR-029, F3).
fn split_defaults(body: &[Token], line: usize) -> Result<(Vec<Token>, DefaultList), CompileError> {
    let mut rest = Vec::new();
    let mut defaults = Vec::new();
    let mut current: Option<String> = None;
    let mut i = 0;
    while i < body.len() {
        let t = &body[i];
        if t.is_word("DEFAULT") {
            let Some(name) = current.clone() else {
                return err(
                    line,
                    "DEFAULT without a parameter name in the function module header",
                );
            };
            let Some(value) = body.get(i + 1) else {
                return err(line, format!("DEFAULT of parameter '{name}' needs a value"));
            };
            let expr = match value.kind {
                Kind::Literal => super::stmt::parse_constant_expr(std::slice::from_ref(value), line)?,
                // Ganzzahl wie im übrigen Ausdruck (tokens.rs), nicht als Text
                Kind::Word if value.text.chars().all(|c| c.is_ascii_digit()) => Expr::Int(
                    value
                        .text
                        .parse()
                        .or_else(|_| err(line, "Number too large"))?,
                ),
                Kind::Word => {
                    return err(
                        line,
                        format!(
                            "DEFAULT of parameter '{name}' is '{}': constants and names are not supported yet",
                            value.text
                        ),
                    )
                }
                _ => {
                    return err(
                        line,
                        format!("DEFAULT of parameter '{name}' needs a literal"),
                    )
                }
            };
            // Nach dem Literal kommt Ende, OPTIONAL oder der nächste Parameter (`name TYPE|LIKE`)
            let ends = match body.get(i + 2) {
                None => true,
                Some(next) => {
                    next.is_word("OPTIONAL")
                        || (next.kind == Kind::Word
                            && body
                                .get(i + 3)
                                .is_some_and(|n| n.is_word("TYPE") || n.is_word("LIKE")))
                }
            };
            if !ends {
                return err(
                    line,
                    format!("DEFAULT of parameter '{name}' takes a single literal"),
                );
            }
            defaults.push((name, expr));
            i += 2;
            continue;
        }
        if t.kind == Kind::Word
            && body
                .get(i + 1)
                .is_some_and(|n| n.is_word("TYPE") || n.is_word("LIKE"))
        {
            current = Some(word(t));
        }
        rest.push(t.clone());
        i += 1;
    }
    Ok((rest, defaults))
}

/// Prüft ein `DEFAULT` eines Parameters des Kopfs (FR-029). Erlaubt nur bei `IMPORTING` (F5), nur zusammen mit
/// `OPTIONAL` (F4, Projektfestlegung) und nur bei elementaren Typen (F6).
fn check_default(
    name: &str,
    ty: Ty,
    kw: FuncKw,
    optional: bool,
    line: usize,
) -> Result<(), CompileError> {
    if kw != FuncKw::Importing {
        return err(
            line,
            format!(
                "DEFAULT is only supported for IMPORTING parameters, but '{name}' is {}",
                kw.keyword()
            ),
        );
    }
    if !optional {
        return err(
            line,
            format!("DEFAULT for parameter '{name}' needs OPTIONAL"),
        );
    }
    match ty {
        Ty::Char(..) | Ty::Str | Ty::Int | Ty::Packed { .. } | Ty::Date => Ok(()),
        _ => err(
            line,
            format!("DEFAULT is not supported for parameter '{name}' of this type"),
        ),
    }
}

/// Ein `FUNCTION`-Block (FR-021).
pub(super) fn is_function_item(item: &TopItem) -> bool {
    matches!(item, TopItem::Routine { kind, .. } if kind == "FUNCTION")
}

/// Zeile eines Elements des TOP-Includes, für Fehlermeldungen.
fn top_item_line(item: &TopItem) -> usize {
    match item {
        TopItem::Statement(s) => s.line,
        TopItem::Block { head, .. } | TopItem::Routine { head, .. } => head.line,
        TopItem::Class(c) => c.head.line,
    }
}

/// Wendet die Angaben `VALUE(x)` und `REFERENCE(x)` aus dem Kommentarblock auf die Parameter des Kopfs an (FR-028,
/// Stufe 2). Ist ein Block vorhanden (`block` ist `Some`), ist er die Quelle der Übergabe: `VALUE(x)` setzt die Kopie,
/// `REFERENCE(x)` lässt den Parameter bei Referenz. Ein Parameter ohne Angabe im Block ist Referenz, auch wenn die
/// Altform (FUNCTION-Zeile) `VALUE(x)` trägt (Festlegung des Nutzers, Q3). Ohne Block (`None`) bleibt die Altform
/// maßgeblich. Gleiche `VALUE`-Angabe in der Altform und im Block ist erlaubt. Ein Widerspruch (Altform `VALUE`, Block
/// `REFERENCE`) ist ein Übersetzungsfehler. Eine Angabe für einen Namen, den die Schnittstelle nicht hat, ist ebenfalls
/// ein Fehler.
fn apply_interface_marks(
    name: &str,
    params: &mut [FuncParam],
    block: Option<&[InterfaceMark]>,
) -> Result<(), CompileError> {
    // Ohne Kommentarblock gilt die Altform (wie vor Stufe 2)
    let Some(marks) = block else {
        return Ok(());
    };
    let mut named: Vec<&str> = Vec::new();
    // Positionen der Parameter, die der Block mit `VALUE(x)` als Kopie angibt
    let mut by_value: Vec<usize> = Vec::new();
    for mark in marks {
        if named.contains(&mark.name.as_str()) {
            return err(
                mark.line,
                format!(
                    "Parameter '{}' is named twice in the interface comment of function module '{name}'",
                    mark.name
                ),
            );
        }
        named.push(&mark.name);
        let Some(index) = params.iter().position(|p| p.name == mark.name) else {
            return err(
                mark.line,
                format!(
                    "Interface comment names parameter '{}', but function module '{name}' has no such parameter",
                    mark.name
                ),
            );
        };
        let param = &params[index];
        if mark.value {
            // VALUE bei TABLES ist ein Übersetzungsfehler (FR-028, R5, P5)
            if param.kw == FuncKw::Tables {
                return err(
                    mark.line,
                    format!(
                        "VALUE is not supported for TABLES parameter '{}' of function module '{name}'",
                        param.name
                    ),
                );
            }
            by_value.push(index);
        } else if param.value {
            return err(
                mark.line,
                format!(
                    "Parameter '{}' of function module '{name}' has VALUE in its FUNCTION line but REFERENCE in its interface comment",
                    param.name
                ),
            );
        }
    }
    // Der Block ist die Quelle: nur Parameter mit `VALUE(x)` im Block sind Kopien. Ein Parameter ohne Angabe ist
    // Referenz, auch bei `VALUE` in der Altform (FR-028, Q3, P1)
    for (index, param) in params.iter_mut().enumerate() {
        param.value = by_value.contains(&index);
    }
    Ok(())
}

/// Name der Funktionsgruppe als Klasse in der IR (FR-024). Das Präfix `fugr:` ist im ABAP-Quelltext kein gültiger
/// Name. Ein Programm kann die Gruppe deshalb nicht wie eine Klasse ansprechen und es gibt keine Kollision mit
/// Klassen.
pub(super) fn function_group_class_name(group: &str) -> String {
    format!("fugr:{group}")
}

impl Lowerer {
    /// Funktionsgruppe (FR-024, Stufe 1): das TOP-Include wird zu statischen Attributen der Gruppe. Die Gruppe ist
    /// als Klasse ohne Methoden und ohne Instanzen in `classes` eingetragen; der Codegen legt ihre Attribute als
    /// `klasse=>attr` an, wie CLASS-DATA. Liefert den Index in `classes`.
    pub(super) fn define_function_group(
        &mut self,
        group: &FunctionGroup,
    ) -> Result<usize, CompileError> {
        let line = group.top.first().map_or(0, top_item_line);
        let cname = function_group_class_name(&group.name);
        if self.names.contains_key(&cname) {
            return err(
                line,
                format!("Function group '{}' is defined twice", group.name),
            );
        }
        let mut members = Vec::new();
        for item in &group.top {
            let TopItem::Statement(s) = item else {
                return err(
                    top_item_line(item),
                    format!(
                        "Only declarations are supported in the TOP include of function group '{}'",
                        group.name
                    ),
                );
            };
            let keyword = s.keyword();
            // `FUNCTION-POOL <gruppe>.` steht in jedem TOP-Include (abapGit, Ausgabe von fugrgen). Der Name ist beim
            // Laden geprüft (project.rs, FR-024), hier ist die Zeile keine Deklaration.
            if keyword == "FUNCTION-POOL" {
                continue;
            }
            let kind = match keyword.as_str() {
                "DATA" => MemberKind::Data,
                "TYPES" => MemberKind::Types,
                "CONSTANTS" => MemberKind::Constants,
                other => {
                    return err(
                        s.line,
                        format!(
                            "'{other}' is not supported in the TOP include of function group '{}'",
                            group.name
                        ),
                    )
                }
            };
            if matches!(kind, MemberKind::Data)
                && s.tokens
                    .get(1)
                    .is_some_and(|t| t.is_word("BEGIN") || t.is_word("END"))
            {
                return err(
                    s.line,
                    format!(
                        "Structured DATA in the TOP include of function group '{}' is not supported yet",
                        group.name
                    ),
                );
            }
            members.push(Member {
                visibility: Visibility::Public,
                kind,
                statement: s.clone(),
            });
        }

        let struct_idx = self.define_struct(&format!("class {cname}"), Vec::new(), line)?;
        let idx = self.classes.len();
        self.classes.push(ClassDef {
            name: cname.clone(),
            struct_idx,
            parent: None,
            interfaces: Vec::new(),
            aliases: Vec::new(),
            is_abstract: false,
            static_fields: Vec::new(),
            attr_visibility: Vec::new(),
            methods: Vec::new(),
            global: false,
        });
        self.sigs.push(HashMap::new());
        self.class_reserved.push(false);
        self.names.insert(cname.clone(), Ty::Ref(idx));

        // Typen und Konstanten der Gruppe wie die eines Klassenkopfs: Namen qualifiziert mit der Gruppe
        self.scope = Some(cname.clone());
        let statics = self.define_function_group_members(&members, &cname);
        self.scope = None;
        self.classes[idx].static_fields = statics?;
        Ok(idx)
    }

    /// Typen, Konstanten und Attribute der Gruppe. Liefert die statischen Attribute in Deklarationsreihenfolge.
    fn define_function_group_members(
        &mut self,
        members: &[Member],
        class: &str,
    ) -> Result<Vec<(String, Ty)>, CompileError> {
        self.define_local_type_aliases(members)?;
        self.define_local_data_types(members)?;
        self.define_local_structures(members)?;
        self.define_local_constants(members)?;
        let mut statics: Vec<(String, Ty)> = Vec::new();
        for member in members {
            if !matches!(member.kind, MemberKind::Data) {
                continue;
            }
            let line = member.statement.line;
            // VALUE (Startwert, FR-027) wird nicht als Typteil gelesen; es setzt den Wert beim Start des Programms
            let split = super::decl::split_data_decl(&member.statement.tokens, line)?;
            let mut statement = member.statement.clone();
            statement.tokens = split.decl;
            let (name, ty) = self.field(&statement)?;
            if statics.iter().any(|(n, _)| *n == name) {
                return err(
                    line,
                    format!("Attribute '{name}' is defined twice in the function group"),
                );
            }
            if let Some(value) = split.value {
                let value = super::stmt::parse_constant_expr(&value, line)?;
                self.static_values
                    .push((format!("{class}=>{name}"), value, line));
            }
            statics.push((name, ty));
        }
        Ok(statics)
    }

    /// Formalparameter eines Abschnitts `IMPORTING`, `EXPORTING` oder `CHANGING` im Kopf (ohne Schlüsselwort).
    fn function_params(
        &mut self,
        body: &[Token],
        kw: FuncKw,
        line: usize,
    ) -> Result<Vec<FuncParam>, CompileError> {
        let (body, defaults) = split_defaults(body, line)?;
        let params = self.parse_params(&body, line)?;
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
        let mut out = Vec::new();
        for p in params {
            let is_optional = optional.contains(&p.name);
            let default = defaults
                .iter()
                .find(|(name, _)| *name == p.name)
                .map(|(_, expr)| expr.clone());
            if default.is_some() {
                check_default(&p.name, p.ty, kw, is_optional, line)?;
            }
            out.push(FuncParam {
                optional: is_optional,
                name: p.name,
                ty: p.ty,
                kw,
                value: p.value,
                default,
            });
        }
        Ok(out)
    }

    /// Kopf `FUNCTION name IMPORTING ... EXPORTING ... CHANGING ... EXCEPTIONS ...` (FR-021 Stufe 1). Der Rumpf
    /// wird hier nicht übersetzt; die Liste der Ausnahmen gilt für `RAISE` im Rumpf. `group` ist die Funktionsgruppe
    /// (Index in `classes`, FR-024). Der Aufrufer setzt den Gruppenkontext für die Typen des Kopfs. `block` sind die
    /// Angaben `VALUE(x)`/`REFERENCE(x)` aus dem Kommentarblock des Bausteins; `None`, wenn der Baustein keinen Block
    /// hat (FR-028, Stufe 2).
    pub(super) fn parse_function_header(
        &mut self,
        head: &Statement,
        group: Option<usize>,
        block: Option<&[InterfaceMark]>,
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
                "IMPORTING" | "EXPORTING" | "CHANGING" | "TABLES" => {
                    let kw = match keyword.as_str() {
                        "IMPORTING" => FuncKw::Importing,
                        "EXPORTING" => FuncKw::Exporting,
                        "TABLES" => FuncKw::Tables,
                        _ => FuncKw::Changing,
                    };
                    for p in self.function_params(body, kw, line)? {
                        // TABLES-Parameter sind interne Tabellen (FR-021 Stufe 2, Festlegung 1). Der Typ kommt aus
                        // der Typauflösung wie bei FORM (FR-002): ein Tabellentyp oder `STANDARD TABLE OF ...`.
                        // VALUE bei TABLES ist ein Übersetzungsfehler, bis der Standard geklärt ist (FR-028, R5)
                        if kw == FuncKw::Tables && p.value {
                            return err(
                                line,
                                format!(
                                    "VALUE is not supported for TABLES parameter '{}' of function module '{name}'",
                                    p.name
                                ),
                            );
                        }
                        if kw == FuncKw::Tables && !matches!(p.ty, Ty::Table(_)) {
                            return err(
                                line,
                                format!(
                                    "TABLES parameter '{}' of function module '{name}' needs an internal table type",
                                    p.name
                                ),
                            );
                        }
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
        apply_interface_marks(&name, &mut params, block)?;
        Ok(FunctionDef {
            name,
            params,
            exceptions,
            body: Vec::new(),
            line,
            group,
        })
    }

    /// `CALL FUNCTION 'name' ...` gegen einen bekannten Baustein. `toks` sind die Tokens nach dem Namen.
    pub(super) fn lower_call_function(
        &mut self,
        name: &str,
        toks: &[Token],
        line: usize,
    ) -> Result<Stmt, CompileError> {
        if toks
            .first()
            .is_some_and(|token| token.is_word("DESTINATION"))
        {
            // FR-030, Stufe 1: liegt die Schnittstelle im DDIC-Ordner, gilt sie ohne Verbindung. Fehlt sie, liest der
            // Codegen die Schnittstelle am System über die Destination.
            let interface = match self.ddic_remote.get(&name.to_uppercase()) {
                Some(Ok(list)) => Some(list.clone()),
                Some(Err(message)) => return err(line, message.clone()),
                None => None,
            };
            return lower_call_function_remote(name, toks, line, interface);
        }
        if !self.function_names.contains(name) {
            return err(
                line,
                format!("Function module '{name}' is not defined in the sources"),
            );
        }
        let (params, exceptions) = lower_call_args(toks, Some(name), line)?;
        Ok(Stmt::CallFunction {
            name: name.to_string(),
            params,
            exceptions,
            line,
        })
    }

    /// `CALL FUNCTION name ...` mit dem Namen in einem Ausdruck (FR-025, Stufe 1). `toks` beginnen beim Namen (ohne
    /// `CALL FUNCTION`). Der Name wird nicht gegen die Bausteine geprüft: er ist erst zur Laufzeit bekannt.
    pub(super) fn lower_call_function_dynamic(
        &self,
        toks: &[Token],
        line: usize,
    ) -> Result<Stmt, CompileError> {
        let name_toks = split_sections(toks)
            .into_iter()
            .next()
            .map_or(&[][..], |(_, body)| body);
        if name_toks.is_empty() {
            return err(line, "CALL FUNCTION expects a function module name");
        }
        let name = parse_expr(name_toks, line)?;
        let (params, exceptions) = lower_call_args(&toks[name_toks.len()..], None, line)?;
        Ok(Stmt::CallFunctionDynamic {
            name,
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
    use crate::inspect::abap::{parse_l1, FunctionGroup, InterfaceMark, TopItem};
    use crate::lower::{parse_source, Stmt};

    fn parse(src: &str) -> crate::lower::Ir {
        parse_in_group(src).unwrap_or_else(|e| panic!("{e:?}"))
    }

    /// Übersetzt den Quelltext, dessen `FUNCTION`-Blöcke in der Funktionsgruppe `zfg` liegen (FR-024).
    fn parse_in_group(src: &str) -> Result<crate::lower::Ir, Vec<crate::lower::CompileError>> {
        parse_with_top("", src)
    }

    /// Angaben `VALUE(x)`/`REFERENCE(x)` aus den Kommentarblöcken des Quelltexts, wie sie das Laden liest (FR-028).
    fn marks_of(src: &str) -> std::collections::BTreeMap<String, Vec<InterfaceMark>> {
        crate::inspect::abap::interface_marks(src)
            .expect("interface comment is well formed")
            .into_iter()
            .collect()
    }

    /// Wie `parse_in_group`, mit einem TOP-Include (`top`) für die Gruppe `zfg`.
    fn parse_with_top(
        top: &str,
        src: &str,
    ) -> Result<crate::lower::Ir, Vec<crate::lower::CompileError>> {
        let mut prog = parse_l1(src);
        let (functions, items): (Vec<TopItem>, Vec<TopItem>) = prog
            .items
            .into_iter()
            .partition(|item| matches!(item, TopItem::Routine { kind, .. } if kind == "FUNCTION"));
        prog.items = items;
        prog.function_groups = vec![FunctionGroup {
            name: "zfg".into(),
            top: parse_l1(top).items,
            functions,
            interface_marks: marks_of(src),
        }];
        crate::lower::lower_program(&prog)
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
    fn call_function_destination_is_lowered_as_remote_call_without_local_definition() {
        let ir = crate::lower::parse_source("CALL FUNCTION 'rfc_ping' DESTINATION 'H20_TEST'.\n")
            .expect("a remote call needs no local definition");
        assert!(matches!(
            ir.stmts.last(),
            Some(Stmt::CallFunctionRemote { name, destination, .. })
                if name == "RFC_PING" && destination == "H20_TEST"
        ));
    }

    #[test]
    fn call_function_destination_needs_a_character_literal() {
        let errors = crate::lower::parse_source("CALL FUNCTION 'RFC_PING' DESTINATION lv_dest.\n")
            .expect_err("a variable destination must fail");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("DESTINATION needs a character literal")),
            "{errors:?}"
        );
    }

    #[test]
    fn call_function_destination_keeps_the_exporting_parameters() {
        let ir = crate::lower::parse_source(
            "CALL FUNCTION 'RFC_PING' DESTINATION 'H20_TEST' EXPORTING a = 1.\n",
        )
        .expect("parameters after DESTINATION are syntax-checked");
        assert!(matches!(
            ir.stmts.last(),
            Some(Stmt::CallFunctionRemote { params, .. }) if params.len() == 1
        ));
    }

    /// DDIC-Ordner mit `<gruppe>.fugr.xml` für `RFC_TEST` (IMPORTING `x` TYPE `zrfc_x`) und dem Datenelement `zrfc_x`
    /// (CHAR 4), wenn `with_dtel` gesetzt ist.
    fn folder_with_rfc_test(with_dtel: bool) -> crate::ddic::Ddic {
        let src = concat!(
            r#"<abapGit><asx:abap xmlns:asx="http://www.sap.com/abapxml"><asx:values>"#,
            r#"<FUNCTIONS><item><FUNCNAME>RFC_TEST</FUNCNAME><IMPORT><RSIMP>"#,
            r#"<PARAMETER>X</PARAMETER><TYP>ZRFC_X</TYP></RSIMP></IMPORT></item></FUNCTIONS>"#,
            r#"</asx:values></asx:abap></abapGit>"#
        );
        let files = if with_dtel {
            vec![(
                "zrfc_x.dtel.xml".to_string(),
                "<DD04V><ROLLNAME>ZRFC_X</ROLLNAME><DATATYPE>CHAR</DATATYPE><LENG>000004</LENG></DD04V>"
                    .to_string(),
            )]
        } else {
            Vec::new()
        };
        let mut ddic = crate::ddic::from_files(&files);
        ddic.functions = crate::fugr_xml::read_functions("ddic/zrfc.fugr.xml", src).expect("reads");
        ddic
    }

    #[test]
    fn call_function_destination_takes_the_interface_from_the_ddic_folder() {
        let ir = crate::lower::parse_source_with(
            "DATA lv TYPE zrfc_x.\nCALL FUNCTION 'rfc_test' DESTINATION 'H20_TEST' EXPORTING x = lv.\n",
            &folder_with_rfc_test(true),
        )
        .expect("the interface of the folder is enough, no system is asked");
        assert!(matches!(
            ir.stmts.last(),
            Some(Stmt::CallFunctionRemote { interface: Some(list), .. })
                if list.len() == 1 && list[0].name == "X" && list[0].length == 8
        ));
    }

    #[test]
    fn call_function_destination_without_an_interface_in_the_folder_asks_the_system() {
        let ir = crate::lower::parse_source_with(
            "CALL FUNCTION 'RFC_PING' DESTINATION 'H20_TEST'.\n",
            &folder_with_rfc_test(true),
        )
        .expect("no folder entry for this name");
        assert!(matches!(
            ir.stmts.last(),
            Some(Stmt::CallFunctionRemote {
                interface: None,
                ..
            })
        ));
    }

    #[test]
    fn call_function_destination_reports_a_missing_type_of_the_folder_interface_at_the_call() {
        let errors = crate::lower::parse_source_with(
            "CALL FUNCTION 'RFC_TEST' DESTINATION 'H20_TEST' EXPORTING x = 'AB'.\n",
            &folder_with_rfc_test(false),
        )
        .expect_err("the type ZRFC_X is not in the folder");
        assert!(
            errors.iter().any(|e| {
                e.message.contains("'ZRFC_X'")
                    && e.message.contains("zrfc_x.dtel.xml or zrfc_x.tabl.xml")
            }),
            "{errors:?}"
        );
    }

    #[test]
    fn exception_numbers_must_be_explicit_return_codes() {
        let errors =
            parse_in_group("FUNCTION zf.\nENDFUNCTION.\nCALL FUNCTION 'ZF' EXCEPTIONS fehler.\n")
                .expect_err("missing return code must fail");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("needs a return code")),
            "{errors:?}"
        );
    }

    #[test]
    fn others_with_return_code_zero_is_accepted_in_call_function() {
        // FR-027 (Zusatz): `EXCEPTIONS others = 0` ist zulässig; die Zahl 0 wird wie jede andere Zahl übernommen
        let ir = parse_in_group(
            "FUNCTION zf.\nENDFUNCTION.\nCALL FUNCTION 'ZF' EXCEPTIONS others = 0.\n",
        )
        .expect("others = 0 is accepted");
        assert!(
            ir.stmts.iter().any(|s| matches!(
                s,
                Stmt::CallFunction { exceptions, .. }
                    if exceptions.iter().any(|e| e.name == "others" && e.number == 0)
            )),
            "{:?}",
            ir.stmts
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
        let errors =
            parse_in_group("FUNCTION zf EXCEPTIONS nicht_da.\n  RAISE anders.\nENDFUNCTION.\n")
                .expect_err("undeclared exception must fail");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("'anders' is not declared")),
            "{errors:?}"
        );
    }

    #[test]
    fn default_literal_is_kept_with_its_parameter() {
        let ir = parse(
            "FUNCTION zf IMPORTING iv_x TYPE c DEFAULT 'X' OPTIONAL iv_n TYPE i.\nENDFUNCTION.\n",
        );
        let params = &ir.functions[0].params;
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].default, Some(crate::lower::Expr::Lit("X".into())));
        assert!(params[0].optional);
        assert_eq!(params[1].default, None);
    }

    #[test]
    fn default_before_optional_and_numeric_literal_are_accepted() {
        let ir = parse("FUNCTION zf IMPORTING iv_n TYPE i DEFAULT 0 OPTIONAL.\nENDFUNCTION.\n");
        let p = &ir.functions[0].params[0];
        assert_eq!(p.default, Some(crate::lower::Expr::Int(0)));
        assert!(p.optional);
    }

    #[test]
    fn default_with_constant_name_is_a_translation_error_naming_it() {
        let err = parse_with_top(
            "",
            "FUNCTION zf IMPORTING iv_x TYPE c DEFAULT abap_false OPTIONAL.\nENDFUNCTION.\n",
        )
        .expect_err("must fail");
        assert!(err[0].message.contains("abap_false"), "{}", err[0].message);
        assert!(
            err[0].message.contains("not supported yet"),
            "{}",
            err[0].message
        );
    }

    #[test]
    fn default_without_optional_is_a_translation_error() {
        let err = parse_with_top(
            "",
            "FUNCTION zf IMPORTING iv_x TYPE c DEFAULT 'X'.\nENDFUNCTION.\n",
        )
        .expect_err("must fail");
        assert!(
            err[0].message.contains("needs OPTIONAL"),
            "{}",
            err[0].message
        );
    }

    #[test]
    fn default_on_changing_or_tables_is_a_translation_error() {
        let changing = parse_with_top(
            "",
            "FUNCTION zf CHANGING cv TYPE c DEFAULT 'X' OPTIONAL.\nENDFUNCTION.\n",
        )
        .expect_err("must fail");
        assert!(
            changing[0].message.contains("only supported for IMPORTING"),
            "{}",
            changing[0].message
        );
        let tables = parse_with_top(
            "",
            "FUNCTION zf TABLES tt TYPE STANDARD TABLE OF i DEFAULT 'X' OPTIONAL.\nENDFUNCTION.\n",
        )
        .expect_err("must fail");
        assert!(
            tables[0].message.contains("only supported for IMPORTING"),
            "{}",
            tables[0].message
        );
    }

    #[test]
    fn default_on_structure_is_a_translation_error() {
        let err = parse_with_top(
            "",
            "TYPES: BEGIN OF ts, a TYPE i, END OF ts.\nFUNCTION zf IMPORTING is_s TYPE ts DEFAULT 'X' OPTIONAL.\nENDFUNCTION.\n",
        )
        .expect_err("must fail");
        assert!(
            err[0].message.contains("of this type"),
            "{}",
            err[0].message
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
        let errors = parse_in_group("FUNCTION zf IMPORTING a TYPE i.\n  a = 1.\nENDFUNCTION.\n")
            .expect_err("IMPORTING is read-only");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("Importing parameter 'a' is read-only")),
            "{errors:?}"
        );
    }

    #[test]
    fn tables_parameter_with_table_type_is_kept_as_table_with_optional_flag() {
        // FR-021 Stufe 2: TABLES-Parameter sind interne Tabellen, OPTIONAL bleibt erhalten
        let ir = parse_in_group(
            "FUNCTION zf TABLES t TYPE STANDARD TABLE OF i OPTIONAL.\nENDFUNCTION.\n",
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        let params = &ir.functions[0].params;
        assert_eq!(params.len(), 1);
        assert_eq!(params[0].kw, crate::lower::FuncKw::Tables);
        assert!(params[0].optional);
        assert!(
            matches!(params[0].ty, crate::lower::Ty::Table(_)),
            "{params:?}"
        );
    }

    #[test]
    fn tables_parameter_with_elementary_type_is_a_translation_error() {
        let errors = parse_in_group("FUNCTION zf TABLES t TYPE i.\nENDFUNCTION.\n")
            .expect_err("TABLES needs an internal table type");
        assert!(
            errors.iter().any(|e| e.message.contains(
                "TABLES parameter 't' of function module 'zf' needs an internal table type"
            )),
            "{errors:?}"
        );
    }

    #[test]
    fn call_function_with_tables_keeps_the_section_kind() {
        let ir = parse_in_group(
            "FUNCTION zf TABLES t TYPE STANDARD TABLE OF i.\nENDFUNCTION.\nCALL FUNCTION 'ZF' TABLES t = x.\n",
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(
            ir.stmts.iter().any(|s| matches!(
                s,
                Stmt::CallFunction { params, .. }
                    if params.len() == 1 && params[0].name == "t" && params[0].kw == crate::lower::FuncKw::Tables
            )),
            "{:?}",
            ir.stmts
        );
    }

    #[test]
    fn function_outside_a_function_group_is_a_translation_error() {
        let errors = parse_source("FUNCTION zf.\nENDFUNCTION.\n")
            .expect_err("a function without function group must fail");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("is not in a function group")),
            "{errors:?}"
        );
    }

    #[test]
    fn top_declarations_become_static_attributes_of_the_group() {
        let ir = parse_with_top(
            "DATA gv_count TYPE i.\nDATA gv_name TYPE c LENGTH 3.\n",
            "FUNCTION zf_inc.\n  gv_count = gv_count + 1.\nENDFUNCTION.\n",
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        let group = ir.functions[0].group.expect("the function knows its group");
        assert_eq!(ir.classes[group].name, "fugr:zfg");
        let names: Vec<&str> = ir.classes[group]
            .static_fields
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(names, ["gv_count", "gv_name"]);
        assert!(!ir.functions[0].body.is_empty());
    }

    #[test]
    fn function_pool_line_in_top_include_is_accepted_and_is_not_an_attribute() {
        let ir = parse_with_top(
            "FUNCTION-POOL zfg.\nDATA gv_count TYPE i.\n",
            "FUNCTION zf_inc.\n  gv_count = gv_count + 1.\nENDFUNCTION.\n",
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        let group = ir.functions[0].group.expect("the function knows its group");
        let names: Vec<&str> = ir.classes[group]
            .static_fields
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        assert_eq!(names, ["gv_count"]);
    }

    #[test]
    fn value_in_top_declaration_is_assigned_before_the_program_body() {
        // FR-027: VALUE im TOP-Include setzt den Startwert des Attributs vor dem Programmrumpf
        let ir = parse_with_top(
            "DATA gv_count TYPE i VALUE 5.\n",
            "FUNCTION zf.\nENDFUNCTION.\n",
        )
        .expect("VALUE in a TOP declaration is allowed");
        assert!(
            matches!(
                ir.stmts.first(),
                Some(Stmt::Assign { target: crate::lower::Target::Var(name), .. })
                    if name == "fugr:zfg=>gv_count"
            ),
            "{:?}",
            ir.stmts
        );
    }

    #[test]
    fn form_in_top_include_is_a_translation_error() {
        let errors = parse_with_top("FORM f.\nENDFORM.\n", "FUNCTION zf.\nENDFUNCTION.\n")
            .expect_err("only declarations belong in the TOP include");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("Only declarations are supported")),
            "{errors:?}"
        );
    }

    #[test]
    fn dynamic_call_with_variable_name_is_not_checked_at_translation() {
        // FR-025: der Name steht erst zur Laufzeit fest, also kein Fehler wie bei einem unbekannten Literal
        let ir = parse_in_group(
            "FUNCTION zf.\nENDFUNCTION.\nDATA lv_name TYPE c.\nCALL FUNCTION lv_name EXPORTING a = 1.\n",
        )
        .expect("a dynamic name is not checked against the functions");
        assert!(
            ir.stmts.iter().any(|s| matches!(
                s,
                Stmt::CallFunctionDynamic { params, exceptions, .. }
                    if params.len() == 1 && params[0].name == "a" && exceptions.is_empty()
            )),
            "{:?}",
            ir.stmts
        );
    }

    #[test]
    fn dynamic_call_keeps_the_exception_list_of_the_caller() {
        let ir = parse_in_group(
            "FUNCTION zf.\nENDFUNCTION.\nCALL FUNCTION lv_name EXCEPTIONS klein = 1 OTHERS = 9.\n",
        )
        .expect("EXCEPTIONS of a dynamic call");
        assert!(
            ir.stmts.iter().any(|s| matches!(
                s,
                Stmt::CallFunctionDynamic { exceptions, .. }
                    if exceptions.iter().any(|e| e.name == "klein" && e.number == 1)
                        && exceptions.iter().any(|e| e.name == "others" && e.number == 9)
            )),
            "{:?}",
            ir.stmts
        );
    }

    #[test]
    fn dynamic_call_parameters_must_be_named() {
        let errors = parse_in_group(
            "FUNCTION zf.\nENDFUNCTION.\nDATA lv_name TYPE c.\nCALL FUNCTION lv_name EXPORTING 1.\n",
        )
        .expect_err("positional parameters are not allowed");
        assert!(
            errors
                .iter()
                .any(|e| e.message.contains("dynamic CALL FUNCTION must be named")),
            "{errors:?}"
        );
    }

    #[test]
    fn same_function_name_in_two_groups_is_a_translation_error() {
        let mut prog = parse_l1("");
        prog.function_groups = vec![
            FunctionGroup {
                name: "zfga".into(),
                top: Vec::new(),
                functions: parse_l1("FUNCTION zf_dup.\nENDFUNCTION.\n").items,
                ..FunctionGroup::default()
            },
            FunctionGroup {
                name: "zfgb".into(),
                top: Vec::new(),
                functions: parse_l1("FUNCTION zf_dup.\nENDFUNCTION.\n").items,
                ..FunctionGroup::default()
            },
        ];
        let errors = crate::lower::lower_program(&prog)
            .expect_err("a function name must be unique across groups");
        assert!(
            errors.iter().any(|e| e
                .message
                .contains("Function module 'zf_dup' is already defined in function group 'zfga'")),
            "{errors:?}"
        );
    }

    #[test]
    fn value_in_function_header_marks_the_parameter_as_copy() {
        let ir =
            parse("FUNCTION zf IMPORTING VALUE(iv) TYPE i CHANGING cv TYPE i.\nENDFUNCTION.\n");
        let params = &ir.functions[0].params;
        let import = params.iter().find(|p| p.name == "iv").expect("iv");
        assert!(import.value);
        let change = params.iter().find(|p| p.name == "cv").expect("cv");
        assert!(
            !change.value,
            "a parameter without VALUE stays by reference"
        );
    }

    #[test]
    fn value_on_tables_parameter_of_function_is_a_translation_error() {
        let errors =
            parse_in_group("FUNCTION zf TABLES VALUE(t) TYPE STANDARD TABLE OF i.\nENDFUNCTION.\n")
                .expect_err("VALUE on TABLES is not supported yet");
        assert!(
            errors.iter().any(|e| e.message
                == "VALUE is not supported for TABLES parameter 't' of function module 'zf'"),
            "{errors:?}"
        );
    }

    /// Übersetzt eine Funktionsgruppe, deren Baustein `zf` in der FUNCTION-Zeile `head` hat und dessen
    /// Kommentarblock `block` (Zeilen mit `*"`) folgt (FR-028, Stufe 2).
    fn parse_with_block(
        head: &str,
        block: &str,
    ) -> Result<crate::lower::Ir, Vec<crate::lower::CompileError>> {
        parse_in_group(&format!("{head}\n{block}\nENDFUNCTION.\n"))
    }

    #[test]
    fn block_without_mark_for_value_parameter_of_function_line_is_reference() {
        // Altform VALUE(ev_x), der Block nennt ev_x nicht: der Block ist die Quelle, also Referenz (Q3)
        let ir = parse_with_block(
            "FUNCTION zf EXPORTING VALUE(ev_x) TYPE i ev_y TYPE i.",
            "*\"  EXPORTING\n*\"     REFERENCE(EV_Y) TYPE  I",
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        let by_name = |n: &str| {
            ir.functions[0]
                .params
                .iter()
                .find(|p| p.name == n)
                .expect(n)
                .value
        };
        assert!(
            !by_name("ev_x"),
            "VALUE in the FUNCTION line is overridden by the block"
        );
        assert!(!by_name("ev_y"));
        // Ein Block ohne jede Angabe (nur die Zeile `*"  EXPORTING`) ist ebenfalls die Quelle
        let ir = parse_with_block(
            "FUNCTION zf EXPORTING VALUE(ev_x) TYPE i.",
            "*\"  EXPORTING",
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(!ir.functions[0].params[0].value);
    }

    #[test]
    fn no_block_keeps_value_of_function_line() {
        // Ohne Kommentarblock bleibt die Altform maßgeblich (wie vor Stufe 2)
        let ir = parse("FUNCTION zf EXPORTING VALUE(ev_x) TYPE i.\nENDFUNCTION.\n");
        assert!(
            ir.functions[0].params[0].value,
            "VALUE(x) in the FUNCTION line makes a copy"
        );
    }

    #[test]
    fn block_value_mark_without_value_in_function_line_is_copy() {
        // Block nennt VALUE, die Altform nicht: Kopie (der Block ist die Quelle, Q4)
        let ir = parse_with_block(
            "FUNCTION zf EXPORTING ev_x TYPE i.",
            "*\"  EXPORTING\n*\"     VALUE(EV_X) TYPE  I",
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(ir.functions[0].params[0].value);
    }

    #[test]
    fn block_value_mark_makes_the_parameter_a_copy() {
        let ir = parse_with_block(
            "FUNCTION zf EXPORTING ev_x TYPE i.",
            "*\"  EXPORTING\n*\"     VALUE(EV_X) TYPE  I",
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        let p = &ir.functions[0].params[0];
        assert_eq!(p.name, "ev_x");
        assert!(p.value, "VALUE(x) in the block makes a copy");
    }

    #[test]
    fn parameter_without_mark_or_with_reference_mark_stays_reference() {
        let ir = parse_with_block(
            "FUNCTION zf CHANGING cv TYPE i EXPORTING ev_r TYPE i.",
            "*\"  CHANGING\n*\"     REFERENCE(CV) TYPE  I\n*\"  EXPORTING\n*\"     REFERENCE(EV_R) TYPE  I",
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(ir.functions[0].params.iter().all(|p| !p.value));
    }

    #[test]
    fn block_mark_without_mark_for_other_parameter_keeps_that_one_by_reference() {
        let ir = parse_with_block(
            "FUNCTION zf EXPORTING ev_a TYPE i EXPORTING ev_b TYPE i.",
            "*\"  EXPORTING\n*\"     VALUE(EV_A) TYPE  I\n*\"     VALUE(EV_B) TYPE  I",
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(ir.functions[0].params.iter().all(|p| p.value));
        let ir = parse_with_block(
            "FUNCTION zf EXPORTING ev_a TYPE i EXPORTING ev_b TYPE i.",
            "*\"  EXPORTING\n*\"     VALUE(EV_A) TYPE  I",
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        let by_name = |n: &str| {
            ir.functions[0]
                .params
                .iter()
                .find(|p| p.name == n)
                .expect(n)
                .value
        };
        assert!(by_name("ev_a"));
        assert!(
            !by_name("ev_b"),
            "a parameter without a mark stays by reference"
        );
    }

    #[test]
    fn block_value_mark_equal_to_value_in_function_line_is_allowed() {
        let ir = parse_with_block(
            "FUNCTION zf EXPORTING VALUE(ev_x) TYPE i.",
            "*\"  EXPORTING\n*\"     VALUE(EV_X) TYPE  I",
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(ir.functions[0].params[0].value);
    }

    #[test]
    fn block_reference_mark_against_value_in_function_line_is_a_translation_error() {
        let errors = parse_with_block(
            "FUNCTION zf EXPORTING VALUE(ev_x) TYPE i.",
            "*\"  EXPORTING\n*\"     REFERENCE(EV_X) TYPE  I",
        )
        .expect_err("VALUE in the FUNCTION line and REFERENCE in the block contradict");
        assert!(
            errors.iter().any(|e| e.line == 3
                && e.message
                    == "Parameter 'ev_x' of function module 'zf' has VALUE in its FUNCTION line but REFERENCE in its interface comment"),
            "{errors:?}"
        );
    }

    #[test]
    fn block_mark_for_unknown_parameter_is_a_translation_error_with_its_line() {
        let errors = parse_with_block(
            "FUNCTION zf EXPORTING ev_x TYPE i.",
            "*\"  EXPORTING\n*\"     VALUE(EV_X) TYPE  I\n*\"  IMPORTING\n*\"     VALUE(IV_Y) TYPE  I",
        )
        .expect_err("VALUE(iv_y) names no parameter");
        assert!(
            errors.iter().any(|e| e.line == 5
                && e.message
                    == "Interface comment names parameter 'iv_y', but function module 'zf' has no such parameter"),
            "{errors:?}"
        );
    }

    #[test]
    fn block_value_mark_on_tables_parameter_is_a_translation_error() {
        let errors = parse_with_block(
            "FUNCTION zf TABLES t TYPE STANDARD TABLE OF i.",
            "*\"  TABLES\n*\"     VALUE(T) LIKE  I",
        )
        .expect_err("VALUE on TABLES is not supported");
        assert!(
            errors.iter().any(|e| e.message
                == "VALUE is not supported for TABLES parameter 't' of function module 'zf'"),
            "{errors:?}"
        );
    }

    #[test]
    fn block_mark_named_twice_is_a_translation_error() {
        let errors = parse_with_block(
            "FUNCTION zf EXPORTING ev_x TYPE i.",
            "*\"  EXPORTING\n*\"     VALUE(EV_X) TYPE  I\n*\"     REFERENCE(EV_X) TYPE  I",
        )
        .expect_err("a parameter is named once");
        assert!(
            errors.iter().any(|e| e.line == 4
                && e.message
                    == "Parameter 'ev_x' is named twice in the interface comment of function module 'zf'"),
            "{errors:?}"
        );
    }
}
