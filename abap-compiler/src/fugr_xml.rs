//! Schnittstelle der Funktionsbausteine aus der abapGit-Datei `<gruppe>.fugr.xml` (FR-026, Stufe 1).
//!
//! Der Abschnitt `FUNCTIONS` der Datei nennt die Parameter und Ausnahmen je Baustein. Der Quelltext des Bausteins
//! (`<gruppe>.fugr.<baustein>.abap`) hat dann nur `FUNCTION name .` und den Rumpf. Die Schnittstelle wird als
//! Kopfzeile erzeugt und durch denselben Pfad übersetzt wie eine FUNCTION-Zeile (`parse_function_header`), damit es
//! nur eine Typlogik gibt. Die Regeln je Baustein (a bis e) stehen in `apply_interfaces`.
//!
//! Der Leser kennt nur, was abapGit und `fugrgen` schreiben: Elemente, Text, Entities, Kommentare und Processing
//! Instructions. Ein BOM wird toleriert. Ein Fehler im XML ist eine Meldung mit Dateiname und Zeile.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;

use crate::inspect::abap::{parse_l1, FunctionGroup, Statement, TopItem};

/// Fehler beim Lesen des XML: Zeile (ab 1) und englische Meldung.
#[derive(Debug, Clone, PartialEq)]
pub struct XmlError {
    pub line: usize,
    pub message: String,
}

/// Ein XML-Element mit seinem Text (ohne umgebenden Leerraum) und seinen Kindern. Der Name ist ohne Präfix
/// (`asx:abap` wird `abap`).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Element {
    pub name: String,
    pub line: usize,
    pub text: String,
    pub children: Vec<Element>,
}

impl Element {
    /// Erstes Kind mit diesem Namen.
    fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == name)
    }
}

/// Liest ein XML-Dokument. Ein BOM am Anfang wird übersprungen. Kommentare und Processing Instructions werden
/// übergangen, Attribute gelesen, aber nicht ausgewertet.
pub fn parse_xml(src: &str) -> Result<Element, XmlError> {
    let start = if src.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let mut parser = Parser {
        src,
        pos: start,
        line_starts: line_starts(src),
    };
    parser.skip_misc()?;
    if parser.pos >= src.len() {
        return Err(parser.error(parser.pos, "No XML element found"));
    }
    let root = parser.element()?;
    parser.skip_misc()?;
    if parser.pos < src.len() {
        return Err(parser.error(parser.pos, "Unexpected content after the root element"));
    }
    Ok(root)
}

/// Anfangsbyte jeder Zeile.
fn line_starts(src: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(src.match_indices('\n').map(|(i, _)| i + 1));
    starts
}

/// Lokaler Name eines Elements: der Teil nach dem letzten `:`.
fn local_name(raw: &str) -> String {
    raw.rsplit(':').next().unwrap_or(raw).to_string()
}

/// Zeichen einer Zeichenreferenz `#n` oder `#xh` (ohne `&` und `;`). `None`, wenn sie ungültig ist.
fn char_reference(entity: &str) -> Option<char> {
    let num = entity.strip_prefix('#')?;
    let code = match num.strip_prefix('x') {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => num.parse::<u32>().ok()?,
    };
    char::from_u32(code)
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
    line_starts: Vec<usize>,
}

impl<'a> Parser<'a> {
    /// Zeile (ab 1) zu einer Byteposition.
    fn line_of(&self, pos: usize) -> usize {
        self.line_starts.partition_point(|&start| start <= pos)
    }

