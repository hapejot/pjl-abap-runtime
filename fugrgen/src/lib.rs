//! Erzeugt aus einer kurzen Beschreibung einer Funktionsgruppe die abapGit-Dateien für die Gruppe
//! (`<g>.fugr.xml`, Include-Dateien) und je Baustein eine `.abap`-Datei mit leerem Rumpf.
//!
//! Eingabeformat (Details in `fugrgen/README.md`): `GROUP <name>` beginnt eine Gruppe, darin optional
//! `TEXT` (Gruppenkurztext) und `TOP` (ABAP-Text für den Kopf). `FUNCTION <name>` beginnt einen Baustein,
//! darin `IMPORTING`, `EXPORTING`, `CHANGING` und `EXCEPTIONS`. `#` leitet einen Kommentar ein.
//!
//! Die Schnittstelle steht in der FUGR-XML und als Kommentarblock (`*"`) in der Quelldatei des Bausteins.

use std::fmt::{self, Write as _};
use std::fs;
use std::path::{Path, PathBuf};

/// Höchstlänge eines Gruppennamens. `SAPL<gruppe>` und `L<gruppe>TOP` müssen in 30 Zeichen passen.
pub const MAX_GRUPPE: usize = 26;
/// Höchstlänge von Bausteinnamen, Parameternamen, Ausnahmen und DDIC-Typnamen.
pub const MAX_NAME: usize = 30;
/// Höchstlänge des Gruppenkurztexts (AREAT). Annahme, siehe README.
pub const MAX_KURZTEXT: usize = 60;

/// Fehler mit Zeilennummer der Eingabe (0 = kein Zeilenbezug).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fehler {
    pub zeile: usize,
    pub text: String,
}

impl Fehler {
    fn neu(zeile: usize, text: impl Into<String>) -> Self {
        Fehler {
            zeile,
            text: text.into(),
        }
    }
}

impl fmt::Display for Fehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.zeile == 0 {
            f.write_str(&self.text)
        } else {
            write!(f, "line {}: {}", self.zeile, self.text)
        }
    }
}

impl std::error::Error for Fehler {}

/// Richtung eines Schnittstellenparameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Richtung {
    Importing,
    Exporting,
    Changing,
    /// Tabellenparameter (`TABLES`). Nur über die Bibliothek (FR-030, `ddic-fetch`), nicht im Eingabeformat.
    Tabellen,
}

/// Ein Parameter der Schnittstelle. `typ` ist ein DDIC-Typname (z. B. `I`, `CHAR10`, `ZKUNDE`).
/// `wert` ist `true`, wenn die Eingabe `VALUE` direkt nach der Richtung nennt. Dann steht im Kommentarblock
/// `VALUE(...)`, sonst `REFERENCE(...)` (FR-028, Stufe 2). `referenz` ist das Kennzeichen `REFERENCE` der XML.
/// `struktur` gilt nur für `Tabellen`: `true` schreibt `DBSTRUCT` (Zeilenstruktur), `false` schreibt `TYP`
/// (Tabellentyp).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub name: String,
    pub richtung: Richtung,
    pub typ: String,
    pub referenz: bool,
    pub wert: bool,
    pub optional: bool,
    pub struktur: bool,
    pub zeile: usize,
}

/// Ein Funktionsbaustein mit Parametern und Ausnahmen in Eingabereihenfolge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Baustein {
    pub name: String,
    pub parameter: Vec<Parameter>,
    pub ausnahmen: Vec<String>,
    pub zeile: usize,
}

/// Eine Funktionsgruppe. `top` ist `Some`, wenn die Gruppe einen `TOP`-Abschnitt hat (auch leer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gruppe {
    pub name: String,
    pub text: Option<String>,
    pub top: Option<Vec<String>>,
    pub bausteine: Vec<Baustein>,
    pub zeile: usize,
}

/// Eine zu schreibende Datei: Name relativ zum Zielordner und Inhalt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Datei {
    pub name: String,
    pub inhalt: String,
}

