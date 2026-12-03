//! Parser: Statements, Blöcke, Klassen, Routinen.

use std::collections::BTreeMap;

use tracing::trace;

use super::lexer::{tokenize, Kind, Token};

#[derive(Debug, Clone)]
pub struct Statement {
    pub tokens: Vec<Token>,
    pub line: usize,
}

impl Statement {
    /// Erstes Wort in Großbuchstaben (z.B. `METHODS`, `CLASS-DATA`).
    pub fn keyword(&self) -> String {
        self.tokens
            .first()
            .map(|t| t.text.to_uppercase())
            .unwrap_or_default()
    }

    pub fn has(&self, kw: &str) -> bool {
        self.tokens.iter().any(|t| t.is_word(kw))
    }

    pub fn text(&self) -> String {
        self.tokens
            .iter()
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Namen nach `->` bzw. `=>` (Methodenaufrufe, Attributzugriffe), kleingeschrieben.
    pub fn method_refs(&self) -> Vec<String> {
        self.tokens
            .windows(2)
            .filter(|w| (w[0].is_punct("->") || w[0].is_punct("=>")) && w[1].kind == Kind::Word)
            .map(|w| w[1].text.to_lowercase())
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Clone)]
pub enum Item {
    Statement(Statement),
    /// Block wie IF/ENDIF, LOOP/ENDLOOP; Zwischenschlüsselwörter (ELSE, WHEN, CATCH) bleiben Statements im Body.
    Block {
        head: Statement,
        body: Vec<Item>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Protected,
    Private,
}

#[derive(Debug, Clone)]
pub struct MethodSig {
    pub name: String,
    pub is_class: bool,
    /// (Abschnitt wie IMPORTING, Rohtext der Parameter)
    pub sections: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub enum MemberKind {
    Method(MethodSig),
    Data,
    Types,
    Constants,
    Interfaces,
    Aliases,
    Events,
    Other,
}

#[derive(Debug, Clone)]
pub struct Member {
    pub visibility: Visibility,
    pub kind: MemberKind,
    pub statement: Statement,
}

#[derive(Debug, Clone)]
pub struct Method {
    pub name: String,
    pub head: Statement,
    pub body: Vec<Item>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassKind {
    Definition,
    Implementation,
    Interface,
}

#[derive(Debug, Clone)]
pub struct ClassDef {
    pub name: String,
    pub kind: ClassKind,
    pub head: Statement,
    /// Deklarationen (nur Definition/Interface)
    pub members: Vec<Member>,
    /// Methodenimplementierungen (nur Implementation)
    pub methods: Vec<Method>,
    /// Sonstige Statements im Implementation-Teil
    pub other: Vec<Item>,
}

#[derive(Debug, Clone)]
pub enum TopItem {
    Statement(Statement),
    /// Block auf Programmebene (z.B. SELECT ... ENDSELECT)
    Block {
        head: Statement,
        body: Vec<Item>,
    },
    Class(ClassDef),
    /// FORM, FUNCTION, MODULE oder Ereignisblock (START-OF-SELECTION usw.)
    Routine {
        kind: String,
        name: String,
        head: Statement,
        body: Vec<Item>,
    },
}

#[derive(Debug, Clone, Default)]
pub struct Program {
    pub items: Vec<TopItem>,
    pub errors: Vec<ParseError>,
    /// Funktionsgruppen aus dem Export oder dem Quellverzeichnis (FR-024). Ihre Bausteine stehen nicht in `items`.
    pub function_groups: Vec<FunctionGroup>,
}

/// Funktionsgruppe (FUGR) mit ihrem TOP-Include (gruppenweite Daten, FR-024) und ihren Bausteinen.
#[derive(Debug, Clone, Default)]
pub struct FunctionGroup {
    /// Name der Funktionsgruppe in Kleinschreibung (abapGit-Objektname)
    pub name: String,
    /// Anweisungen des TOP-Includes `L<gruppe>TOP`
    pub top: Vec<TopItem>,
    /// `FUNCTION`-Blöcke der Gruppe in Quellreihenfolge
    pub functions: Vec<TopItem>,
    /// Angaben `VALUE(x)` und `REFERENCE(x)` aus dem Kommentarblock (`*"`) je Baustein, Schlüssel: Name in
    /// Kleinschreibung (FR-028, Stufe 2). Nur Bausteine mit einem Block stehen darin.
    pub interface_marks: BTreeMap<String, Vec<InterfaceMark>>,
}

/// Eine Zeile `VALUE(x)` oder `REFERENCE(x)` im Kommentarblock der Schnittstelle eines Bausteins (FR-028, Stufe 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceMark {
    /// Parametername in Kleinschreibung
    pub name: String,
    /// `true` bei `VALUE(x)`, `false` bei `REFERENCE(x)`
    pub value: bool,
    /// Zeile im Quelltext
    pub line: usize,
}

/// Liest die Angaben `VALUE(x)` und `REFERENCE(x)` aus dem Kommentarblock der `FUNCTION`-Anweisungen eines
/// Quelltexts (FR-028, Stufe 2). Der Block steht direkt nach der Anweisung, die mit `.` endet. Jede Zeile des
/// Blocks beginnt in Spalte 1 mit `*"`. Zeilen ohne `VALUE(` oder `REFERENCE(` (Richtung, Ausnahmen, Rahmen)
/// werden übergangen. Liefert je Baustein mit Block (Kleinschreibung) die Angaben in Zeilenreihenfolge. Bausteine
/// ohne Block fehlen in der Liste.
pub fn interface_marks(src: &str) -> Result<Vec<(String, Vec<InterfaceMark>)>, ParseError> {
    let lines: Vec<&str> = src.lines().collect();
    let mut out = Vec::new();
    for (start, line) in lines.iter().enumerate() {
        let mut words = line.split_whitespace();
        let Some(first) = words.next() else {
            continue;
        };
        if !first.eq_ignore_ascii_case("FUNCTION") {
            continue;
        }
        let Some(name) = words.next() else {
            continue;
        };
        let name = name.trim_end_matches('.').to_lowercase();
        // Ende der Anweisung: die erste Zeile ab hier, deren Code (ohne Kommentar) mit `.` endet
        let Some(end) =
            (start..lines.len()).find(|&i| code_part(lines[i]).trim_end().ends_with('.'))
        else {
            continue;
        };
        let mut marks = Vec::new();
        for (offset, block_line) in lines[end + 1..].iter().enumerate() {
            let Some(text) = block_line.strip_prefix("*\"") else {
                break;
            };
            let line_no = end + 2 + offset;
            let text = text.trim_start();
            let upper = text.to_uppercase();
            let value = if upper.starts_with("VALUE(") {
                true
            } else if upper.starts_with("REFERENCE(") {
                false
            } else {
                continue;
            };
            let open = text.find('(').unwrap_or(0) + 1;
            let Some(close) = text[open..].find(')').map(|p| open + p) else {
                return Err(ParseError {
                    line: line_no,
                    message: format!(
                        "Interface comment of function module '{name}' has no ')' after the parameter name"
                    ),
                });
            };
            let param = text[open..close].trim().to_lowercase();
            if param.is_empty() {
                return Err(ParseError {
                    line: line_no,
                    message: format!(
                        "Interface comment of function module '{name}' has an empty parameter name"
                    ),
                });
            }
            marks.push(InterfaceMark {
                name: param,
                value,
                line: line_no,
            });
        }
        // Nur Bausteine mit einem Block stehen in der Liste: die Zeile direkt nach der Anweisung beginnt mit `*"`.
        // Ein Block ohne Angabe ist ein Eintrag mit leerer Liste. Kein Block ist kein Eintrag (FR-028, Stufe 2).
        if lines
            .get(end + 1)
            .is_some_and(|block_line| block_line.starts_with("*\""))
        {
            out.push((name, marks));
        }
    }
    Ok(out)
}

/// Code einer Quellzeile für die Erkennung des Anweisungsendes (FR-028, F1): ohne Kommentar (`"` bis Zeilenende,
/// außer innerhalb einer Zeichenkette) und ohne Inhalt von Zeichenketten (`'...'`, `` `...` ``), die durch ein
/// leeres Paar ersetzt werden. Eine Zeile mit `*` in Spalte 1 ist ganz Kommentar und liefert leeren Text.
/// Zeichenketten enden mit der Zeile; ein verdoppeltes `'` schließt und öffnet die Zeichenkette erneut.
fn code_part(line: &str) -> String {
    if line.starts_with('*') {
        return String::new();
    }
    let mut out = String::new();
    let mut quote: Option<char> = None;
    for c in line.chars() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                    out.push(q);
                }
            }
            None => match c {
                '"' => break,
                '\'' | '`' => {
                    quote = Some(c);
                    out.push(c);
                }
                _ => out.push(c),
            },
        }
    }
    out
}