    fn error(&self, pos: usize, message: impl Into<String>) -> XmlError {
        XmlError {
            line: self.line_of(pos),
            message: message.into(),
        }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn byte_at(&self, pos: usize) -> Option<u8> {
        self.src.as_bytes().get(pos).copied()
    }

    fn skip_space(&mut self) {
        while self
            .byte_at(self.pos)
            .is_some_and(|b| b.is_ascii_whitespace())
        {
            self.pos += 1;
        }
    }

    /// Überspringt Leerraum, Processing Instructions und Kommentare vor und nach dem Wurzelelement.
    fn skip_misc(&mut self) -> Result<(), XmlError> {
        loop {
            self.skip_space();
            if self.rest().starts_with("<?") {
                self.skip_past("?>", "Unterminated processing instruction")?;
            } else if self.rest().starts_with("<!--") {
                self.skip_comment()?;
            } else if self.rest().starts_with("<!") {
                return Err(self.error(self.pos, "Markup '<!' (DOCTYPE, CDATA) is not supported"));
            } else {
                return Ok(());
            }
        }
    }

    /// Springt hinter `end`. Fehlt es, ist es der Fehler `what`.
    fn skip_past(&mut self, end: &str, what: &str) -> Result<(), XmlError> {
        match self.rest().find(end) {
            Some(i) => {
                self.pos += i + end.len();
                Ok(())
            }
            None => Err(self.error(self.pos, what)),
        }
    }

    /// Kommentar `<!-- ... -->`. Die Öffnung wird vor der Suche übersprungen, damit `<!-->` nicht schließt.
    fn skip_comment(&mut self) -> Result<(), XmlError> {
        self.pos += "<!--".len();
        self.skip_past("-->", "Unterminated comment")
    }

    /// Name eines Elements oder Attributs: bis Leerraum, `/`, `>`, `=` oder `<`.
    fn name(&mut self) -> &'a str {
        let start = self.pos;
        while let Some(b) = self.byte_at(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'>' | b'=' | b'<') {
                break;
            }
            self.pos += 1;
        }
        &self.src[start..self.pos]
    }

    /// Ein Attribut `name="wert"` (oder mit Hochkomma). Der Wert wird übersprungen.
    fn attribute(&mut self) -> Result<(), XmlError> {
        let start = self.pos;
        let name = self.name();
        if name.is_empty() {
            return Err(self.error(start, "Unexpected character in a tag"));
        }
        self.skip_space();
        if self.byte_at(self.pos) != Some(b'=') {
            return Err(self.error(start, format!("Attribute '{name}' has no value")));
        }
        self.pos += 1;
        self.skip_space();
        let quote = match self.byte_at(self.pos) {
            Some(q) if q == b'"' || q == b'\'' => q,
            _ => {
                return Err(self.error(start, format!("Value of attribute '{name}' is not quoted")))
            }
        };
        self.pos += 1;
        match self.rest().find(quote as char) {
            Some(i) => {
                self.pos += i + 1;
                Ok(())
            }
            None => Err(self.error(start, format!("Value of attribute '{name}' is not closed"))),
        }
    }

    /// Ein Element mit Kindern, Text oder beidem. Der Text wird ohne Leerraum am Rand gespeichert.
    fn element(&mut self) -> Result<Element, XmlError> {
        let start = self.pos;
        if self.byte_at(self.pos) != Some(b'<') {
            return Err(self.error(start, "Element expected"));
        }
        self.pos += 1;
        let raw = self.name();
        if raw.is_empty() {
            return Err(self.error(start, "Element name expected after '<'"));
        }
        let line = self.line_of(start);
        let mut element = Element {
            name: local_name(raw),
            line,
            ..Element::default()
        };
        loop {
            self.skip_space();
            match self.byte_at(self.pos) {
                Some(b'/') if self.rest().starts_with("/>") => {
                    self.pos += 2;
                    return Ok(element);
                }
                Some(b'>') => {
                    self.pos += 1;
                    break;
                }
                Some(_) => self.attribute()?,
                None => return Err(self.error(start, format!("Tag '{raw}' is not closed"))),
            }
        }
        let mut text = String::new();
        loop {
            let rest = self.rest();
            if rest.is_empty() {
                return Err(self.error(start, format!("Element '{raw}' is not closed")));
            }
            if rest.starts_with("</") {
                let close_at = self.pos;
                self.pos += 2;
                let close = self.name();
                self.skip_space();
                if self.byte_at(self.pos) != Some(b'>') {
                    return Err(
                        self.error(close_at, format!("Closing tag '{close}' is not terminated"))
                    );
                }
                self.pos += 1;
                if close != raw {
                    return Err(self.error(
                        close_at,
                        format!(
                            "Closing tag '{close}' does not match '{raw}' opened in line {line}"
                        ),
                    ));
                }
                break;
            } else if rest.starts_with("<!--") {
                self.skip_comment()?;
            } else if rest.starts_with("<?") {
                self.skip_past("?>", "Unterminated processing instruction")?;
            } else if rest.starts_with("<!") {
                return Err(self.error(self.pos, "Markup '<!' (DOCTYPE, CDATA) is not supported"));
            } else if rest.starts_with('<') {
                element.children.push(self.element()?);
            } else {
                let end = rest.find('<').unwrap_or(rest.len());
                text.push_str(&self.decode(&rest[..end], self.pos)?);
                self.pos += end;
            }
        }
        element.text = text.trim().to_string();
        Ok(element)
    }

    /// Ersetzt die Entities `&amp; &lt; &gt; &quot; &apos;` und Zeichenreferenzen `&#n;` / `&#xh;`. `base` ist
    /// die Byteposition von `raw` im Dokument, für die Zeile der Meldung.
    fn decode(&self, raw: &str, base: usize) -> Result<String, XmlError> {
        let mut out = String::with_capacity(raw.len());
        let mut offset = 0;
        while let Some(i) = raw[offset..].find('&') {
            let amp = offset + i;
            out.push_str(&raw[offset..amp]);
            let after = &raw[amp + 1..];
            let Some(semi) = after.find(';') else {
                return Err(self.error(base + amp, "Entity reference is not terminated"));
            };
            let entity = &after[..semi];
            let ch = match entity {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => match char_reference(entity) {
                    Some(c) => c,
                    None if entity.starts_with('#') => {
                        return Err(self.error(
                            base + amp,
                            format!("Invalid character reference '&{entity};'"),
                        ))
                    }
                    None => {
                        return Err(self.error(base + amp, format!("Unknown entity '&{entity};'")))
                    }
                },
            };
            out.push(ch);
            offset = amp + 1 + semi + 1;
        }
        out.push_str(&raw[offset..]);
        Ok(out)
    }
}

/// Parameterart einer Schnittstelle, wie sie die XML gliedert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    Importing,
    Exporting,
    Changing,
    /// `TABLES` (FR-021 Stufe 2): interne Tabelle, Typ aus `DBSTRUCT` oder `TYP` (FR-026, Regel 4 aufgehoben).
    Tables,
}

impl ParamKind {
    /// Schlüsselwort in der Kopfzeile.
    fn keyword(self) -> &'static str {
        match self {
            ParamKind::Importing => "IMPORTING",
            ParamKind::Exporting => "EXPORTING",
            ParamKind::Changing => "CHANGING",
            ParamKind::Tables => "TABLES",
        }
    }
}

/// Ein Parameter aus `IMPORT/RSIMP`, `EXPORT/RSEXP`, `CHANGING/RSCHA` oder `TABLES/RSTBL`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlParam {
    pub kind: ParamKind,
    pub name: String,
    /// DDIC-Typ (`TYP`). Bei `TABLES` leer, wenn `DBSTRUCT` gesetzt ist.
    pub typ: String,
    pub optional: bool,
    /// `DEFAULT` als ABAP-Literal, so wie es im Element steht (FR-029, F7). Leer, wenn keins angegeben ist. Namen und
    /// Konstanten werden beim Lesen abgelehnt.
    pub default: String,
    /// DDIC-Struktur der Tabelle (`DBSTRUCT`, nur bei `TABLES`). Bei `TABLES` ist genau eines von `DBSTRUCT` und `TYP`
    /// gesetzt (FR-027 nicht betroffen; FR-021 Stufe 2, Festlegung 1).
    pub dbstruct: String,
    /// Zeile des Elements in der XML.
    pub line: usize,
}