/// Liest die Gruppenbeschreibung und prüft sie. Liefert die Gruppen in Eingabereihenfolge.
pub fn parse(text: &str) -> Result<Vec<Gruppe>, Fehler> {
    // Ein UTF-8-BOM am Dateianfang (Windows-Editoren) gehört nicht zum ersten Befehl.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut gruppen: Vec<Gruppe> = Vec::new();
    // Solange der TOP-Abschnitt offen ist, bleiben Zeilen unverändert, bis GROUP oder FUNCTION kommt.
    let mut top_offen = false;

    for (i, roh) in text.lines().enumerate() {
        let zeile = i + 1;

        if top_offen {
            let erstes = roh.split_whitespace().next().unwrap_or("");
            if !(erstes.eq_ignore_ascii_case("GROUP") || erstes.eq_ignore_ascii_case("FUNCTION")) {
                if let Some(top) = gruppen.last_mut().and_then(|g| g.top.as_mut()) {
                    top.push(roh.to_string());
                }
                continue;
            }
            top_offen = false;
        }

        let ohne_kommentar = roh.split('#').next().unwrap_or("");
        let tokens: Vec<&str> = ohne_kommentar.split_whitespace().collect();
        let Some(&befehl) = tokens.first() else {
            continue;
        };

        match befehl.to_ascii_uppercase().as_str() {
            "GROUP" => {
                if tokens.len() != 2 {
                    return Err(Fehler::neu(zeile, "expected: GROUP <name>"));
                }
                let name = name_pruefen(tokens[1], MAX_GRUPPE, zeile, "group name")?;
                if gruppen.iter().any(|g| g.name == name) {
                    return Err(Fehler::neu(zeile, format!("group {name} is defined twice")));
                }
                gruppen.push(Gruppe {
                    name,
                    text: None,
                    top: None,
                    bausteine: Vec::new(),
                    zeile,
                });
            }
            "TEXT" => {
                let gruppe = letzte_gruppe(&mut gruppen, zeile, "TEXT")?;
                if gruppe.text.is_some() {
                    return Err(Fehler::neu(
                        zeile,
                        format!("TEXT is given twice in group {}", gruppe.name),
                    ));
                }
                if !gruppe.bausteine.is_empty() {
                    return Err(Fehler::neu(
                        zeile,
                        "TEXT must come before the first FUNCTION of a group",
                    ));
                }
                let rest = ohne_kommentar.trim()[befehl.len()..].trim();
                if rest.is_empty() {
                    return Err(Fehler::neu(
                        zeile,
                        "TEXT needs a text, for example: TEXT Versandhilfen",
                    ));
                }
                if rest.chars().count() > MAX_KURZTEXT {
                    return Err(Fehler::neu(
                        zeile,
                        format!("group text is longer than {MAX_KURZTEXT} characters"),
                    ));
                }
                gruppe.text = Some(rest.to_string());
            }
            "TOP" => {
                if tokens.len() != 1 {
                    return Err(Fehler::neu(
                        zeile,
                        "expected: TOP (the ABAP text follows on the next lines)",
                    ));
                }
                let gruppe = letzte_gruppe(&mut gruppen, zeile, "TOP")?;
                if gruppe.top.is_some() {
                    return Err(Fehler::neu(
                        zeile,
                        format!("TOP is given twice in group {}", gruppe.name),
                    ));
                }
                if !gruppe.bausteine.is_empty() {
                    return Err(Fehler::neu(
                        zeile,
                        "TOP must come before the first FUNCTION of a group",
                    ));
                }
                gruppe.top = Some(Vec::new());
                top_offen = true;
            }
            "FUNCTION" => {
                if tokens.len() != 2 {
                    return Err(Fehler::neu(zeile, "expected: FUNCTION <name>"));
                }
                let name = name_pruefen(tokens[1], MAX_NAME, zeile, "function name")?;
                if gruppen
                    .iter()
                    .flat_map(|g| g.bausteine.iter())
                    .any(|b| b.name == name)
                {
                    return Err(Fehler::neu(
                        zeile,
                        format!("function {name} is defined twice"),
                    ));
                }
                let gruppe = letzte_gruppe(&mut gruppen, zeile, "FUNCTION")?;
                gruppe.bausteine.push(Baustein {
                    name,
                    parameter: Vec::new(),
                    ausnahmen: Vec::new(),
                    zeile,
                });
            }
            "IMPORTING" => parameter_eintragen(&mut gruppen, &tokens, Richtung::Importing, zeile)?,
            "EXPORTING" => parameter_eintragen(&mut gruppen, &tokens, Richtung::Exporting, zeile)?,
            "CHANGING" => parameter_eintragen(&mut gruppen, &tokens, Richtung::Changing, zeile)?,
            "EXCEPTIONS" => {
                if tokens.len() < 2 {
                    return Err(Fehler::neu(
                        zeile,
                        "EXCEPTIONS needs at least one exception name",
                    ));
                }
                let mut namen = Vec::new();
                for roh_name in &tokens[1..] {
                    namen.push(name_pruefen(roh_name, MAX_NAME, zeile, "exception name")?);
                }
                let baustein = letzter_baustein(&mut gruppen, zeile, "EXCEPTIONS")?;
                for name in namen {
                    if baustein.ausnahmen.contains(&name) {
                        return Err(Fehler::neu(
                            zeile,
                            format!(
                                "exception {name} is defined twice in function {}",
                                baustein.name
                            ),
                        ));
                    }
                    baustein.ausnahmen.push(name);
                }
            }
            _ => {
                return Err(Fehler::neu(
                    zeile,
                    format!(
                        "unknown keyword '{befehl}': expected GROUP, TEXT, TOP, FUNCTION, IMPORTING, EXPORTING, CHANGING or EXCEPTIONS"
                    ),
                ));
            }
        }
    }

    if gruppen.is_empty() {
        return Err(Fehler::neu(0, "no GROUP defined in the input"));
    }
    for gruppe in &mut gruppen {
        if let Some(top) = &mut gruppe.top {
            top_randzeilen_entfernen(top);
        }
        if gruppe.bausteine.is_empty() && gruppe.top.is_none() {
            return Err(Fehler::neu(
                gruppe.zeile,
                format!("group {} has no functions and no TOP section", gruppe.name),
            ));
        }
        // Die Include-Namen der Gruppe dürfen nicht als Baustein vorkommen, sonst kollidieren die Dateinamen.
        let sapl = format!("SAPL{}", gruppe.name);
        let top_include = format!("L{}TOP", gruppe.name);
        for baustein in &gruppe.bausteine {
            if baustein.name == sapl || baustein.name == top_include {
                return Err(Fehler::neu(
                    baustein.zeile,
                    format!(
                        "function name {} collides with an include of group {}",
                        baustein.name, gruppe.name
                    ),
                ));
            }
        }
    }
    Ok(gruppen)
}

/// Die Gruppe, zu der die aktuelle Zeile gehört. Ohne GROUP-Zeile davor ist es ein Fehler.
fn letzte_gruppe<'a>(
    gruppen: &'a mut [Gruppe],
    zeile: usize,
    was: &str,
) -> Result<&'a mut Gruppe, Fehler> {
    gruppen
        .last_mut()
        .ok_or_else(|| Fehler::neu(zeile, format!("{was} needs a GROUP line before it")))
}

/// Der zuletzt begonnene Baustein. Ohne FUNCTION-Zeile davor ist es ein Fehler.
fn letzter_baustein<'a>(
    gruppen: &'a mut [Gruppe],
    zeile: usize,
    was: &str,
) -> Result<&'a mut Baustein, Fehler> {
    let gruppe = gruppen
        .last_mut()
        .ok_or_else(|| Fehler::neu(zeile, format!("{was} needs a GROUP line before it")))?;
    gruppe
        .bausteine
        .last_mut()
        .ok_or_else(|| Fehler::neu(zeile, format!("{was} needs a FUNCTION line before it")))
}

/// Liest eine Zeile `IMPORTING|EXPORTING|CHANGING [VALUE] <name> TYPE <ddic> [REFERENCE] [OPTIONAL]` und hängt
/// den Parameter an den zuletzt begonnenen Baustein.
fn parameter_eintragen(
    gruppen: &mut [Gruppe],
    tokens: &[&str],
    richtung: Richtung,
    zeile: usize,
) -> Result<(), Fehler> {
    let schluessel = tokens[0].to_ascii_uppercase();
    let parameter = parameter_parsen(tokens, richtung, zeile)?;
    let baustein = letzter_baustein(gruppen, zeile, &schluessel)?;
    if baustein.parameter.iter().any(|p| p.name == parameter.name) {
        return Err(Fehler::neu(
            zeile,
            format!(
                "parameter {} is defined twice in function {}",
                parameter.name, baustein.name
            ),
        ));
    }
    baustein.parameter.push(parameter);
    Ok(())
}

/// Prüft einen Namen (A-Z, 0-9, `_`, Buchstabe am Anfang) und liefert ihn groß.
fn name_pruefen(roh: &str, max: usize, zeile: usize, was: &str) -> Result<String, Fehler> {
    let name = roh.to_ascii_uppercase();
    let beginnt_mit_buchstabe = name.chars().next().is_some_and(|c| c.is_ascii_uppercase());
    let erlaubt = name
        .chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    if !beginnt_mit_buchstabe || !erlaubt {
        return Err(Fehler::neu(
            zeile,
            format!("invalid {was} '{roh}': use letters, digits and '_', starting with a letter"),
        ));
    }
    if name.len() > max {
        return Err(Fehler::neu(
            zeile,
            format!("{was} {name} is longer than {max} characters"),
        ));
    }
    Ok(name)
}