struct Cursor {
    stmts: Vec<Statement>,
    pos: usize,
    errors: Vec<ParseError>,
}

impl Cursor {
    fn peek(&self) -> Option<&Statement> {
        self.stmts.get(self.pos)
    }

    fn error(&mut self, line: usize, msg: impl Into<String>) {
        self.errors.push(ParseError {
            line,
            message: msg.into(),
        });
    }
}

fn name_at(s: &Statement, idx: usize) -> String {
    s.tokens
        .get(idx)
        .map(|t| t.text.clone())
        .unwrap_or_default()
}

fn method_name_at(s: &Statement) -> String {
    let Some(name) = s.tokens.get(1) else {
        return String::new();
    };
    if s.tokens.get(2).is_some_and(|token| token.is_punct("~")) {
        if let Some(method) = s.tokens.get(3) {
            return format!("{}~{}", name.text, method.text);
        }
    }
    name.text.clone()
}

/// END-Schlüsselwort, das einen Block schließt (ENDIF, ENDMETHOD, ...). END-OF-SELECTION zählt nicht.
fn is_end(s: &Statement) -> bool {
    let k = s.keyword();
    k.starts_with("END") && !k.starts_with("END-") && k != "END"
}

fn is_event(s: &Statement) -> bool {
    match s.keyword().as_str() {
        "START-OF-SELECTION" | "END-OF-SELECTION" | "INITIALIZATION" | "LOAD-OF-PROGRAM"
        | "TOP-OF-PAGE" | "END-OF-PAGE" => true,
        // GET CURSOR, GET REFERENCE, GET TIME ... sind Anweisungen, GET <knoten> der Ereignisblock
        "GET" => !matches!(
            name_at(s, 1).to_uppercase().as_str(),
            "CURSOR"
                | "REFERENCE"
                | "TIME"
                | "PARAMETER"
                | "BIT"
                | "RUN"
                | "BADI"
                | "PF-STATUS"
                | "LOCALE"
                | "DATASET"
                | "PROPERTY"
        ),
        "AT" => matches!(
            name_at(s, 1).to_uppercase().as_str(),
            "SELECTION-SCREEN" | "LINE-SELECTION" | "USER-COMMAND"
        ),
        _ => false,
    }
}