/// Ein Baustein aus dem Abschnitt `FUNCTIONS` der Gruppen-XML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlFunction {
    /// Name wie in der XML (`FUNCNAME`).
    pub name: String,
    /// Zeile des `item`-Elements in der XML.
    pub line: usize,
    /// Parameter in Dokumentreihenfolge.
    pub params: Vec<XmlParam>,
    /// Ausnahmen in Dokumentreihenfolge.
    pub exceptions: Vec<String>,
}

/// Meldung mit Dateiname und Zeile.
fn at(file: &str, line: usize, message: impl Display) -> String {
    format!("{file}:{line}: {message}")
}

/// Liest die Bausteine aus dem Abschnitt `FUNCTIONS`. Fehlt der Abschnitt, ist das Ergebnis leer (gültig, eine
/// Include-Liste ohne Bausteine). `file` steht in den Meldungen.
pub fn read_functions(file: &str, src: &str) -> Result<Vec<XmlFunction>, String> {
    let root = parse_xml(src).map_err(|e| at(file, e.line, e.message))?;
    let functions = root
        .child("abap")
        .and_then(|abap| abap.child("values"))
        .and_then(|values| values.child("FUNCTIONS"));
    let Some(functions) = functions else {
        return Ok(Vec::new());
    };
    functions
        .children
        .iter()
        .filter(|c| c.name == "item")
        .map(|item| read_function(file, item))
        .collect()
}

fn read_function(file: &str, item: &Element) -> Result<XmlFunction, String> {
    let name_el = item
        .child("FUNCNAME")
        .ok_or_else(|| at(file, item.line, "Function module without FUNCNAME"))?;
    let mut function = XmlFunction {
        name: checked_name(file, name_el, "function module name")?,
        line: item.line,
        params: Vec::new(),
        exceptions: Vec::new(),
    };
    for section in &item.children {
        let (kind, rs_name) = match section.name.as_str() {
            "IMPORT" => (ParamKind::Importing, "RSIMP"),
            "EXPORT" => (ParamKind::Exporting, "RSEXP"),
            "CHANGING" => (ParamKind::Changing, "RSCHA"),
            "TABLES" => (ParamKind::Tables, "RSTBL"),
            "EXCEPTION" => {
                for exc in section
                    .children
                    .iter()
                    .filter(|c| c.name == "RSEXC")
                    .flat_map(|rsexc| rsexc.children.iter())
                    .filter(|c| c.name == "EXCEPTION")
                {
                    function
                        .exceptions
                        .push(checked_name(file, exc, "exception name")?);
                }
                continue;
            }
            // Kurztexte und andere Elemente des Bausteins gehören nicht zur Schnittstelle
            _ => continue,
        };
        for el in section.children.iter().filter(|c| c.name == rs_name) {
            function.params.push(read_param(file, el, kind)?);
        }
    }
    Ok(function)
}

fn read_param(file: &str, el: &Element, kind: ParamKind) -> Result<XmlParam, String> {
    let name_el = el
        .child("PARAMETER")
        .ok_or_else(|| at(file, el.line, "Parameter without PARAMETER name"))?;
    let name = checked_name(file, name_el, "parameter name")?;
    // DEFAULT (FR-029, F7): der Text ist ein ABAP-Literal, nach der XML-Dekodierung (`&apos;` ist `'`). Ein Name oder
    // eine Konstante wird hier abgelehnt. Ob DEFAULT zu Parameter, Richtung und Typ passt, prüft der Kopfparser.
    let default = el
        .child("DEFAULT")
        .map(|d| d.text.clone())
        .unwrap_or_default();
    if !default.is_empty() && !is_literal_text(&default) {
        return Err(at(
            file,
            el.line,
            format!(
                "DEFAULT of parameter '{name}' is '{default}': constants and names are not supported yet"
            ),
        ));
    }
    let optional = match el.child("OPTIONAL").map(|o| o.text.as_str()) {
        None | Some("") => false,
        Some("X") => true,
        Some(other) => {
            return Err(at(
                file,
                el.line,
                format!("OPTIONAL of parameter '{name}' must be X or empty, not '{other}'"),
            ))
        }
    };
    // OPTIONAL gilt für IMPORTING, EXPORTING und CHANGING (FR-027, Festlegung 1). Bei EXPORTING ist es ohne
    // Wirkung, weil Ausgabeparameter immer optional sind.
    let typ = match el.child("TYP") {
        Some(t) => checked_name(file, t, "type name")?,
        None if kind == ParamKind::Tables => String::new(),
        None => return Err(at(file, el.line, format!("Parameter '{name}' has no TYP"))),
    };
    let dbstruct = match el.child("DBSTRUCT") {
        Some(d) => checked_name(file, d, "DBSTRUCT name")?,
        None => String::new(),
    };
    // TABLES braucht genau einen Typ: DBSTRUCT (Zeilentyp, Standardtabelle) oder TYP (Tabellentyp). Festlegung
    // FR-021 Stufe 2, Festlegung 1. Die Angabe ohne beides lässt sich nicht übersetzen.
    if kind == ParamKind::Tables {
        match (typ.is_empty(), dbstruct.is_empty()) {
            (true, true) => {
                return Err(at(
                    file,
                    el.line,
                    format!("TABLES parameter '{name}' has neither DBSTRUCT nor TYP"),
                ))
            }
            (false, false) => {
                return Err(at(
                    file,
                    el.line,
                    format!("TABLES parameter '{name}' has both DBSTRUCT and TYP"),
                ))
            }
            _ => {}
        }
    }
    Ok(XmlParam {
        kind,
        name,
        typ,
        optional,
        default,
        dbstruct,
        line: el.line,
    })
}

/// Ein Zeichenliteral `'...'` oder eine Ganzzahl in Ziffern (FR-029, F7). Andere Texte sind Namen oder Konstanten.
fn is_literal_text(text: &str) -> bool {
    (text.len() >= 2 && text.starts_with('\'') && text.ends_with('\''))
        || text.chars().all(|c| c.is_ascii_digit())
}