/// Liest die Parameterzeile. Die Schnittstelle kennt nur DDIC-Typnamen, daher ist `LENGTH` ein Fehler.
fn parameter_parsen(
    tokens: &[&str],
    richtung: Richtung,
    zeile: usize,
) -> Result<Parameter, Fehler> {
    let schluessel = tokens[0].to_ascii_uppercase();
    // `VALUE` steht direkt nach der Richtung, vor dem Namen. Es zählt nur als Schlüsselwort, wenn danach
    // `<name> TYPE` folgt. Ein Parameter namens VALUE (`IMPORTING VALUE TYPE I`) bleibt ein Name.
    let wert = tokens.len() >= 5
        && tokens[1].eq_ignore_ascii_case("VALUE")
        && tokens[3].eq_ignore_ascii_case("TYPE");
    // Index des Namens in `tokens`
    let k = if wert { 2 } else { 1 };
    if tokens.len() < k + 3 || !tokens[k + 1].eq_ignore_ascii_case("TYPE") {
        return Err(Fehler::neu(
            zeile,
            format!("expected: {schluessel} [VALUE] <parameter> TYPE <DDIC type>"),
        ));
    }
    let name = name_pruefen(tokens[k], MAX_NAME, zeile, "parameter name")?;
    let typ = name_pruefen(tokens[k + 2], MAX_NAME, zeile, "DDIC type name")?;
    if ["LENGTH", "LIKE", "REF", "TO", "DECIMALS"].contains(&typ.as_str()) {
        return Err(Fehler::neu(
            zeile,
            format!("expected a DDIC type name after TYPE, got '{typ}'"),
        ));
    }

    let mut referenz = false;
    let mut optional = false;
    for token in &tokens[k + 3..] {
        match token.to_ascii_uppercase().as_str() {
            "REFERENCE" if !referenz => referenz = true,
            "REFERENCE" => {
                return Err(Fehler::neu(zeile, "REFERENCE is given twice"));
            }
            "OPTIONAL" if richtung == Richtung::Importing && !optional => optional = true,
            "OPTIONAL" if richtung == Richtung::Importing => {
                return Err(Fehler::neu(zeile, "OPTIONAL is given twice"));
            }
            "OPTIONAL" => {
                return Err(Fehler::neu(
                    zeile,
                    "OPTIONAL is only allowed for IMPORTING parameters",
                ));
            }
            "LENGTH" => {
                return Err(Fehler::neu(
                    zeile,
                    format!(
                        "LENGTH is not allowed: an interface takes DDIC type names only, write TYPE CHAR10 instead of TYPE {typ} LENGTH 10"
                    ),
                ));
            }
            _ => {
                return Err(Fehler::neu(
                    zeile,
                    format!(
                        "unexpected '{token}' after TYPE {typ}: expected REFERENCE or OPTIONAL"
                    ),
                ));
            }
        }
    }

    // Der Kommentarblock nennt je Parameter nur eine der beiden Angaben
    if wert && referenz {
        return Err(Fehler::neu(
            zeile,
            format!("VALUE and REFERENCE cannot be combined for parameter {name}"),
        ));
    }

    Ok(Parameter {
        name,
        richtung,
        typ,
        referenz,
        wert,
        optional,
        struktur: false,
        zeile,
    })
}

/// Entfernt leere Zeilen am Anfang und Ende des TOP-Textes. Zeilen im Inneren bleiben unverändert.
fn top_randzeilen_entfernen(top: &mut Vec<String>) {
    while top.first().is_some_and(|z| z.trim().is_empty()) {
        top.remove(0);
    }
    while top.last().is_some_and(|z| z.trim().is_empty()) {
        top.pop();
    }
}

/// Alle Dateien für die Gruppen: je Gruppe `<g>.fugr.xml`, `<g>.fugr.sapl<g>.abap`, `<g>.fugr.l<g>top.abap`
/// und je Baustein `<g>.fugr.<fm>.abap`. Namen klein, Reihenfolge wie in der Eingabe.
pub fn dateien(gruppen: &[Gruppe]) -> Vec<Datei> {
    let mut dateien = Vec::new();
    for gruppe in gruppen {
        let klein = gruppe.name.to_lowercase();
        dateien.push(Datei {
            name: format!("{klein}.fugr.xml"),
            inhalt: fugr_xml(gruppe),
        });
        dateien.push(Datei {
            name: format!("{klein}.fugr.sapl{klein}.abap"),
            inhalt: saplz_abap(gruppe),
        });
        dateien.push(Datei {
            name: format!("{klein}.fugr.l{klein}top.abap"),
            inhalt: top_abap(gruppe),
        });
        for baustein in &gruppe.bausteine {
            dateien.push(Datei {
                name: format!("{klein}.fugr.{}.abap", baustein.name.to_lowercase()),
                inhalt: baustein_abap(baustein),
            });
        }
    }
    dateien
}

/// Rahmen einer abapGit-XML-Datei für Funktionsgruppen. `inhalt` sind die Zeilen unterhalb von `<asx:values>`.
fn xml_rahmen(inhalt: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<abapGit version=\"v1.0.0\" serializer=\"LCL_OBJECT_FUGR\" serializer_version=\"v1.0.0\">\n \
<asx:abap xmlns:asx=\"http://www.sap.com/abapxml\" version=\"1.0\">\n  \
<asx:values>\n{inhalt}  </asx:values>\n \
</asx:abap>\n\
</abapGit>\n"
    )
}

/// Escaped Text für XML-Elementinhalt.
fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Inhalt der `<g>.fugr.xml`: `AREAT` (nur wenn vorhanden), `INCLUDES`, `FUNCTIONS` (nur mit Bausteinen).
/// Reihenfolge der Tags nach dem abapGit-Export.
pub fn fugr_xml(gruppe: &Gruppe) -> String {
    let mut s = String::new();
    if let Some(text) = &gruppe.text {
        let _ = writeln!(s, "   <AREAT>{}</AREAT>", xml_escape(text));
    }
    s.push_str("   <INCLUDES>\n");
    let _ = writeln!(s, "    <SOBJ_NAME>L{}TOP</SOBJ_NAME>", gruppe.name);
    let _ = writeln!(s, "    <SOBJ_NAME>SAPL{}</SOBJ_NAME>", gruppe.name);
    s.push_str("   </INCLUDES>\n");
    if !gruppe.bausteine.is_empty() {
        s.push_str("   <FUNCTIONS>\n");
        for baustein in &gruppe.bausteine {
            baustein_xml(&mut s, baustein);
        }
        s.push_str("   </FUNCTIONS>\n");
    }
    xml_rahmen(&s)
}