fn is_top_starter(s: &Statement) -> bool {
    is_event(s)
        || matches!(
            s.keyword().as_str(),
            "CLASS" | "INTERFACE" | "FORM" | "FUNCTION" | "MODULE"
        )
}

fn never(_: &Statement) -> bool {
    false
}

fn is_select_loop(s: &Statement) -> bool {
    if s.has("SINGLE") || s.has("TABLE") {
        return false;
    }

    let has_aggregate = ["AVG", "COUNT", "MAX", "MIN", "SUM"]
        .iter()
        .any(|function| {
            s.tokens
                .iter()
                .position(|token| token.is_word(function))
                .is_some_and(|idx| {
                    s.tokens
                        .get(idx + 1)
                        .is_some_and(|token| token.is_punct("("))
                })
        });
    !(has_aggregate && !s.has("GROUP"))
}

/// Liefert das Schlussschlüsselwort, falls das Statement einen Block eröffnet.
fn block_closer(s: &Statement) -> Option<&'static str> {
    match s.keyword().as_str() {
        "IF" => Some("ENDIF"),
        "LOOP" => Some("ENDLOOP"),
        "DO" => Some("ENDDO"),
        "WHILE" => Some("ENDWHILE"),
        "CASE" => Some("ENDCASE"),
        "TRY" => Some("ENDTRY"),
        "SELECT" if is_select_loop(s) => Some("ENDSELECT"),
        "AT" if matches!(
            name_at(s, 1).to_uppercase().as_str(),
            "NEW" | "END" | "FIRST" | "LAST"
        ) =>
        {
            Some("ENDAT")
        }
        "ON" if name_at(s, 1).eq_ignore_ascii_case("CHANGE") => Some("ENDON"),
        "CATCH" if s.has("SYSTEM-EXCEPTIONS") => Some("ENDCATCH"),
        "CHAIN" => Some("ENDCHAIN"),
        _ => None,
    }
}