/// Namen bestehen aus Buchstaben, Ziffern, `_` und `/` (Annahme A3 in FR-026). Andere Zeichen würden die erzeugte
/// Kopfzeile anders zerlegen.
fn checked_name(file: &str, el: &Element, what: &str) -> Result<String, String> {
    let valid = !el.text.is_empty()
        && el
            .text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '/');
    if valid {
        Ok(el.text.clone())
    } else {
        Err(at(file, el.line, format!("Invalid {what} '{}'", el.text)))
    }
}

/// Kopfzeile eines Bausteins aus der Schnittstelle, ohne `ENDFUNCTION`: `FUNCTION name IMPORTING ... EXCEPTIONS ... .`
/// Die Reihenfolge der Parameter bleibt wie in der XML. Jeder Parameter bekommt sein Schlüsselwort, so wie der
/// Kopfparser es erwartet. Ein `TABLES`-Parameter mit `DBSTRUCT` wird als `TYPE STANDARD TABLE OF <struktur>` geschrieben,
/// mit `TYP` als `TYPE <tabellentyp>` (FR-021 Stufe 2). Beide gehen durch die Typauflösung von `FUNCTION`.
pub fn header_text(function: &XmlFunction) -> String {
    let mut out = format!("FUNCTION {}", function.name);
    for p in &function.params {
        let typ = if p.dbstruct.is_empty() {
            p.typ.clone()
        } else {
            format!("STANDARD TABLE OF {}", p.dbstruct)
        };
        out += &format!(" {} {} TYPE {}", p.kind.keyword(), p.name, typ);
        if p.optional {
            out += " OPTIONAL";
        }
        if !p.default.is_empty() {
            out += &format!(" DEFAULT {}", p.default);
        }
    }
    if !function.exceptions.is_empty() {
        out += &format!(" EXCEPTIONS {}", function.exceptions.join(" "));
    }
    out.push('.');
    out
}

/// Gruppe einer Datei `<gruppe>.fugr.xml` (Name klein, `#ns#` wird `/ns/`, wie bei den `.abap`-Dateien). `None` für
/// alle anderen Dateien. `file` ist der Dateiname ohne Verzeichnis.
fn group_of(file: &str) -> Option<String> {
    let parts: Vec<&str> = file.rsplit('/').next().unwrap_or(file).split('.').collect();
    if parts.len() != 3
        || !parts[1].eq_ignore_ascii_case("fugr")
        || !parts[2].eq_ignore_ascii_case("xml")
    {
        return None;
    }
    Some(parts[0].replace('#', "/").to_lowercase())
}

/// Name eines Bausteins einer `FUNCTION`-Zeile in Großbuchstaben. `None` für andere Elemente der Gruppe.
fn function_head(item: &TopItem) -> Option<&Statement> {
    match item {
        TopItem::Routine { kind, head, .. } if kind == "FUNCTION" => Some(head),
        _ => None,
    }
}

fn function_key(head: &Statement) -> String {
    head.tokens
        .get(1)
        .map(|t| t.text.to_uppercase())
        .unwrap_or_default()
}

/// Wendet die Schnittstellen aus den Gruppen-XML auf die Funktionsgruppen an (FR-026, Regeln a bis e).
///
/// `xml_files` sind `(Dateiname oder Pfad, Inhalt)`. Andere Dateien werden übergangen. Je Baustein gilt:
/// a) Kopfzeile ohne Parameter und XML-Eintrag: die Kopfzeile wird aus der XML erzeugt.
/// b) Kopfzeile mit Parametern, kein XML-Eintrag: unverändert (Altform).
/// c) Kopfzeile mit Parametern und XML-Eintrag: Fehler, beide Quellen gelten nie gleichzeitig.
/// d) Weder noch: unverändert, leere Schnittstelle.
/// e) XML-Eintrag ohne Quelldatei des Bausteins: Fehler.
/// `TABLES`-Parameter werden wie die übrigen Parameter übernommen (FR-021 Stufe 2). Eine Gruppe darf nur eine XML-Datei haben.
pub fn apply_interfaces(
    groups: &mut [FunctionGroup],
    xml_files: &[(String, String)],
) -> Result<(), String> {
    let mut by_group: BTreeMap<String, (String, Vec<XmlFunction>)> = BTreeMap::new();
    for (file, src) in xml_files {
        let Some(group) = group_of(file) else {
            continue;
        };
        if let Some((first, _)) = by_group.get(&group) {
            return Err(format!(
                "{file}: function group '{group}' has more than one .fugr.xml file (also {first})"
            ));
        }
        let functions = read_functions(file, src)?;
        by_group.insert(group, (file.clone(), functions));
    }
    for (group_name, (file, functions)) in &by_group {
        if functions.is_empty() {
            continue;
        }
        let Some(group) = groups.iter_mut().find(|g| g.name == *group_name) else {
            let first = &functions[0];
            return Err(at(
                file,
                first.line,
                format!(
                    "Function module '{}' is listed in the XML, but function group '{group_name}' has no source files",
                    first.name
                ),
            ));
        };
        apply_group(group, file, functions)?;
    }
    Ok(())
}