/// Ein `<item>` in `FUNCTIONS`. Reihenfolge: FUNCNAME, IMPORT, CHANGING, EXPORT, TABLES, EXCEPTION.
/// Die Stellung von CHANGING ist nicht im Export belegt, siehe README. Leere Blöcke werden nicht geschrieben.
fn baustein_xml(s: &mut String, baustein: &Baustein) {
    s.push_str("    <item>\n");
    let _ = writeln!(s, "     <FUNCNAME>{}</FUNCNAME>", baustein.name);
    let bloecke = [
        ("IMPORT", "RSIMP", Richtung::Importing),
        ("CHANGING", "RSCHA", Richtung::Changing),
        ("EXPORT", "RSEXP", Richtung::Exporting),
    ];
    for (block, satz, richtung) in bloecke {
        let params: Vec<&Parameter> = baustein
            .parameter
            .iter()
            .filter(|p| p.richtung == richtung)
            .collect();
        if params.is_empty() {
            continue;
        }
        let _ = writeln!(s, "     <{block}>");
        for p in params {
            let _ = writeln!(s, "      <{satz}>");
            let _ = writeln!(s, "       <PARAMETER>{}</PARAMETER>", p.name);
            if p.referenz {
                s.push_str("       <REFERENCE>X</REFERENCE>\n");
            }
            if p.optional {
                s.push_str("       <OPTIONAL>X</OPTIONAL>\n");
            }
            let _ = writeln!(s, "       <TYP>{}</TYP>", p.typ);
            let _ = writeln!(s, "      </{satz}>");
        }
        let _ = writeln!(s, "     </{block}>");
    }
    // TABLES (RSTBL): Reihenfolge PARAMETER, DBSTRUCT, OPTIONAL, TYP wie in der Vorlage (siehe README).
    let tabellen: Vec<&Parameter> = baustein
        .parameter
        .iter()
        .filter(|p| p.richtung == Richtung::Tabellen)
        .collect();
    if !tabellen.is_empty() {
        s.push_str("     <TABLES>\n");
        for p in tabellen {
            s.push_str("      <RSTBL>\n");
            let _ = writeln!(s, "       <PARAMETER>{}</PARAMETER>", p.name);
            if p.struktur {
                let _ = writeln!(s, "       <DBSTRUCT>{}</DBSTRUCT>", p.typ);
            }
            if p.optional {
                s.push_str("       <OPTIONAL>X</OPTIONAL>\n");
            }
            if !p.struktur {
                let _ = writeln!(s, "       <TYP>{}</TYP>", p.typ);
            }
            s.push_str("      </RSTBL>\n");
        }
        s.push_str("     </TABLES>\n");
    }
    if !baustein.ausnahmen.is_empty() {
        s.push_str("     <EXCEPTION>\n");
        for name in &baustein.ausnahmen {
            s.push_str("      <RSEXC>\n");
            let _ = writeln!(s, "       <EXCEPTION>{name}</EXCEPTION>");
            s.push_str("      </RSEXC>\n");
        }
        s.push_str("     </EXCEPTION>\n");
    }
    s.push_str("    </item>\n");
}

/// Include `<g>.fugr.sapl<g>.abap`: bindet den TOP-Include und den UXX-Include ein.
pub fn saplz_abap(gruppe: &Gruppe) -> String {
    format!("INCLUDE L{0}TOP.\nINCLUDE L{0}UXX.\n", gruppe.name)
}

/// Include `<g>.fugr.l<g>top.abap`: Kopf `FUNCTION-POOL <g>.` und danach der TOP-Text unverändert.
pub fn top_abap(gruppe: &Gruppe) -> String {
    let mut s = format!("FUNCTION-POOL {}.\n", gruppe.name);
    if let Some(top) = &gruppe.top {
        for zeile in top {
            s.push_str(zeile);
            s.push('\n');
        }
    }
    s
}

/// Quelldatei eines Bausteins: `FUNCTION <name> .`, der Kommentarblock der Schnittstelle, eine Leerzeile
/// und `ENDFUNCTION.`. Der Rumpf ist leer und wird vom Entwickler gefüllt.
pub fn baustein_abap(baustein: &Baustein) -> String {
    format!(
        "FUNCTION {} .\n{}\nENDFUNCTION.\n",
        baustein.name,
        schnittstelle_kommentar(baustein)
    )
}

/// Länge der Bindestrichlinie im Kommentarblock, ohne das führende `*"`. Der Export zeigt 68 (70 Zeichen
/// je Zeile) und in wenigen Fällen 70 (72 Zeichen). Die Regel dafür ist nicht belegt, siehe README.
const TRENNSTRICHE: usize = 68;

/// Kommentarblock der Schnittstelle in der Quelldatei, Form nach dem abapGit-Export:
/// Trennzeile, `*"*"Local Interface:`, je Richtung eine Zeile `*"  IMPORTING` (bzw. `EXPORTING`, `CHANGING`)
/// mit den Parametern darunter als `*"     <Angabe>(<name>) TYPE  <typ>`, zwei Leerzeichen nach `TYPE`,
/// bei `OPTIONAL` ein Leerzeichen davor. Ausnahmen stehen unter `*"  EXCEPTIONS` als `*"      <name>`.
/// Zum Schluss wieder die Trennzeile. Jede Zeile beginnt mit `*"`, damit der ABAP-Lexer sie als Kommentar liest.
/// Tabellenparameter (`Tabellen`) stehen nicht im Kommentarblock; ihr Format ist nicht belegt (nur die XML schreibt sie).
///
/// `<Angabe>` ist `VALUE`, wenn die Eingabe `VALUE` nennt, sonst `REFERENCE` (FR-028, Stufe 2). Der Kommentarblock
/// ist die Quelle der Übergabe für abapc. Die Vorgabe der Eingabe ist also ausdrücklich: Ohne `VALUE` steht
/// `REFERENCE(...)`.
pub fn schnittstelle_kommentar(baustein: &Baustein) -> String {
    let trennzeile = format!("*\"{}", "-".repeat(TRENNSTRICHE));
    let mut s = String::new();
    let _ = writeln!(s, "{trennzeile}");
    s.push_str("*\"*\"Local Interface:\n");
    let richtungen = [
        ("IMPORTING", Richtung::Importing),
        ("EXPORTING", Richtung::Exporting),
        ("CHANGING", Richtung::Changing),
    ];
    for (kopf, richtung) in richtungen {
        let params: Vec<&Parameter> = baustein
            .parameter
            .iter()
            .filter(|p| p.richtung == richtung)
            .collect();
        if params.is_empty() {
            continue;
        }
        let _ = writeln!(s, "*\"  {kopf}");
        for p in params {
            let optional = if p.optional { " OPTIONAL" } else { "" };
            let angabe = if p.wert { "VALUE" } else { "REFERENCE" };
            let _ = writeln!(s, "*\"     {angabe}({}) TYPE  {}{optional}", p.name, p.typ);
        }
    }
    if !baustein.ausnahmen.is_empty() {
        s.push_str("*\"  EXCEPTIONS\n");
        for name in &baustein.ausnahmen {
            let _ = writeln!(s, "*\"      {name}");
        }
    }
    let _ = writeln!(s, "{trennzeile}");
    s
}