/// Teilt Tokens an `.` in Statements; Chaining (`DATA: a, b.`) wird aufgelöst.
fn split_statements(tokens: Vec<Token>) -> Vec<Statement> {
    let mut out = Vec::new();
    let mut cur: Vec<Token> = Vec::new();
    for t in tokens {
        if t.is_punct(".") {
            push_statement(std::mem::take(&mut cur), &mut out);
        } else {
            cur.push(t);
        }
    }
    push_statement(cur, &mut out);
    out
}

fn push_statement(cur: Vec<Token>, out: &mut Vec<Statement>) {
    if cur.is_empty() {
        return;
    }
    if cur.len() > 2 && cur[0].kind == Kind::Word && cur[1].is_punct(":") {
        let kw = cur[0].clone();
        let mut depth = 0i32;
        let mut piece: Vec<Token> = Vec::new();
        for t in &cur[2..] {
            if t.is_punct("(") {
                depth += 1;
            }
            if t.is_punct(")") {
                depth -= 1;
            }
            if depth == 0 && t.is_punct(",") {
                emit_piece(&kw, std::mem::take(&mut piece), out);
            } else {
                piece.push(t.clone());
            }
        }
        emit_piece(&kw, piece, out);
    } else {
        let line = cur[0].line;
        out.push(Statement { tokens: cur, line });
    }
}

fn emit_piece(kw: &Token, piece: Vec<Token>, out: &mut Vec<Statement>) {
    if piece.is_empty() {
        return;
    }
    let line = piece[0].line;
    let mut tokens = vec![kw.clone()];
    tokens.extend(piece);
    out.push(Statement { tokens, line });
}

/// Parst Items bis END-Schlüsselwort, `until` oder EOF.
fn parse_items(c: &mut Cursor, until: &dyn Fn(&Statement) -> bool) -> Vec<Item> {
    let mut items = Vec::new();
    while let Some(s) = c.peek().cloned() {
        if is_end(&s) || until(&s) {
            break;
        }
        c.pos += 1;
        match block_closer(&s) {
            Some(closer) => {
                let body = parse_items(c, &never);
                take_closer(c, closer);
                items.push(Item::Block { head: s, body });
            }
            None => items.push(Item::Statement(s)),
        }
    }
    items
}

/// Konsumiert das erwartete END-Statement und meldet Abweichungen.
fn take_closer(c: &mut Cursor, closer: &str) {
    match c.peek().cloned() {
        Some(e) if e.keyword() == closer => c.pos += 1,
        Some(e) if is_end(&e) => {
            c.error(e.line, format!("expected {closer}, found {}", e.keyword()));
            c.pos += 1;
        }
        Some(e) => c.error(e.line, format!("{closer} missing")),
        None => c.error(0, format!("{closer} missing (end of file)")),
    }
}