/// Regeln a bis e für eine Gruppe mit ihrer XML-Datei.
fn apply_group(
    group: &mut FunctionGroup,
    file: &str,
    functions: &[XmlFunction],
) -> Result<(), String> {
    // Quellen je Baustein (Großbuchstaben) und ihre Position in `group.functions`
    let mut sources: BTreeMap<String, usize> = BTreeMap::new();
    for (index, item) in group.functions.iter().enumerate() {
        if let Some(head) = function_head(item) {
            sources.entry(function_key(head)).or_insert(index);
        }
    }
    let mut listed = BTreeSet::new();
    let mut replacements: Vec<(usize, Statement)> = Vec::new();
    for function in functions {
        let key = function.name.to_uppercase();
        if !listed.insert(key.clone()) {
            return Err(at(
                file,
                function.line,
                format!("Function module '{}' is listed twice", function.name),
            ));
        }
        let Some(&index) = sources.get(&key) else {
            return Err(at(
                file,
                function.line,
                format!(
                    "Function module '{}' is in the XML, but function group '{}' has no source for it",
                    function.name, group.name
                ),
            ));
        };
        let Some(head) = function_head(&group.functions[index]) else {
            continue;
        };
        if head.tokens.len() > 2 {
            return Err(at(
                file,
                function.line,
                format!(
                    "Function module '{}' has parameters in its FUNCTION line and an interface in the XML; keep only one of them",
                    function.name
                ),
            ));
        }
        // Die Kopfzeile geht durch denselben Pfad wie eine FUNCTION-Zeile. Der Rumpf bleibt unberührt.
        let text = format!("{}\nENDFUNCTION.\n", header_text(function));
        let Some(mut new_head) = parse_l1(&text)
            .items
            .into_iter()
            .find_map(|item| match item {
                TopItem::Routine { head, .. } => Some(head),
                _ => None,
            })
        else {
            return Err(at(
                file,
                function.line,
                format!(
                    "Interface of function module '{}' is not a valid FUNCTION header",
                    function.name
                ),
            ));
        };
        // Meldungen der Übersetzung zeigen auf die FUNCTION-Zeile im Quelltext des Bausteins
        new_head.line = head.line;
        for token in &mut new_head.tokens {
            token.line = head.line;
        }
        replacements.push((index, new_head));
    }
    for (index, new_head) in replacements {
        if let TopItem::Routine { head, .. } = &mut group.functions[index] {
            *head = new_head;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::CompileError;
    use crate::lower::{FuncKw, Ir};

    /// Die Datei, die `fugrgen` für das Beispiel schreibt (ohne BOM, gekürzt auf den Abschnitt FUNCTIONS).
    const GOLDEN: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<abapGit version="v1.0.0" serializer="LCL_OBJECT_FUGR" serializer_version="v1.0.0">
 <asx:abap xmlns:asx="http://www.sap.com/abapxml" version="1.0">
  <asx:values>
   <AREAT>Versandhilfen</AREAT>
   <INCLUDES>
    <SOBJ_NAME>LZFGTOP</SOBJ_NAME>
    <SOBJ_NAME>SAPLZFG</SOBJ_NAME>
   </INCLUDES>
   <FUNCTIONS>
    <item>
     <FUNCNAME>ZF_ADD</FUNCNAME>
     <IMPORT>
      <RSIMP>
       <PARAMETER>IV_A</PARAMETER>
       <TYP>I</TYP>
      </RSIMP>
      <RSIMP>
       <PARAMETER>IV_B</PARAMETER>
       <OPTIONAL>X</OPTIONAL>
       <TYP>I</TYP>
      </RSIMP>
     </IMPORT>
     <EXPORT>
      <RSEXP>
       <PARAMETER>EV_SUM</PARAMETER>
       <TYP>I</TYP>
      </RSEXP>
     </EXPORT>
     <CHANGING>
      <RSCHA>
       <PARAMETER>CV_X</PARAMETER>
       <TYP>I</TYP>
      </RSCHA>
     </CHANGING>
     <EXCEPTION>
      <RSEXC>
       <EXCEPTION>NOT_FOUND</EXCEPTION>
      </RSEXC>
     </EXCEPTION>
    </item>
    <item>
     <FUNCNAME>ZF_INC</FUNCNAME>
     <CHANGING>
      <RSCHA>
       <PARAMETER>CV_N</PARAMETER>
       <TYP>I</TYP>
      </RSCHA>
     </CHANGING>
    </item>
   </FUNCTIONS>
  </asx:values>
 </asx:abap>
</abapGit>
"#;

    /// Datei mit einem Baustein `name` und dem übergebenen Inhalt von `item`.
    fn xml_with_item(name: &str, item_body: &str) -> String {
        format!(
            "<abapGit><asx:abap><asx:values><FUNCTIONS><item><FUNCNAME>{name}</FUNCNAME>{item_body}</item></FUNCTIONS></asx:values></asx:abap></abapGit>"
        )
    }

    fn group(name: &str, sources: &[&str]) -> FunctionGroup {
        FunctionGroup {
            name: name.into(),
            top: Vec::new(),
            functions: sources.iter().flat_map(|s| parse_l1(s).items).collect(),
            ..FunctionGroup::default()
        }
    }

    /// Übersetzt die Gruppen wie ein Programm mit Funktionsgruppen (ohne Hauptprogramm).
    fn lower(groups: Vec<FunctionGroup>) -> Result<Ir, Vec<CompileError>> {
        let mut prog = parse_l1("");
        prog.function_groups = groups;
        crate::lower::lower_program(&prog)
    }

    /// Wendet `(Dateiname, Inhalt)`-Paare an. Der Inhalt darf `&str` oder `&String` sein.
    fn apply<S: AsRef<str>>(
        groups: &mut [FunctionGroup],
        files: &[(&str, S)],
    ) -> Result<(), String> {
        let files: Vec<(String, String)> = files
            .iter()
            .map(|(f, s)| (f.to_string(), s.as_ref().to_string()))
            .collect();
        apply_interfaces(groups, &files)
    }

    // Leser

    #[test]
    fn entities_are_decoded_in_text() {
        let root = parse_xml("<a>&lt;&amp;&gt;&quot;&apos;&#65;&#x42;</a>").expect("parses");
        assert_eq!(root.text, "<&>\"'AB");
    }

    #[test]
    fn byte_order_mark_is_skipped_with_and_without_bom() {
        for src in ["\u{feff}<a>x</a>", "<a>x</a>"] {
            let root = parse_xml(src).expect("parses");
            assert_eq!(root.name, "a");
            assert_eq!(root.text, "x");
        }
    }

    #[test]
    fn comments_and_processing_instructions_are_skipped() {
        let root =
            parse_xml("<?xml version=\"1.0\"?>\n<!-- c --><a><!-- x --><?pi y?><b>t</b></a>")
                .expect("parses");
        assert_eq!(root.children.len(), 1);
        assert_eq!(root.children[0].name, "b");
        assert_eq!(root.children[0].text, "t");
    }

    #[test]
    fn quoted_gt_in_attribute_does_not_end_the_tag() {
        let root = parse_xml("<a x=\"1>2\" y='z'>t</a>").expect("parses");
        assert_eq!(root.text, "t");
    }

    #[test]
    fn mismatched_closing_tag_reports_its_line() {
        let err = parse_xml("<a>\n<b>\n</c>\n</a>").expect_err("must fail");
        assert_eq!(err.line, 3);
        assert!(err.message.contains("does not match 'b'"), "{err:?}");
    }

    #[test]
    fn unknown_entity_reports_its_line() {
        let err = parse_xml("<a>\n&nbsp;</a>").expect_err("must fail");
        assert_eq!(err.line, 2);
        assert!(err.message.contains("Unknown entity '&nbsp;'"), "{err:?}");
    }

    #[test]
    fn unclosed_element_is_an_error() {
        let err = parse_xml("<a>\n<b>x</b>\n").expect_err("must fail");
        assert!(err.message.contains("'a' is not closed"), "{err:?}");
    }

    #[test]
    fn read_error_names_the_file_and_line() {
        let err = read_functions("zfg.fugr.xml", "<a>\n</b>").expect_err("must fail");
        assert!(err.starts_with("zfg.fugr.xml:2: "), "{err}");
    }

    #[test]
    fn golden_xml_gives_parameters_and_exceptions_in_document_order() {
        let functions = read_functions("zfg.fugr.xml", GOLDEN).expect("reads");
        assert_eq!(functions.len(), 2);
        let add = &functions[0];
        assert_eq!(add.name, "ZF_ADD");
        let shape: Vec<(ParamKind, &str, &str, bool)> = add
            .params
            .iter()
            .map(|p| (p.kind, p.name.as_str(), p.typ.as_str(), p.optional))
            .collect();
        assert_eq!(
            shape,
            vec![
                (ParamKind::Importing, "IV_A", "I", false),
                (ParamKind::Importing, "IV_B", "I", true),
                (ParamKind::Exporting, "EV_SUM", "I", false),
                (ParamKind::Changing, "CV_X", "I", false),
            ]
        );
        assert_eq!(add.exceptions, vec!["NOT_FOUND"]);
        assert_eq!(functions[1].name, "ZF_INC");
        assert_eq!(functions[1].params[0].kind, ParamKind::Changing);
        assert!(functions[1].exceptions.is_empty());
    }

    #[test]
    fn xml_without_functions_is_valid_and_defines_no_interface() {
        let src = "<abapGit><asx:abap><asx:values><INCLUDES><SOBJ_NAME>LZFGTOP</SOBJ_NAME></INCLUDES></asx:values></asx:abap></abapGit>";
        assert_eq!(read_functions("zfg.fugr.xml", src), Ok(Vec::new()));
    }

    #[test]
    fn invalid_type_name_reports_file_and_line() {
        let src = String::from(
            "<abapGit>\n<asx:abap><asx:values><FUNCTIONS><item><FUNCNAME>ZF</FUNCNAME>\n<IMPORT><RSIMP><PARAMETER>A</PARAMETER><TYP>I TYPE</TYP></RSIMP></IMPORT>\n</item></FUNCTIONS></asx:values></asx:abap></abapGit>"
        );
        let err = read_functions("zfg.fugr.xml", &src).expect_err("must fail");
        assert!(err.starts_with("zfg.fugr.xml:3: "), "{err}");
        assert!(err.contains("Invalid type name 'I TYPE'"), "{err}");
    }

    #[test]
    fn optional_must_be_x_or_empty() {
        let src = xml_with_item(
            "ZF",
            "<IMPORT><RSIMP><PARAMETER>A</PARAMETER><OPTIONAL>Y</OPTIONAL><TYP>I</TYP></RSIMP></IMPORT>",
        );
        let err = read_functions("zf.fugr.xml", &src).expect_err("must fail");
        assert!(err.contains("must be X or empty, not 'Y'"), "{err}");
    }

    #[test]
    fn optional_on_changing_parameter_is_kept() {
        let src = xml_with_item(
            "ZF",
            "<CHANGING><RSCHA><PARAMETER>C</PARAMETER><OPTIONAL>X</OPTIONAL><TYP>I</TYP></RSCHA></CHANGING>",
        );
        let functions =
            read_functions("zf.fugr.xml", &src).expect("OPTIONAL on CHANGING is allowed");
        let param = &functions[0].params[0];
        assert_eq!(param.kind, ParamKind::Changing);
        assert!(
            param.optional,
            "OPTIONAL of a CHANGING parameter is kept (FR-027)"
        );
    }

    #[test]
    fn optional_on_exporting_parameter_is_accepted_without_effect() {
        let src = xml_with_item(
            "ZF",
            "<EXPORT><RSEXP><PARAMETER>A</PARAMETER><OPTIONAL>X</OPTIONAL><TYP>I</TYP></RSEXP></EXPORT>",
        );
        let functions =
            read_functions("zf.fugr.xml", &src).expect("OPTIONAL on EXPORTING is allowed");
        assert_eq!(functions[0].params[0].kind, ParamKind::Exporting);
    }

    #[test]
    fn default_name_is_an_error_with_the_name() {
        let src = xml_with_item(
            "ZF",
            "<IMPORT><RSIMP><PARAMETER>A</PARAMETER><OPTIONAL>X</OPTIONAL><TYP>C</TYP><DEFAULT>ABAP_FALSE</DEFAULT></RSIMP></IMPORT>",
        );
        let err = read_functions("zf.fugr.xml", &src).expect_err("must fail");
        assert!(err.contains("ABAP_FALSE"), "{err}");
        assert!(
            err.contains("constants and names are not supported"),
            "{err}"
        );
    }

    #[test]
    fn default_character_literal_is_kept_decoded() {
        // `&apos;X&apos;` ist nach der XML-Dekodierung das Literal 'X'
        let src = xml_with_item(
            "ZF",
            "<IMPORT><RSIMP><PARAMETER>A</PARAMETER><OPTIONAL>X</OPTIONAL><TYP>C</TYP><DEFAULT>&apos;X&apos;</DEFAULT></RSIMP></IMPORT>",
        );
        let functions = read_functions("zf.fugr.xml", &src).expect("reads");
        assert_eq!(functions[0].params[0].default, "'X'");
        assert_eq!(
            header_text(&functions[0]),
            "FUNCTION ZF IMPORTING A TYPE C OPTIONAL DEFAULT 'X'."
        );
    }

    #[test]
    fn default_digits_are_kept_as_number() {
        let src = xml_with_item(
            "ZF",
            "<IMPORT><RSIMP><PARAMETER>A</PARAMETER><OPTIONAL>X</OPTIONAL><TYP>I</TYP><DEFAULT>0</DEFAULT></RSIMP></IMPORT>",
        );
        let functions = read_functions("zf.fugr.xml", &src).expect("reads");
        assert_eq!(functions[0].params[0].default, "0");
    }

    #[test]
    fn parameter_without_default_has_empty_default() {
        let functions = read_functions("zfg.fugr.xml", GOLDEN).expect("reads");
        assert!(functions[0].params.iter().all(|p| p.default.is_empty()));
    }

    #[test]
    fn parameter_without_type_is_an_error() {
        let src = xml_with_item(
            "ZF",
            "<IMPORT><RSIMP><PARAMETER>A</PARAMETER></RSIMP></IMPORT>",
        );
        let err = read_functions("zf.fugr.xml", &src).expect_err("must fail");
        assert!(err.contains("Parameter 'A' has no TYP"), "{err}");
    }

    #[test]
    fn unknown_elements_of_the_function_are_ignored() {
        let src = xml_with_item(
            "ZF",
            "<SHORT_TEXT>Kurz</SHORT_TEXT><IMPORT><RSIMP><PARAMETER>A</PARAMETER><REFERENCE>X</REFERENCE><TYP>I</TYP></RSIMP></IMPORT>",
        );
        let functions = read_functions("zf.fugr.xml", &src).expect("reads");
        assert_eq!(functions[0].params.len(), 1);
    }

    // Kopfzeile

    #[test]
    fn header_keeps_the_order_and_marks_optional() {
        let functions = read_functions("zfg.fugr.xml", GOLDEN).expect("reads");
        assert_eq!(
            header_text(&functions[0]),
            "FUNCTION ZF_ADD IMPORTING IV_A TYPE I IMPORTING IV_B TYPE I OPTIONAL EXPORTING EV_SUM TYPE I CHANGING CV_X TYPE I EXCEPTIONS NOT_FOUND."
        );
        assert_eq!(
            header_text(&functions[1]),
            "FUNCTION ZF_INC CHANGING CV_N TYPE I."
        );
    }

    #[test]
    fn header_of_function_without_interface_has_no_sections() {
        let function = XmlFunction {
            name: "ZF_NIX".into(),
            line: 1,
            params: Vec::new(),
            exceptions: Vec::new(),
        };
        assert_eq!(header_text(&function), "FUNCTION ZF_NIX.");
    }

    // Zuordnung der Dateien

    #[test]
    fn group_of_takes_the_group_name_of_fugr_xml_files_only() {
        assert_eq!(group_of("zfg.fugr.xml").as_deref(), Some("zfg"));
        assert_eq!(group_of("#ns#fg.fugr.xml").as_deref(), Some("/ns/fg"));
        assert_eq!(group_of("src/zfg.fugr.xml").as_deref(), Some("zfg"));
        assert_eq!(group_of("zfg.fugr.lzfgtop.abap"), None);
        assert_eq!(group_of("zn.dtel.xml"), None);
        assert_eq!(group_of("zfg.fugr.zfg_fm.xml").as_deref(), None);
    }

    // Regeln a bis e, mit Übersetzung bis zur IR

    #[test]
    fn rule_a_bare_function_line_takes_the_interface_from_the_xml() {
        let mut groups = vec![group(
            "zfg",
            &["FUNCTION zf_add.\n  ev_sum = iv_a.\nENDFUNCTION.\n"],
        )];
        let xml = xml_with_item(
            "ZF_ADD",
            "<IMPORT><RSIMP><PARAMETER>IV_A</PARAMETER><TYP>I</TYP></RSIMP></IMPORT><EXPORT><RSEXP><PARAMETER>EV_SUM</PARAMETER><TYP>I</TYP></RSEXP></EXPORT>",
        );
        apply(&mut groups, &[("zfg.fugr.xml", &xml)]).expect("applies");
        let ir = lower(groups).unwrap_or_else(|e| panic!("{e:?}"));
        let names: Vec<(&str, FuncKw)> = ir.functions[0]
            .params
            .iter()
            .map(|p| (p.name.as_str(), p.kw))
            .collect();
        assert_eq!(
            names,
            vec![("iv_a", FuncKw::Importing), ("ev_sum", FuncKw::Exporting)]
        );
        assert_eq!(
            ir.functions[0].line, 1,
            "the header keeps the line of the source"
        );
    }

    #[test]
    fn rule_b_function_line_with_parameters_without_xml_is_unchanged() {
        let mut groups = vec![group(
            "zfg",
            &["FUNCTION zf_a IMPORTING a TYPE i.\nENDFUNCTION.\n"],
        )];
        apply(&mut groups, &[] as &[(&str, &str)]).expect("no XML, nothing to apply");
        let ir = lower(groups).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(ir.functions[0].params.len(), 1);
        assert_eq!(ir.functions[0].params[0].name, "a");
    }

    #[test]
    fn rule_c_parameters_in_both_sources_is_an_error() {
        let mut groups = vec![group(
            "zfg",
            &["FUNCTION zf_a IMPORTING a TYPE i.\nENDFUNCTION.\n"],
        )];
        let xml = xml_with_item(
            "ZF_A",
            "<IMPORT><RSIMP><PARAMETER>A</PARAMETER><TYP>I</TYP></RSIMP></IMPORT>",
        );
        let err =
            apply(&mut groups, &[("zfg.fugr.xml", &xml)]).expect_err("both sources must fail");
        assert!(
            err.starts_with("zfg.fugr.xml:1: ")
                && err.contains("has parameters in its FUNCTION line and an interface in the XML"),
            "{err}"
        );
    }

    #[test]
    fn rule_d_bare_function_without_any_interface_stays_empty() {
        let mut groups = vec![group(
            "zfg",
            &["FUNCTION zf_a.\nENDFUNCTION.\nFUNCTION zf_b.\nENDFUNCTION.\n"],
        )];
        let xml = xml_with_item(
            "ZF_B",
            "<IMPORT><RSIMP><PARAMETER>B</PARAMETER><TYP>I</TYP></RSIMP></IMPORT>",
        );
        apply(&mut groups, &[("zfg.fugr.xml", &xml)]).expect("applies");
        let ir = lower(groups).unwrap_or_else(|e| panic!("{e:?}"));
        assert!(ir.functions[0].params.is_empty(), "zf_a has no interface");
        assert_eq!(
            ir.functions[1].params.len(),
            1,
            "zf_b takes its interface from the XML"
        );
    }

    #[test]
    fn rule_e_xml_entry_without_source_is_an_error() {
        let mut groups = vec![group("zfg", &["FUNCTION zf_a.\nENDFUNCTION.\n"])];
        let xml = xml_with_item("ZF_X", "");
        let err = apply(&mut groups, &[("zfg.fugr.xml", &xml)]).expect_err("must fail");
        assert!(
            err.contains(
                "Function module 'ZF_X' is in the XML, but function group 'zfg' has no source"
            ),
            "{err}"
        );
    }

    #[test]
    fn rule_e_xml_for_a_group_without_sources_is_an_error() {
        let mut groups: Vec<FunctionGroup> = Vec::new();
        let xml = xml_with_item("ZF_X", "");
        let err = apply(&mut groups, &[("zfg.fugr.xml", &xml)]).expect_err("must fail");
        assert!(
            err.contains("function group 'zfg' has no source files"),
            "{err}"
        );
    }

    #[test]
    fn xml_without_functions_leaves_the_group_unchanged() {
        let mut groups = vec![group("zfg", &["FUNCTION zf_a.\nENDFUNCTION.\n"])];
        let xml = "<abapGit><asx:abap><asx:values><INCLUDES></INCLUDES></asx:values></asx:abap></abapGit>";
        apply(&mut groups, &[("zfg.fugr.xml", xml)]).expect("no functions, no error");
        let ir = lower(groups).unwrap_or_else(|e| panic!("{e:?}"));
        assert!(ir.functions[0].params.is_empty());
    }

    #[test]
    fn tables_with_dbstruct_or_type_are_written_to_the_header_with_optional_flag() {
        // FR-021 Stufe 2: DBSTRUCT wird Standardtabelle über die Struktur, TYP bleibt Tabellentyp
        let xml = xml_with_item(
            "ZF_T",
            "<TABLES><RSTBL><PARAMETER>IT_T</PARAMETER><DBSTRUCT>ZKUNDE</DBSTRUCT><OPTIONAL>X</OPTIONAL></RSTBL>\
             <RSTBL><PARAMETER>IT_R</PARAMETER><TYP>ZTT</TYP></RSTBL></TABLES>",
        );
        let functions = read_functions("zfg.fugr.xml", &xml).expect("reads");
        assert_eq!(
            header_text(&functions[0]),
            "FUNCTION ZF_T TABLES IT_T TYPE STANDARD TABLE OF ZKUNDE OPTIONAL TABLES IT_R TYPE ZTT."
        );
    }

    #[test]
    fn tables_without_dbstruct_or_type_is_an_error_naming_the_parameter() {
        let xml = xml_with_item(
            "ZF_T",
            "<TABLES><RSTBL><PARAMETER>IT_T</PARAMETER></RSTBL></TABLES>",
        );
        let err = read_functions("zfg.fugr.xml", &xml).expect_err("no type");
        assert!(
            err.contains("zfg.fugr.xml:")
                && err.contains("TABLES parameter 'IT_T' has neither DBSTRUCT nor TYP"),
            "{err}"
        );
    }

    #[test]
    fn tables_with_dbstruct_and_type_is_an_error() {
        let xml = xml_with_item(
            "ZF_T",
            "<TABLES><RSTBL><PARAMETER>IT_T</PARAMETER><DBSTRUCT>ZKUNDE</DBSTRUCT><TYP>ZTT</TYP></RSTBL></TABLES>",
        );
        let err = read_functions("zfg.fugr.xml", &xml).expect_err("both");
        assert!(
            err.contains("TABLES parameter 'IT_T' has both DBSTRUCT and TYP"),
            "{err}"
        );
    }

    #[test]
    fn second_xml_file_for_one_group_is_an_error() {
        let mut groups: Vec<FunctionGroup> = Vec::new();
        let err = apply(
            &mut groups,
            &[("a/zfg.fugr.xml", "<a/>"), ("b/zfg.fugr.xml", "<a/>")],
        )
        .expect_err("two files of one group must fail");
        assert!(err.contains("has more than one .fugr.xml file"), "{err}");
    }

    #[test]
    fn xml_file_names_are_not_mistaken_for_groups() {
        let mut groups = vec![group("zfg", &["FUNCTION zf_a.\nENDFUNCTION.\n"])];
        // Eine DDIC-Datei mit kaputtem Inhalt wird nicht gelesen
        apply(&mut groups, &[("zn.dtel.xml", "<kaputt")]).expect("not a fugr file");
    }

    #[test]
    fn duplicate_name_in_xml_is_an_error() {
        let mut groups = vec![group("zfg", &["FUNCTION zf_a.\nENDFUNCTION.\n"])];
        let item = "<FUNCTIONS><item><FUNCNAME>ZF_A</FUNCNAME></item><item><FUNCNAME>zf_a</FUNCNAME></item></FUNCTIONS>";
        let xml =
            format!("<abapGit><asx:abap><asx:values>{item}</asx:values></asx:abap></abapGit>");
        let err = apply(&mut groups, &[("zfg.fugr.xml", &xml)]).expect_err("must fail");
        assert!(err.contains("'zf_a' is listed twice"), "{err}");
    }
}