/// Schreibt die Dateien in den Zielordner. Ohne `force` wird vorab geprüft, ob eine Datei schon existiert.
/// Dann wird nichts geschrieben. Liefert die geschriebenen Pfade.
pub fn schreibe_dateien(
    ziel: &Path,
    dateien: &[Datei],
    force: bool,
) -> Result<Vec<PathBuf>, String> {
    if !force {
        for datei in dateien {
            let pfad = ziel.join(&datei.name);
            if pfad.exists() {
                return Err(format!(
                    "{} already exists, use --force to overwrite",
                    pfad.display()
                ));
            }
        }
    }
    fs::create_dir_all(ziel).map_err(|e| format!("cannot create {}: {e}", ziel.display()))?;
    let mut geschrieben = Vec::new();
    for datei in dateien {
        let pfad = ziel.join(&datei.name);
        fs::write(&pfad, &datei.inhalt)
            .map_err(|e| format!("cannot write {}: {e}", pfad.display()))?;
        geschrieben.push(pfad);
    }
    Ok(geschrieben)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEISPIEL: &str = "\
# Kommentar
GROUP ZFG
  TEXT Versandhilfen
  TOP
    DATA gv_count TYPE I.
FUNCTION ZF_ADD
  IMPORTING IV_A TYPE I
  IMPORTING IV_B TYPE I OPTIONAL
  EXPORTING EV_SUM TYPE I
  CHANGING CV_X TYPE I
  EXCEPTIONS NOT_FOUND
FUNCTION ZF_INC
  CHANGING CV_N TYPE I
";

    fn gruppen(text: &str) -> Vec<Gruppe> {
        parse(text).expect("Eingabe muss gültig sein")
    }

    fn fehler(text: &str) -> Fehler {
        parse(text).expect_err("Eingabe muss scheitern")
    }

    fn temp_ordner(name: &str) -> PathBuf {
        let pfad = std::env::temp_dir().join(format!("fugrgen-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&pfad);
        fs::create_dir_all(&pfad).expect("Testordner anlegen");
        pfad
    }

    #[test]
    fn parst_gruppe_kurztext_top_und_bausteine() {
        let g = gruppen(BEISPIEL);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].name, "ZFG");
        assert_eq!(g[0].text.as_deref(), Some("Versandhilfen"));
        assert_eq!(
            g[0].top.as_ref().unwrap(),
            &vec!["    DATA gv_count TYPE I.".to_string()]
        );
        let namen: Vec<&str> = g[0].bausteine.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(namen, vec!["ZF_ADD", "ZF_INC"]);
        assert_eq!(g[0].bausteine[0].ausnahmen, vec!["NOT_FOUND"]);
        assert!(g[0].bausteine[0].parameter[1].optional);
    }

    #[test]
    fn schluesselwoerter_und_namen_werden_gross_gelesen() {
        let g = gruppen("group zfg\n  function zf_add\n    importing iv_a type i\n");
        assert_eq!(g[0].name, "ZFG");
        assert_eq!(g[0].bausteine[0].name, "ZF_ADD");
        assert_eq!(g[0].bausteine[0].parameter[0].name, "IV_A");
        assert_eq!(g[0].bausteine[0].parameter[0].typ, "I");
    }

    #[test]
    fn top_text_bleibt_unveraendert_mit_hash_und_einrueckung() {
        let g = gruppen(
            "GROUP ZFG\n  TOP\n    DATA lv TYPE I. # bleibt\n    x = VALUE #( ).\nFUNCTION ZF_A\n",
        );
        assert_eq!(
            g[0].top.as_ref().unwrap(),
            &vec![
                "    DATA lv TYPE I. # bleibt".to_string(),
                "    x = VALUE #( ).".to_string()
            ]
        );
    }

    #[test]
    fn top_text_endet_erst_bei_naechster_function_zeile() {
        let g =
            gruppen("GROUP ZFG\nTOP\n  DATA a TYPE I.\n  TEXT ist hier nur ABAP\nFUNCTION ZF_A\n");
        assert_eq!(g[0].top.as_ref().unwrap().len(), 2);
        assert_eq!(g[0].bausteine[0].name, "ZF_A");
    }

    #[test]
    fn top_entfernt_leere_randzeilen() {
        let g = gruppen("GROUP ZFG\nTOP\n\n  DATA a TYPE I.\n\n\nFUNCTION ZF_A\n");
        assert_eq!(
            g[0].top.as_ref().unwrap(),
            &vec!["  DATA a TYPE I.".to_string()]
        );
    }

    #[test]
    fn gruppe_ohne_bausteine_mit_top_ist_gueltig() {
        let g = gruppen("GROUP ZFG\n  TOP\n    DATA a TYPE I.\n");
        assert!(g[0].bausteine.is_empty());
    }

    #[test]
    fn gruppe_ohne_bausteine_und_ohne_top_ist_fehler() {
        let e = fehler("GROUP ZFG\n  TEXT Nur Kopf\n");
        assert_eq!(e.zeile, 1);
        assert!(e.text.contains("no functions and no TOP"), "{e}");
    }

    #[test]
    fn fm_name_zu_lang_nennt_zeile() {
        let lang = "A".repeat(31);
        let e = fehler(&format!("GROUP ZFG\nFUNCTION {lang}\n"));
        assert_eq!(e.zeile, 2);
        assert!(e.text.contains("longer than 30"), "{e}");
    }

    #[test]
    fn gruppenname_zu_lang_nennt_zeile() {
        let lang = "G".repeat(27);
        let e = fehler(&format!("GROUP {lang}\nFUNCTION ZF_A\n"));
        assert_eq!(e.zeile, 1);
        assert!(e.text.contains("longer than 26"), "{e}");
    }

    #[test]
    fn baustein_name_kollidiert_mit_include_nennt_zeile() {
        let e = fehler("GROUP ZFG\nTOP\nFUNCTION LZFGTOP\n");
        assert_eq!(e.zeile, 3);
        assert!(e.text.contains("collides"), "{e}");
    }

    #[test]
    fn length_angabe_ist_fehler_mit_zeile() {
        let e = fehler("GROUP ZFG\nFUNCTION ZF_A\n  IMPORTING IV_A TYPE C LENGTH 10\n");
        assert_eq!(e.zeile, 3);
        assert!(e.text.contains("LENGTH is not allowed"), "{e}");
    }

    #[test]
    fn typ_ohne_typname_ist_fehler() {
        let e = fehler("GROUP ZFG\nFUNCTION ZF_A\n  IMPORTING IV_A TYPE\n");
        assert_eq!(e.zeile, 3);
        assert!(e.text.contains("expected: IMPORTING"), "{e}");
    }

    #[test]
    fn doppelter_baustein_innerhalb_einer_gruppe_ist_fehler() {
        let e = fehler("GROUP ZFG\nFUNCTION ZF_A\nFUNCTION ZF_A\n");
        assert_eq!(e.zeile, 3);
        assert!(e.text.contains("defined twice"), "{e}");
    }

    #[test]
    fn doppelter_baustein_ueber_gruppen_hinweg_ist_fehler() {
        let e = fehler("GROUP ZFA\nFUNCTION ZF_A\nGROUP ZFB\nFUNCTION ZF_A\n");
        assert_eq!(e.zeile, 4);
        assert!(e.text.contains("defined twice"), "{e}");
    }

    #[test]
    fn doppelte_gruppe_ist_fehler() {
        let e = fehler("GROUP ZFA\nFUNCTION ZF_A\nGROUP ZFA\nFUNCTION ZF_B\n");
        assert_eq!(e.zeile, 3);
    }

    #[test]
    fn baustein_vor_gruppe_ist_fehler() {
        let e = fehler("FUNCTION ZF_A\n");
        assert_eq!(e.zeile, 1);
        assert!(e.text.contains("GROUP"), "{e}");
    }

    #[test]
    fn parameter_vor_baustein_ist_fehler() {
        let e = fehler("GROUP ZFG\n  IMPORTING IV_A TYPE I\n");
        assert_eq!(e.zeile, 2);
        assert!(e.text.contains("FUNCTION"), "{e}");
    }

    #[test]
    fn optional_nur_bei_importing() {
        let e = fehler("GROUP ZFG\nFUNCTION ZF_A\n  EXPORTING EV_A TYPE I OPTIONAL\n");
        assert_eq!(e.zeile, 3);
        assert!(e.text.contains("only allowed for IMPORTING"), "{e}");
    }

    #[test]
    fn doppelter_parametername_im_baustein_ist_fehler() {
        let e =
            fehler("GROUP ZFG\nFUNCTION ZF_A\n  IMPORTING IV_A TYPE I\n  CHANGING IV_A TYPE I\n");
        assert_eq!(e.zeile, 4);
        assert!(e.text.contains("defined twice"), "{e}");
    }

    #[test]
    fn doppelte_ausnahme_ist_fehler() {
        let e = fehler("GROUP ZFG\nFUNCTION ZF_A\n  EXCEPTIONS E1\n  EXCEPTIONS E1\n");
        assert_eq!(e.zeile, 4);
    }

    #[test]
    fn unbekanntes_schluesselwort_ist_fehler() {
        let e = fehler("GROUP ZFG\nFUNCTION ZF_A\n  TABLES IT TYPE I\n");
        assert_eq!(e.zeile, 3);
        assert!(e.text.contains("unknown keyword 'TABLES'"), "{e}");
    }

    #[test]
    fn text_nach_baustein_ist_fehler() {
        let e = fehler("GROUP ZFG\nFUNCTION ZF_A\nTEXT Spaet\n");
        assert_eq!(e.zeile, 3);
        assert!(e.text.contains("before the first FUNCTION"), "{e}");
    }

    #[test]
    fn top_nach_baustein_ist_fehler() {
        let e = fehler("GROUP ZFG\nFUNCTION ZF_A\nTOP\n");
        assert_eq!(e.zeile, 3);
        assert!(e.text.contains("before the first FUNCTION"), "{e}");
    }

    #[test]
    fn keine_gruppe_ist_fehler_ohne_zeile() {
        let e = fehler("# nur Kommentar\n");
        assert_eq!(e.zeile, 0);
        assert!(e.text.contains("no GROUP"), "{e}");
    }

    #[test]
    fn bom_und_crlf_werden_akzeptiert() {
        let g = gruppen("\u{feff}GROUP ZFG\r\n  TEXT Hilfen\r\nFUNCTION ZF_A\r\n");
        assert_eq!(g[0].name, "ZFG");
        assert_eq!(g[0].text.as_deref(), Some("Hilfen"));
        assert_eq!(g[0].bausteine[0].name, "ZF_A");
    }

    #[test]
    fn xml_tag_reihenfolge_ist_kanonisch() {
        let g = gruppen(
            "GROUP ZFG\nFUNCTION ZF_A\n  EXCEPTIONS E1\n  CHANGING C TYPE I\n  IMPORTING I TYPE I\n  EXPORTING E TYPE I\n",
        );
        let xml = fugr_xml(&g[0]);
        let pos = |tag: &str| xml.find(tag).unwrap_or_else(|| panic!("{tag} fehlt"));
        assert!(pos("<FUNCNAME>") < pos("<IMPORT>"));
        assert!(pos("<IMPORT>") < pos("<CHANGING>"));
        assert!(pos("<CHANGING>") < pos("<EXPORT>"));
        assert!(pos("<EXPORT>") < pos("<EXCEPTION>"));
    }

    #[test]
    fn xml_innerhalb_rsimp_steht_optional_vor_typ() {
        let g = gruppen("GROUP ZFG\nFUNCTION ZF_A\n  IMPORTING IV_B TYPE I OPTIONAL\n");
        let xml = fugr_xml(&g[0]);
        assert!(xml.contains(
            "      <RSIMP>\n       <PARAMETER>IV_B</PARAMETER>\n       <OPTIONAL>X</OPTIONAL>\n       <TYP>I</TYP>\n      </RSIMP>\n"
        ), "{xml}");
    }

    #[test]
    fn xml_ausnahmen_form_rsexc_mit_exception_im_satz() {
        let g = gruppen("GROUP ZFG\nFUNCTION ZF_A\n  EXCEPTIONS E1 E2\n");
        let xml = fugr_xml(&g[0]);
        assert!(xml.contains(
            "     <EXCEPTION>\n      <RSEXC>\n       <EXCEPTION>E1</EXCEPTION>\n      </RSEXC>\n      <RSEXC>\n       <EXCEPTION>E2</EXCEPTION>\n      </RSEXC>\n     </EXCEPTION>\n"
        ), "{xml}");
    }

    #[test]
    fn xml_schreibt_fugr_kopf_und_includes() {
        let g = gruppen(BEISPIEL);
        let xml = fugr_xml(&g[0]);
        assert!(xml.contains("<AREAT>Versandhilfen</AREAT>\n"));
        assert!(xml
            .contains("    <SOBJ_NAME>LZFGTOP</SOBJ_NAME>\n    <SOBJ_NAME>SAPLZFG</SOBJ_NAME>\n"));
        assert!(xml.starts_with(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<abapGit version=\"v1.0.0\" serializer=\"LCL_OBJECT_FUGR\" serializer_version=\"v1.0.0\">\n"
        ));
        assert!(xml.contains("<RSIMP>\n       <PARAMETER>IV_B</PARAMETER>\n       <OPTIONAL>X</OPTIONAL>\n       <TYP>I</TYP>\n"));
        assert!(xml.contains("       <EXCEPTION>NOT_FOUND</EXCEPTION>\n"));
    }

    #[test]
    fn xml_leerwerte_werden_nicht_geschrieben() {
        let g = gruppen("GROUP ZFG\n  TOP\n    DATA a TYPE I.\n");
        let xml = fugr_xml(&g[0]);
        assert!(!xml.contains("AREAT"), "{xml}");
        assert!(!xml.contains("FUNCTIONS"), "{xml}");
        assert!(!xml.contains("REFERENCE"), "{xml}");
        assert!(!xml.contains("OPTIONAL"), "{xml}");

        let g = gruppen("GROUP ZFG\nFUNCTION ZF_A\n  EXCEPTIONS E1\n");
        let xml = fugr_xml(&g[0]);
        assert!(!xml.contains("<IMPORT>"), "{xml}");
        assert!(!xml.contains("<EXPORT>"), "{xml}");
        assert!(!xml.contains("<CHANGING>"), "{xml}");
        assert!(xml.contains("<EXCEPTION>\n"), "{xml}");
    }

    #[test]
    fn xml_ohne_bom_mit_lf_und_abschluss() {
        let g = gruppen(BEISPIEL);
        let bytes = fugr_xml(&g[0]).into_bytes();
        assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        assert!(!bytes.contains(&b'\r'));
        assert!(bytes.ends_with(b"</abapGit>\n"));
    }

    #[test]
    fn xml_kurztext_wird_escaped() {
        let g = gruppen("GROUP ZFG\n  TEXT A & B <C>\n  TOP\n");
        assert!(fugr_xml(&g[0]).contains("<AREAT>A &amp; B &lt;C&gt;</AREAT>"));
    }

    #[test]
    fn dateinamen_sind_klein_und_in_eingabereihenfolge() {
        let d = dateien(&gruppen(BEISPIEL));
        let namen: Vec<&str> = d.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(
            namen,
            vec![
                "zfg.fugr.xml",
                "zfg.fugr.saplzfg.abap",
                "zfg.fugr.lzfgtop.abap",
                "zfg.fugr.zf_add.abap",
                "zfg.fugr.zf_inc.abap",
            ]
        );
    }

    #[test]
    fn baustein_datei_hat_function_kommentarblock_leerzeile_und_endfunction() {
        let g = gruppen(BEISPIEL);
        let inhalt = baustein_abap(&g[0].bausteine[0]);
        let trenn = format!("*\"{}", "-".repeat(68));
        let erwartet = format!(
            "FUNCTION ZF_ADD .\n{trenn}\n*\"*\"Local Interface:\n*\"  IMPORTING\n*\"     REFERENCE(IV_A) TYPE  I\n*\"     REFERENCE(IV_B) TYPE  I OPTIONAL\n*\"  EXPORTING\n*\"     REFERENCE(EV_SUM) TYPE  I\n*\"  CHANGING\n*\"     REFERENCE(CV_X) TYPE  I\n*\"  EXCEPTIONS\n*\"      NOT_FOUND\n{trenn}\n\nENDFUNCTION.\n"
        );
        assert_eq!(inhalt, erwartet);
    }

    #[test]
    fn kommentarblock_richtungen_in_der_reihenfolge_import_export_changing_exception() {
        let g = gruppen(
            "GROUP ZFG\nFUNCTION ZF_A\n  CHANGING C TYPE I\n  EXCEPTIONS E1\n  EXPORTING E TYPE I\n  IMPORTING I TYPE I\n",
        );
        let block = schnittstelle_kommentar(&g[0].bausteine[0]);
        let pos = |text: &str| {
            block
                .find(text)
                .unwrap_or_else(|| panic!("{text} fehlt in {block}"))
        };
        assert!(pos("*\"  IMPORTING") < pos("*\"  EXPORTING"));
        assert!(pos("*\"  EXPORTING") < pos("*\"  CHANGING"));
        assert!(pos("*\"  CHANGING") < pos("*\"  EXCEPTIONS"));
    }

    #[test]
    fn kommentarblock_zeilen_beginnen_alle_mit_stern_anfuehrungszeichen() {
        let g = gruppen(BEISPIEL);
        let block = schnittstelle_kommentar(&g[0].bausteine[0]);
        assert!(!block.is_empty());
        for zeile in block.lines() {
            assert!(
                zeile.starts_with("*\""),
                "Zeile ohne *\" am Anfang: {zeile}"
            );
        }
    }

    #[test]
    fn kommentarblock_trennzeile_ist_oben_und_unten_gleich_lang_70_zeichen() {
        let g = gruppen(BEISPIEL);
        let block = schnittstelle_kommentar(&g[0].bausteine[0]);
        let zeilen: Vec<&str> = block.lines().collect();
        assert_eq!(zeilen.first(), zeilen.last());
        assert_eq!(zeilen[0].len(), 70);
        assert!(zeilen[0].starts_with("*\"-"));
    }

    #[test]
    fn kommentarblock_value_mit_zwei_leerzeichen_nach_type_und_optional_mit_einem_davor() {
        let g = gruppen("GROUP ZFG\nFUNCTION ZF_A\n  IMPORTING VALUE IV_B TYPE CHAR10 OPTIONAL\n");
        let block = schnittstelle_kommentar(&g[0].bausteine[0]);
        assert!(
            block.contains("*\"     VALUE(IV_B) TYPE  CHAR10 OPTIONAL\n"),
            "{block}"
        );
    }

    #[test]
    fn kommentarblock_ohne_value_steht_reference() {
        let g = gruppen("GROUP ZFG\nFUNCTION ZF_A\n  CHANGING CV_R TYPE I\n");
        let block = schnittstelle_kommentar(&g[0].bausteine[0]);
        assert!(
            block.contains("*\"     REFERENCE(CV_R) TYPE  I\n"),
            "{block}"
        );
        assert!(!block.contains("VALUE("), "{block}");
    }

    #[test]
    fn kommentarblock_reference_am_ende_bleibt_reference_und_xml_kennzeichen_bleibt() {
        let g = gruppen("GROUP ZFG\nFUNCTION ZF_A\n  CHANGING CV_R TYPE I REFERENCE\n");
        let block = schnittstelle_kommentar(&g[0].bausteine[0]);
        assert!(
            block.contains("*\"     REFERENCE(CV_R) TYPE  I\n"),
            "{block}"
        );
        assert!(fugr_xml(&g[0]).contains("<REFERENCE>X</REFERENCE>"));
    }

    #[test]
    fn value_direkt_nach_der_richtung_setzt_den_wert() {
        let g = gruppen(
            "GROUP ZFG\nFUNCTION ZF_A\n  EXPORTING VALUE EV_X TYPE I\n  CHANGING CV_Y TYPE I\n",
        );
        let parameter = &g[0].bausteine[0].parameter;
        assert_eq!(parameter[0].name, "EV_X");
        assert!(parameter[0].wert);
        assert!(!parameter[1].wert);
        assert!(!parameter[0].referenz);
    }

    #[test]
    fn value_als_parametername_bleibt_ein_name() {
        let g = gruppen("GROUP ZFG\nFUNCTION ZF_A\n  IMPORTING VALUE TYPE I\n");
        let parameter = &g[0].bausteine[0].parameter[0];
        assert_eq!(parameter.name, "VALUE");
        assert!(!parameter.wert);
    }

    #[test]
    fn value_und_reference_zusammen_ist_fehler_mit_zeile() {
        let f = fehler("GROUP ZFG\nFUNCTION ZF_A\n  IMPORTING VALUE IV TYPE I REFERENCE\n");
        assert_eq!(f.zeile, 3);
        assert!(f.text.contains("cannot be combined"), "{f}");
    }

    #[test]
    fn value_nach_dem_typ_ist_fehler() {
        let f = fehler("GROUP ZFG\nFUNCTION ZF_A\n  IMPORTING IV TYPE I VALUE\n");
        assert_eq!(f.zeile, 3);
        assert!(f.text.contains("unexpected 'VALUE'"), "{f}");
    }

    #[test]
    fn value_ohne_name_ist_fehler_mit_erwartetem_format() {
        let f = fehler("GROUP ZFG\nFUNCTION ZF_A\n  IMPORTING VALUE\n");
        assert_eq!(f.zeile, 3);
        assert!(f.text.contains("[VALUE] <parameter> TYPE"), "{f}");
    }

    #[test]
    fn kommentarblock_ausnahmen_mit_sechs_leerzeichen_unter_exceptions() {
        let g = gruppen("GROUP ZFG\nFUNCTION ZF_A\n  EXCEPTIONS NOT_FOUND\n");
        let block = schnittstelle_kommentar(&g[0].bausteine[0]);
        assert!(
            block.contains("*\"  EXCEPTIONS\n*\"      NOT_FOUND\n"),
            "{block}"
        );
    }

    #[test]
    fn kommentarblock_ohne_parameter_nur_rahmen_und_local_interface() {
        // Annahme: Ohne Parameter steht trotzdem der Block mit Rahmen. Der Export belegt das nicht.
        let g = gruppen("GROUP ZFG\nFUNCTION ZF_A\n");
        let block = schnittstelle_kommentar(&g[0].bausteine[0]);
        let trenn = format!("*\"{}", "-".repeat(68));
        assert_eq!(block, format!("{trenn}\n*\"*\"Local Interface:\n{trenn}\n"));
    }

    #[test]
    fn saplz_bindet_top_und_uxx_ein() {
        let g = gruppen(BEISPIEL);
        assert_eq!(saplz_abap(&g[0]), "INCLUDE LZFGTOP.\nINCLUDE LZFGUXX.\n");
    }

    #[test]
    fn top_datei_beginnt_mit_function_pool_und_enthaelt_text_unveraendert() {
        let g = gruppen(BEISPIEL);
        assert_eq!(
            top_abap(&g[0]),
            "FUNCTION-POOL ZFG.\n    DATA gv_count TYPE I.\n"
        );
    }

    #[test]
    fn top_datei_ohne_top_abschnitt_ist_nur_der_kopf() {
        let g = gruppen("GROUP ZFG\nFUNCTION ZF_A\n");
        assert_eq!(top_abap(&g[0]), "FUNCTION-POOL ZFG.\n");
    }

    #[test]
    fn schreiben_ohne_force_bricht_vor_dem_schreiben_ab() {
        let ordner = temp_ordner("ohne_force");
        fs::write(ordner.join("zfg.fugr.zf_add.abap"), "ALT").unwrap();
        let d = dateien(&gruppen(BEISPIEL));
        let e = schreibe_dateien(&ordner, &d, false).expect_err("muss abbrechen");
        assert!(e.contains("already exists"), "{e}");
        assert!(!ordner.join("zfg.fugr.xml").exists());
        assert_eq!(
            fs::read_to_string(ordner.join("zfg.fugr.zf_add.abap")).unwrap(),
            "ALT"
        );
        let _ = fs::remove_dir_all(&ordner);
    }

    #[test]
    fn schreiben_mit_force_ueberschreibt_rumpf() {
        let ordner = temp_ordner("mit_force");
        fs::write(ordner.join("zfg.fugr.zf_add.abap"), "ALT").unwrap();
        let d = dateien(&gruppen(BEISPIEL));
        let geschrieben = schreibe_dateien(&ordner, &d, true).expect("mit force gültig");
        assert_eq!(geschrieben.len(), d.len());
        assert_eq!(
            fs::read_to_string(ordner.join("zfg.fugr.zf_add.abap")).unwrap(),
            baustein_abap(&gruppen(BEISPIEL)[0].bausteine[0])
        );
        let _ = fs::remove_dir_all(&ordner);
    }

    fn tabellen_parameter(name: &str, typ: &str, struktur: bool, optional: bool) -> Parameter {
        Parameter {
            name: name.to_string(),
            richtung: Richtung::Tabellen,
            typ: typ.to_string(),
            referenz: false,
            wert: false,
            optional,
            struktur,
            zeile: 0,
        }
    }

    #[test]
    fn tables_mit_dbstruct_schreibt_rstbl_mit_dbstruct() {
        let baustein = Baustein {
            name: "DDIF_X".to_string(),
            parameter: vec![tabellen_parameter("DFIES_TAB", "DFIES", true, true)],
            ausnahmen: Vec::new(),
            zeile: 0,
        };
        let xml = fugr_xml(&Gruppe {
            name: "SDIF".to_string(),
            text: None,
            top: None,
            bausteine: vec![baustein],
            zeile: 0,
        });
        assert!(
            xml.contains(
                "     <TABLES>\n      <RSTBL>\n       <PARAMETER>DFIES_TAB</PARAMETER>\n       <DBSTRUCT>DFIES</DBSTRUCT>\n       <OPTIONAL>X</OPTIONAL>\n      </RSTBL>\n     </TABLES>\n"
            ),
            "{xml}"
        );
        assert!(!xml.contains("<TYP>DFIES</TYP>"));
    }

    #[test]
    fn tables_mit_tabellentyp_schreibt_typ_statt_dbstruct() {
        let baustein = Baustein {
            name: "ZF_T".to_string(),
            parameter: vec![tabellen_parameter("IT_X", "ZTT_X", false, false)],
            ausnahmen: Vec::new(),
            zeile: 0,
        };
        let xml = baustein_xml_text(&baustein);
        assert!(
            xml.contains("<RSTBL>\n       <PARAMETER>IT_X</PARAMETER>\n       <TYP>ZTT_X</TYP>"),
            "{xml}"
        );
        assert!(!xml.contains("DBSTRUCT"));
    }

    /// `FUNCTIONS`-Eintrag eines einzelnen Bausteins als Text, für die Tests.
    fn baustein_xml_text(baustein: &Baustein) -> String {
        let mut s = String::new();
        baustein_xml(&mut s, baustein);
        s
    }
}