fn parse_routine(
    c: &mut Cursor,
    head: Statement,
    closer: Option<&str>,
    until: &dyn Fn(&Statement) -> bool,
) -> TopItem {
    let kind = head.keyword();
    let mut name = name_at(&head, 1);
    if name.is_empty() {
        name = kind.clone();
    }
    let body = parse_items(c, until);
    if let Some(cl) = closer {
        take_closer(c, cl);
    }
    TopItem::Routine {
        kind,
        name,
        head,
        body,
    }
}

fn parse_class(c: &mut Cursor, head: Statement, kind: ClassKind) -> ClassDef {
    let name = name_at(&head, 1);
    let line = head.line;
    let end_kw = if kind == ClassKind::Interface {
        "ENDINTERFACE"
    } else {
        "ENDCLASS"
    };
    let mut def = ClassDef {
        name,
        kind,
        head,
        members: Vec::new(),
        methods: Vec::new(),
        other: Vec::new(),
    };
    let mut vis = Visibility::Public;

    loop {
        let Some(s) = c.peek().cloned() else {
            c.error(line, format!("{end_kw} missing (end of file)"));
            break;
        };
        c.pos += 1;
        if s.keyword() == end_kw {
            break;
        }
        if is_end(&s) {
            c.error(s.line, format!("unexpected {}", s.keyword()));
            continue;
        }
        let kw = s.keyword();

        if kind != ClassKind::Implementation
            && matches!(kw.as_str(), "PUBLIC" | "PROTECTED" | "PRIVATE")
            && s.tokens.len() <= 2
        {
            vis = match kw.as_str() {
                "PUBLIC" => Visibility::Public,
                "PROTECTED" => Visibility::Protected,
                _ => Visibility::Private,
            };
            continue;
        }

        if kind == ClassKind::Implementation {
            if kw == "METHOD" {
                let mname = method_name_at(&s);
                let body = parse_items(c, &never);
                take_closer(c, "ENDMETHOD");
                def.methods.push(Method {
                    name: mname,
                    head: s,
                    body,
                });
            } else {
                def.other.push(Item::Statement(s));
            }
            continue;
        }

        let mkind = classify_member(&s);
        def.members.push(Member {
            visibility: vis,
            kind: mkind,
            statement: s,
        });
    }
    def
}

fn classify_member(s: &Statement) -> MemberKind {
    match s.keyword().as_str() {
        "METHODS" | "CLASS-METHODS" => MemberKind::Method(parse_sig(s)),
        "DATA" | "CLASS-DATA" => MemberKind::Data,
        "TYPES" => MemberKind::Types,
        "CONSTANTS" => MemberKind::Constants,
        "INTERFACES" => MemberKind::Interfaces,
        "ALIASES" => MemberKind::Aliases,
        "EVENTS" | "CLASS-EVENTS" => MemberKind::Events,
        _ => MemberKind::Other,
    }
}

fn parse_sig(s: &Statement) -> MethodSig {
    let is_class = s.keyword().starts_with("CLASS");
    let name = method_name_at(s);
    let mut sections: Vec<(String, String)> = Vec::new();
    for t in s.tokens.iter().skip(2) {
        let up = t.text.to_uppercase();
        let is_section = t.kind == Kind::Word
            && matches!(
                up.as_str(),
                "IMPORTING" | "EXPORTING" | "CHANGING" | "RETURNING" | "RAISING" | "EXCEPTIONS"
            );
        if is_section {
            sections.push((up, String::new()));
        } else if let Some(last) = sections.last_mut() {
            if !last.1.is_empty() {
                last.1.push(' ');
            }
            last.1.push_str(&t.text);
        }
    }
    MethodSig {
        name,
        is_class,
        sections,
    }
}

/// Parst ABAP-Quelltext in eine Struktur aus Klassen, Routinen und Statements.
pub fn parse_l1(src: &str) -> Program {
    let mut c = Cursor {
        stmts: split_statements(tokenize(src)),
        pos: 0,
        errors: Vec::new(),
    };
    for s in c.stmts.iter() {
        trace!("{:?}", s);
    }
    let mut items = Vec::new();

    while let Some(s) = c.peek().cloned() {
        c.pos += 1;
        if is_end(&s) {
            c.error(s.line, format!("unexpected {}", s.keyword()));
            items.push(TopItem::Statement(s));
            continue;
        }
        let kw = s.keyword();
        let deferred = s.has("DEFERRED") || s.has("LOAD");

        let item = match kw.as_str() {
            "CLASS" if s.has("IMPLEMENTATION") => {
                TopItem::Class(parse_class(&mut c, s, ClassKind::Implementation))
            }
            "CLASS" if s.has("DEFINITION") && !deferred => {
                TopItem::Class(parse_class(&mut c, s, ClassKind::Definition))
            }
            "INTERFACE" if !deferred => {
                TopItem::Class(parse_class(&mut c, s, ClassKind::Interface))
            }
            "FORM" => parse_routine(&mut c, s, Some("ENDFORM"), &never),
            "FUNCTION" => parse_routine(&mut c, s, Some("ENDFUNCTION"), &never),
            "MODULE" if s.has("OUTPUT") || s.has("INPUT") => {
                parse_routine(&mut c, s, Some("ENDMODULE"), &never)
            }
            _ if is_event(&s) => parse_routine(&mut c, s, None, &is_top_starter),
            _ => match block_closer(&s) {
                Some(closer) => {
                    let body = parse_items(&mut c, &never);
                    take_closer(&mut c, closer);
                    TopItem::Block { head: s, body }
                }
                None => TopItem::Statement(s),
            },
        };
        items.push(item);
    }

    Program {
        items,
        errors: c.errors,
        function_groups: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::interface_marks;

    #[test]
    fn interface_marks_read_value_and_reference_lines_of_the_block() {
        let src = "FUNCTION ZF_ADD .\n*\"-----\n*\"*\"Local Interface:\n*\"  IMPORTING\n*\"     VALUE(IV_A) TYPE  I\n*\"  EXPORTING\n*\"     REFERENCE(EV_SUM) TYPE  I\n*\"  EXCEPTIONS\n*\"      NOT_FOUND\n*\"-----\n\nENDFUNCTION.\n";
        let marks = interface_marks(src).expect("well formed");
        assert_eq!(marks.len(), 1);
        let (name, lines) = &marks[0];
        assert_eq!(name, "zf_add");
        let got: Vec<(&str, bool, usize)> = lines
            .iter()
            .map(|m| (m.name.as_str(), m.value, m.line))
            .collect();
        assert_eq!(got, vec![("iv_a", true, 5), ("ev_sum", false, 7)]);
    }

    #[test]
    fn interface_marks_need_the_block_directly_after_the_statement() {
        let src = "FUNCTION zf .\n  DATA x TYPE i.\n*\"  IMPORTING\n*\"     VALUE(IV_A) TYPE  I\nENDFUNCTION.\n";
        let marks = interface_marks(src).expect("well formed");
        assert!(
            marks.is_empty(),
            "no block directly after the statement: {marks:?}"
        );
    }

    #[test]
    fn interface_block_without_marks_is_an_entry_with_no_marks() {
        // Ein Block ohne VALUE/REFERENCE-Zeilen ist ein Block (FR-028, Stufe 2): der Eintrag hat keine Angaben
        let src = "FUNCTION zf EXPORTING ev_x TYPE i.\n*\"  EXPORTING\nENDFUNCTION.\n";
        let marks = interface_marks(src).expect("well formed");
        assert_eq!(marks, vec![("zf".to_string(), Vec::new())]);
    }

    #[test]
    fn interface_statement_over_several_lines_ends_at_its_period() {
        let src =
            "FUNCTION zf\n  IMPORTING iv TYPE i.\n*\"     VALUE(IV) TYPE  I\n\nENDFUNCTION.\n";
        let marks = interface_marks(src).expect("well formed");
        assert_eq!(marks[0].1.len(), 1);
        assert_eq!(marks[0].1[0].line, 3);
        assert!(marks[0].1[0].value);
    }

    #[test]
    fn interface_mark_without_closing_parenthesis_is_an_error_with_its_line() {
        let src = "FUNCTION zf .\n*\"  IMPORTING\n*\"     VALUE(IV_A TYPE  I\n";
        let error = interface_marks(src).expect_err("missing ')' is an error");
        assert_eq!(error.line, 3);
        assert!(error.message.contains("no ')'"), "{}", error.message);
    }

    #[test]
    fn interface_mark_with_empty_name_is_an_error() {
        let src = "FUNCTION zf .\n*\"     VALUE() TYPE  I\n";
        let error = interface_marks(src).expect_err("empty name is an error");
        assert_eq!(error.line, 2);
        assert!(
            error.message.contains("empty parameter name"),
            "{}",
            error.message
        );
    }

    #[test]
    fn interface_marks_block_after_statement_with_trailing_comment() {
        // Kommentar nach dem Punkt der FUNCTION-Anweisung darf den Block nicht verdecken (FR-028, F1)
        let src = "FUNCTION zf EXPORTING EA TYPE i EB TYPE i EXCEPTIONS KLEIN. \"x\n*\"  EXPORTING\n*\"     VALUE(EA) TYPE  I\n*\"     REFERENCE(EB) TYPE  I\n\nENDFUNCTION.\n";
        let marks = interface_marks(src).expect("well formed");
        assert_eq!(marks.len(), 1);
        let got: Vec<(&str, bool, usize)> = marks[0]
            .1
            .iter()
            .map(|m| (m.name.as_str(), m.value, m.line))
            .collect();
        assert_eq!(got, vec![("ea", true, 3), ("eb", false, 4)]);
    }

    #[test]
    fn interface_marks_comment_with_period_does_not_end_the_statement() {
        // Ein Punkt im Kommentar ist kein Ende der Anweisung
        let src = "FUNCTION zf EXPORTING EA TYPE i \"Wert.\n  EB TYPE i.\n*\"     VALUE(EA) TYPE  I\n\nENDFUNCTION.\n";
        let marks = interface_marks(src).expect("well formed");
        let got: Vec<(&str, bool, usize)> = marks[0]
            .1
            .iter()
            .map(|m| (m.name.as_str(), m.value, m.line))
            .collect();
        assert_eq!(got, vec![("ea", true, 3)]);
    }

    #[test]
    fn interface_marks_quote_and_period_inside_string_do_not_end_or_comment() {
        // Das `"` in der Zeichenkette startet keinen Kommentar, der Punkt darin endet die Anweisung nicht
        let src = "FUNCTION zf IMPORTING IV TYPE c DEFAULT 'x. \"y'\n  EXPORTING EA TYPE i.\n*\"     VALUE(EA) TYPE  I\n\nENDFUNCTION.\n";
        let marks = interface_marks(src).expect("well formed");
        let got: Vec<(&str, bool, usize)> = marks[0]
            .1
            .iter()
            .map(|m| (m.name.as_str(), m.value, m.line))
            .collect();
        assert_eq!(got, vec![("ea", true, 3)]);
    }

    #[test]
    fn interface_marks_trailing_spaces_after_the_period_are_allowed() {
        let src = "FUNCTION zf EXPORTING EA TYPE i.   \n*\"     VALUE(EA) TYPE  I\n";
        let marks = interface_marks(src).expect("well formed");
        assert_eq!(marks[0].1.len(), 1);
        assert_eq!(marks[0].1[0].line, 2);
    }

    #[test]
    fn interface_marks_full_line_comment_with_period_does_not_end_the_statement() {
        // Kommentarzeile in Spalte 1 mit Punkt ist keine Anweisungsende
        let src = "FUNCTION zf\n* Hinweis.\n  EXPORTING EA TYPE i.\n*\"     VALUE(EA) TYPE  I\n";
        let marks = interface_marks(src).expect("well formed");
        assert_eq!(marks[0].1.len(), 1);
        assert_eq!(marks[0].1[0].line, 4);
    }
}
