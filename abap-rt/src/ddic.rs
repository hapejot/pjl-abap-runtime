//! DDIC-Definitionen aus einem abapGit-Export: Strukturen (TABL), Datenelemente (DTEL), Domänen (DOMA)
//! und Tabellentypen (TTYP).
//!
//! Abgebildet werden `CHAR`, `NUMC`, `ACCP`, `CLNT`, `LANG`, `CUKY`, `UNIT`, `DATS`, `TIMS`, `INT4`, `STRG`,
//! `DEC` (FR-007 Stufe 1), `RAW` mit der Länge in Bytes (FR-014 Stufe 2) und `INT1`, `INT2`, `INT8` mit der Länge
//! in Stellen (FR-031, O8). Jeder andere Typ (`CURR`, `QUAN`, `FLTP`, `RAWSTRING`, ...) wird als `DdicType::Unsupported` mit Grund gespeichert. Die Struktur bleibt erhalten;
//! der Übersetzer meldet den Fehler erst, wenn der Typ benutzt wird (mit Typ- und Feldname).
//! `.INCLUDE` wird flach an der Stelle des Includes aufgelöst (FR-007 Stufe 2). Tabellentypen mit
//! Zeilenart Struktur und Standardzugriff werden übernommen; andere Tabellentypen sind nicht unterstützt.
//!
//! Das Modul liegt in `abap-rt` (FR-031, FR-030 Stufe 3b, Schritt 1), damit der Compiler und die Laufzeit denselben
//! Leser nutzen. Es hängt nur von der Standardbibliothek ab. Die Schnittstellen der Remote-Bausteine (`XmlFunction`)
//! stehen hier, weil `Ddic` sie hält. Ihr Leser (`fugr_xml`) bleibt im Compiler.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Typ eines DDIC-Felds, soweit der Compiler ihn abbildet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DdicType {
    /// Zeichenfeld fester Länge (CHAR, CLNT, LANG, CUKY, UNIT)
    Char(usize),
    /// Ziffernfeld (NUMC, ACCP): Zeichenfeld fester Länge mit Ziffern, Dynpro-Typ `n`
    Numc(usize),
    /// Datum (DATS): 8 Zeichen, Initialwert `00000000` (FR-011)
    Date,
    /// Uhrzeit (TIMS): 6 Zeichen
    Time,
    /// 4-Byte-Ganzzahl (INT4)
    Int,
    /// 1-Byte-Ganzzahl (INT1), Länge in Stellen (LENG) 3. Belegt auf h20 (DD04L, `DATATYPE INT1`).
    Int1,
    /// 2-Byte-Ganzzahl (INT2), Länge in Stellen (LENG) 5. Belegt auf h20 (Datenelement LONG_LEN).
    Int2,
    /// 8-Byte-Ganzzahl (INT8), Länge in Stellen (LENG) 19. Belegt auf h20 (DD04L, `DATATYPE INT8`).
    Int8,
    /// Variable Zeichenkette (STRG)
    Str,
    /// Bytefeld fester Länge (RAW): Länge in Bytes (LENG). Belegt auf h20: GUID_16 hat `DATATYPE RAW`, `LENG 000016`.
    Raw(usize),
    /// Gepackte Dezimalzahl (DEC): Bytezahl (INTLEN), Ziffernzahl (LENG, einschließlich Nachkommastellen) und
    /// Nachkommastellen (DECIMALS). Die Ziffernzahl ist nötig, weil LENG 10 und 11 beide 6 Bytes ergeben (FR-031, O1).
    Packed {
        bytes: usize,
        digits: usize,
        scale: usize,
    },
    /// Typ, den abapc nicht abbildet. Der Text ist der Grund ohne Namen, z. B.
    /// `has DDIC type FLTP, which is not supported yet`.
    Unsupported(String),
}

/// Tabellentyp (TTYP). Nur Standardtabellen mit einer Struktur als Zeilentyp sind abgebildet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableType {
    /// Standardtabelle mit diesem Zeilentyp (Name in Kleinbuchstaben)
    Standard { row: String },
    /// Nicht abgebildet, Grund als Text (ohne Namen)
    Unsupported(String),
}

/// Konvertierungsroutinen, die `abapc` und `abap-rt` kennen (FR-005 Stufe 1). Eine andere Routine in einer
/// Domäne ist ein Übersetzungsfehler, wenn ein Feld mit dem Datenelement deklariert wird.
pub const SUPPORTED_CONVERSION_ROUTINES: &[&str] = &["ALPHA", "DATUM"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ddic {
    /// Strukturen (Name in Kleinbuchstaben) mit ihren Feldern in Reihenfolge. INCLUDE ist aufgelöst.
    /// Ein nicht abbildbares Feld steht mit `DdicType::Unsupported` in der Liste.
    pub structs: Vec<(String, Vec<(String, DdicType)>)>,
    /// Schlüsselfelder je Struktur (Name in Kleinbuchstaben), in der Feldreihenfolge der Struktur. Ein Feld ist
    /// Schlüssel, wenn seine Zeile `KEYFLAG = X` hat. Das gilt auch für die Felder eines `.INCLUDE`, dessen Zeile
    /// als Schlüssel markiert ist. Strukturen ohne Schlüssel fehlen in der Liste.
    pub keys: Vec<(String, Vec<String>)>,
    /// Elementare Typen (Datenelemente) in Kleinbuchstaben
    pub elements: Vec<(String, DdicType)>,
    /// Konvertierungsroutinen (CONVEXIT der Domäne, FR-005): Datenelement in Kleinbuchstaben, Routine in
    /// Großbuchstaben, z. B. `("zkonv_nr", "ALPHA")`. Nur Elemente mit einer Domäne, die eine Routine hat.
    pub conversions: Vec<(String, String)>,
    /// Tabellentypen (Name in Kleinbuchstaben)
    pub table_types: Vec<(String, TableType)>,
    /// Objekte, die gar nicht lesbar waren, mit Grund. Nicht abbildbare Typen stehen dagegen mit
    /// `Unsupported` in den Listen und werden erst beim Gebrauch gemeldet.
    pub skipped: Vec<String>,
    /// Schnittstellen von Remote-Bausteinen aus `*.fugr.xml` im DDIC-Ordner (FR-030, Stufe 1). Jeder Eintrag ist ein
    /// Baustein aus dem Abschnitt `FUNCTIONS`, ohne Quelltext. `from_files` füllt sie nicht; sie kommen aus
    /// `project::merge_sources` des Compilers.
    pub functions: Vec<XmlFunction>,
}

/// Abbildung eines DDIC-Datentyps auf einen Compilertyp. `block` ist der XML-Abschnitt mit LENG,
/// DECIMALS und (bei Feldern aus DD03P) INTLEN.
fn base_type(block: &str, datatype: &str) -> DdicType {
    let leng = leng(block);
    match datatype {
        "CHAR" | "CLNT" | "LANG" | "CUKY" | "UNIT" => DdicType::Char(leng),
        "NUMC" | "ACCP" => DdicType::Numc(leng),
        "DATS" => DdicType::Date,
        "TIMS" => DdicType::Time,
        "STRG" => DdicType::Str,
        "INT4" => DdicType::Int,
        "INT1" => DdicType::Int1,
        "INT2" => DdicType::Int2,
        "INT8" => DdicType::Int8,
        "RAW" => DdicType::Raw(leng),
        "DEC" => {
            // Länge in Ziffern (LENG); INTLEN ist die Bytezahl, sonst gilt LENG / 2 + 1.
            let bytes = xml_value(block, "INTLEN")
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|n| *n > 0)
                .unwrap_or(leng / 2 + 1);
            let scale = xml_value(block, "DECIMALS")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            DdicType::Packed {
                bytes,
                digits: leng,
                scale,
            }
        }
        "" => DdicType::Unsupported("has no data type in the export".into()),
        other => {
            DdicType::Unsupported(format!("has DDIC type {other}, which is not supported yet"))
        }
    }
}

fn leng(block: &str) -> usize {
    xml_value(block, "LENG")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// Ein Feld oder ein `.INCLUDE` in der Reihenfolge der TABL-Datei, vor der Auflösung der Includes.
#[derive(Debug, Clone)]
enum RawComp {
    /// Feld mit Name, Typ und Schlüssel-Kennzeichen (`KEYFLAG`)
    Field(String, DdicType, bool),
    /// Name der eingebundenen Struktur (Kleinbuchstaben) und Schlüssel-Kennzeichen der Include-Zeile
    Include(String, bool),
}

/// Ein Feldeintrag aus DD03P. Ein Include steht in `PRECFIELD` (Strukturname) und hat `FIELDNAME` `.INCLUDE`.
fn raw_component(block: &str, elements: &BTreeMap<String, DdicType>) -> RawComp {
    let field = xml_value(block, "FIELDNAME").unwrap_or_default();
    let key = xml_value(block, "KEYFLAG").as_deref() == Some("X");
    if field.starts_with('.') || xml_value(block, "COMPTYPE").as_deref() == Some("S") {
        let target = xml_value(block, "PRECFIELD").unwrap_or_default();
        return RawComp::Include(target.to_lowercase(), key);
    }
    let datatype = xml_value(block, "DATATYPE").unwrap_or_default();
    let ty = if datatype.is_empty() {
        let rollname = xml_value(block, "ROLLNAME").unwrap_or_default();
        match elements.get(&rollname.to_lowercase()) {
            Some(t) => t.clone(),
            None => DdicType::Unsupported(format!(
                "refers to data element {}, which is not in the export",
                rollname.to_uppercase()
            )),
        }
    } else {
        base_type(block, &datatype)
    };
    RawComp::Field(field.to_lowercase(), ty, key)
}

/// Löst die Komponenten einer Struktur auf. Ein Include wird an seiner Stelle flach eingefügt; Includes von
/// Includes werden rekursiv aufgelöst. `stack` hält die gerade aufgelösten Strukturen (Zyklenprüfung).
/// Jedes Feld trägt sein Schlüssel-Kennzeichen; die Felder eines als Schlüssel markierten Includes sind Schlüssel.
fn flatten(
    name: &str,
    raw: &BTreeMap<String, Vec<RawComp>>,
    stack: &mut Vec<String>,
) -> Vec<(String, DdicType, bool)> {
    stack.push(name.to_string());
    let mut fields = Vec::new();
    for comp in raw.get(name).map(Vec::as_slice).unwrap_or_default() {
        match comp {
            RawComp::Field(field, ty, key) => fields.push((field.clone(), ty.clone(), *key)),
            RawComp::Include(inner, key) => {
                let upper = inner.to_uppercase();
                if stack.contains(inner) {
                    fields.push((
                        inner.clone(),
                        DdicType::Unsupported(format!("includes {upper}, which includes itself")),
                        *key,
                    ));
                } else if raw.contains_key(inner) {
                    fields.extend(
                        flatten(inner, raw, stack)
                            .into_iter()
                            .map(|(field, ty, inner_key)| (field, ty, inner_key || *key)),
                    );
                } else {
                    fields.push((
                        inner.clone(),
                        DdicType::Unsupported(format!(
                            "includes {upper}, which is not in the export"
                        )),
                        *key,
                    ));
                }
            }
        }
    }
    stack.pop();
    fields
}

/// Baut das DDIC aus den XML-Dateien eines Exports: `(Pfad, Inhalt)`.
pub fn from_files(files: &[(String, String)]) -> Ddic {
    let mut domains: BTreeMap<String, DdicType> = BTreeMap::new();
    let mut domain_exits: BTreeMap<String, String> = BTreeMap::new();
    let mut elements: BTreeMap<String, DdicType> = BTreeMap::new();
    let mut conversions: BTreeMap<String, String> = BTreeMap::new();

    // Domänen: Datentyp, Länge und Konvertierungsroutine (CONVEXIT, z. B. ALPHA)
    for (_, xml) in files.iter().filter(|(p, _)| p.ends_with(".doma.xml")) {
        let Some(block) = xml_blocks(xml, "DD01V").first().copied() else {
            continue;
        };
        let name = xml_value(block, "DOMNAME")
            .unwrap_or_default()
            .to_lowercase();
        let datatype = xml_value(block, "DATATYPE").unwrap_or_default();
        if let Some(exit) = xml_value(block, "CONVEXIT").filter(|e| !e.trim().is_empty()) {
            domain_exits.insert(name.clone(), exit.trim().to_uppercase());
        }
        domains.insert(name, base_type(block, &datatype));
    }

    // Datenelemente: direkter Datentyp oder über die Domäne
    for (_, xml) in files.iter().filter(|(p, _)| p.ends_with(".dtel.xml")) {
        let Some(block) = xml_blocks(xml, "DD04V").first().copied() else {
            continue;
        };
        let name = xml_value(block, "ROLLNAME")
            .unwrap_or_default()
            .to_lowercase();
        let datatype = xml_value(block, "DATATYPE").unwrap_or_default();
        let dom_raw = xml_value(block, "DOMNAME").unwrap_or_default();
        let dom = dom_raw.to_lowercase();
        if let Some(exit) = domain_exits.get(&dom) {
            conversions.insert(name.clone(), exit.clone());
        }
        let ty = if datatype.is_empty() {
            match domains.get(&dom) {
                Some(t) => t.clone(),
                None => DdicType::Unsupported(format!(
                    "refers to domain {}, which is not in the export",
                    dom_raw.to_uppercase()
                )),
            }
        } else {
            base_type(block, &datatype)
        };
        elements.insert(name, ty);
    }

    // Strukturen: Rohkomponenten einsammeln, Includes danach auflösen (Reihenfolge der Datei bleibt erhalten)
    let mut raw_structs: BTreeMap<String, Vec<RawComp>> = BTreeMap::new();
    for (_fname, xml) in files.iter().filter(|(p, _)| p.ends_with(".tabl.xml")) {
        let Some(head) = xml_blocks(xml, "DD02V").first().copied() else {
            continue;
        };
        let name = xml_value(head, "TABNAME")
            .unwrap_or_default()
            .to_lowercase();
        let comps = xml_blocks(xml, "DD03P")
            .into_iter()
            .map(|block| raw_component(block, &elements))
            .collect();
        raw_structs.insert(name, comps);
    }
    let mut structs = Vec::new();
    let mut keys = Vec::new();
    for name in raw_structs.keys() {
        let flat = flatten(name, &raw_structs, &mut Vec::new());
        if !flat.is_empty() {
            let key_fields: Vec<String> = flat
                .iter()
                .filter(|(_, _, key)| *key)
                .map(|(field, _, _)| field.clone())
                .collect();
            if !key_fields.is_empty() {
                keys.push((name.clone(), key_fields));
            }
            let fields = flat.into_iter().map(|(field, ty, _)| (field, ty)).collect();
            structs.push((name.clone(), fields));
        }
    }

    // Tabellentypen: nur Zeilenart Struktur mit Standardzugriff (ACCESSMODE T). Der Zeilentyp wird beim
    // Übersetzen aufgelöst, weil er eine Struktur oder ein Datenelement des Exports sein muss.
    let mut table_types = Vec::new();
    for (_, xml) in files.iter().filter(|(p, _)| p.ends_with(".ttyp.xml")) {
        let Some(block) = xml_blocks(xml, "DD40V").first().copied() else {
            continue;
        };
        let name = xml_value(block, "TYPENAME")
            .unwrap_or_default()
            .to_lowercase();
        let row = xml_value(block, "ROWTYPE")
            .unwrap_or_default()
            .to_lowercase();
        let rowkind = xml_value(block, "ROWKIND").unwrap_or_default();
        let access = xml_value(block, "ACCESSMODE").unwrap_or_default();
        let ty = if rowkind != "S" {
            TableType::Unsupported(format!(
                "has row kind {rowkind}, which is not supported yet"
            ))
        } else if access != "T" {
            TableType::Unsupported(format!(
                "has table access mode {access}, which is not supported yet"
            ))
        } else {
            TableType::Standard { row }
        };
        table_types.push((name, ty));
    }

    Ddic {
        structs,
        keys,
        elements: elements.into_iter().collect(),
        conversions: conversions.into_iter().collect(),
        table_types,
        skipped: Vec::new(),
        functions: Vec::new(),
    }
}

/// Zerlegt einen XML-Text in die Blöcke mit dem Tag `tag`, ohne die Tags selbst. Verschachtelung desselben Tags wird
/// nicht unterschieden; abapGit schreibt sie nicht.
pub fn xml_blocks<'a>(xml: &'a str, tag: &str) -> Vec<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut blocks = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find(&open) {
        let content = &rest[start + open.len()..];
        let Some(end) = content.find(&close) else {
            break;
        };
        blocks.push(&content[..end]);
        rest = &content[end + close.len()..];
    }
    blocks
}

/// Text des ersten Elements `tag` im Block, in Großbuchstaben und ohne umgebenden Leerraum. `None`, wenn das Element
/// fehlt oder leer ist.
pub fn xml_value(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&close)? + start;
    let value = block[start..end].trim();
    (!value.is_empty()).then(|| value.to_uppercase())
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
    pub fn keyword(self) -> &'static str {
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

/// Ist der Dateiname eine DDIC-Datei des abapGit-Exports (TABL, DTEL, DOMA, TTYP)?
pub fn is_ddic_file(name: &str) -> bool {
    name.ends_with(".tabl.xml")
        || name.ends_with(".dtel.xml")
        || name.ends_with(".doma.xml")
        || name.ends_with(".ttyp.xml")
}

/// DDIC-XML-Dateien unmittelbar in einem Verzeichnis, mit Fundstelle (Pfad) und Text. Sortiert nach Dateiname.
pub fn dir_files(dir: &Path) -> Result<Vec<(String, String)>, String> {
    xml_files_in(dir, is_ddic_file)
}

/// DDIC-Definitionen aus einem Verzeichnis mit abapGit-XML-Dateien. Nur die Dateien unmittelbar in diesem Verzeichnis.
pub fn load_dir(dir: &Path) -> Result<Ddic, String> {
    Ok(from_files(&dir_files(dir)?))
}

/// XML-Dateien unmittelbar in einem Verzeichnis, die `keep` annimmt, mit Fundstelle (Pfad) und Text. Sortiert nach
/// Pfad. Lesefehler nennen den Pfad.
pub fn xml_files_in(dir: &Path, keep: fn(&str) -> bool) -> Result<Vec<(String, String)>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| keep(&p.to_string_lossy()))
        .collect();
    paths.sort();
    let mut files = Vec::new();
    for path in paths {
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        files.push((path.to_string_lossy().to_string(), text));
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABL: &str = "<DD02V><TABNAME>ZT</TABNAME></DD02V>\
<DD03P_TABLE><DD03P><FIELDNAME>MANDT</FIELDNAME><ROLLNAME>MANDT</ROLLNAME></DD03P>\
<DD03P><FIELDNAME>MENGE</FIELDNAME><ROLLNAME>ZMENGE</ROLLNAME></DD03P>\
<DD03P><FIELDNAME>NAME</FIELDNAME><DATATYPE>CHAR</DATATYPE><LENG>000020</LENG></DD03P></DD03P_TABLE>";

    /// Ein Datenelement mit direktem Datentyp, als Datei des Exports.
    fn dtel(name: &str, datatype: &str, leng: &str) -> (String, String) {
        (
            format!("{}.dtel.xml", name.to_lowercase()),
            format!(
                "<DD04V><ROLLNAME>{name}</ROLLNAME><DATATYPE>{datatype}</DATATYPE><LENG>{leng}</LENG></DD04V>"
            ),
        )
    }

    /// Eine Struktur mit einer Zeile je Komponente (XML-Ausschnitt).
    fn tabl(name: &str, rows: &str) -> (String, String) {
        (
            format!("{}.tabl.xml", name.to_lowercase()),
            format!("<DD02V><TABNAME>{name}</TABNAME></DD02V><DD03P_TABLE>{rows}</DD03P_TABLE>"),
        )
    }

    fn field(name: &str, datatype: &str, leng: &str) -> String {
        format!(
            "<DD03P><FIELDNAME>{name}</FIELDNAME><DATATYPE>{datatype}</DATATYPE><LENG>{leng}</LENG></DD03P>"
        )
    }

    fn include(target: &str) -> String {
        format!(
            "<DD03P><FIELDNAME>.INCLUDE</FIELDNAME><PRECFIELD>{target}</PRECFIELD><COMPTYPE>S</COMPTYPE></DD03P>"
        )
    }

    fn struct_fields(d: &Ddic, name: &str) -> Vec<(String, DdicType)> {
        d.structs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, f)| f.clone())
            .unwrap_or_else(|| panic!("structure {name} missing: {:?}", d.structs))
    }

    #[test]
    fn struct_with_char_and_element_fields() {
        let files = vec![
            ("zt.tabl.xml".into(), TABL.to_string()),
            (
                "zmenge.dtel.xml".into(),
                "<DD04V><ROLLNAME>ZMENGE</ROLLNAME><DATATYPE>INT4</DATATYPE><LENG>000010</LENG></DD04V>".into(),
            ),
            (
                "mandt.dtel.xml".into(),
                "<DD04V><ROLLNAME>MANDT</ROLLNAME><DATATYPE>CLNT</DATATYPE><LENG>000003</LENG></DD04V>".into(),
            ),
        ];
        let d = from_files(&files);
        assert!(d.skipped.is_empty(), "{:?}", d.skipped);
        let (name, fields) = &d.structs[0];
        assert_eq!(name, "zt");
        assert_eq!(
            fields,
            &vec![
                ("mandt".to_string(), DdicType::Char(3)),
                ("menge".to_string(), DdicType::Int),
                ("name".to_string(), DdicType::Char(20)),
            ]
        );
    }

    #[test]
    fn unsupported_field_keeps_struct_and_marks_the_component() {
        // FR-007: die Struktur bleibt, nur das Feld ist nicht abbildbar. Der Fehler kommt beim Gebrauch.
        let tabl = tabl(
            "ZD",
            &(field("PREIS", "FLTP", "000016") + &field("NAME", "CHAR", "000020")),
        );
        let d = from_files(&[tabl]);
        assert!(d.skipped.is_empty());
        let fields = struct_fields(&d, "zd");
        assert_eq!(fields[0].0, "preis");
        assert!(matches!(&fields[0].1, DdicType::Unsupported(r) if r.contains("FLTP")));
        assert_eq!(fields[1], ("name".to_string(), DdicType::Char(20)));
    }

    #[test]
    fn raw_is_mapped_with_length_in_bytes() {
        // Beleg h20: GUID_16 (Datenelement) hat DATATYPE RAW und LENG 000016.
        let d = from_files(&[dtel("ZE_GUID", "RAW", "000016")]);
        assert_eq!(d.elements, vec![("ze_guid".to_string(), DdicType::Raw(16))]);
    }

    #[test]
    fn integer_types_map_to_their_ddic_lengths() {
        // Längen in Stellen, belegt auf h20: INT1 3, INT2 5, INT8 19.
        let d = from_files(&[
            dtel("ZE_I1", "INT1", "000003"),
            dtel("ZE_I2", "INT2", "000005"),
            dtel("ZE_I8", "INT8", "000019"),
        ]);
        assert_eq!(
            d.elements,
            vec![
                ("ze_i1".to_string(), DdicType::Int1),
                ("ze_i2".to_string(), DdicType::Int2),
                ("ze_i8".to_string(), DdicType::Int8),
            ]
        );
    }

    #[test]
    fn unsupported_basic_types_are_marked_not_mapped() {
        // FLTP (kein Gleitkomma), RAWSTRING (variable Länge, DDIC-Kürzel nicht auf h20 belegt), XSTRING (kein
        // DDIC-Typ, nicht belegt), CURR und QUAN (Referenzfeld ist eigener Punkt).
        for datatype in ["FLTP", "RAWSTRING", "XSTRING", "CURR", "QUAN"] {
            let d = from_files(&[dtel("ZE_X", datatype, "000010")]);
            assert_eq!(d.elements.len(), 1);
            assert!(
                matches!(&d.elements[0].1, DdicType::Unsupported(r) if r.contains(datatype)),
                "{datatype}: {:?}",
                d.elements
            );
        }
    }

    #[test]
    fn numc_accp_and_tims_are_mapped() {
        let d = from_files(&[
            dtel("ZE_N", "NUMC", "000004"),
            dtel("ZE_A", "ACCP", "000006"),
            dtel("ZE_T", "TIMS", "000006"),
        ]);
        assert!(d.skipped.is_empty());
        assert_eq!(
            d.elements,
            vec![
                ("ze_a".to_string(), DdicType::Numc(6)),
                ("ze_n".to_string(), DdicType::Numc(4)),
                ("ze_t".to_string(), DdicType::Time),
            ]
        );
    }

    #[test]
    fn element_via_unsupported_domain_is_unsupported() {
        let files = vec![
            (
                "zdom.doma.xml".into(),
                "<DD01V><DOMNAME>ZDOM</DOMNAME><DATATYPE>FLTP</DATATYPE><LENG>000016</LENG></DD01V>".into(),
            ),
            (
                "zel.dtel.xml".into(),
                "<DD04V><ROLLNAME>ZEL</ROLLNAME><DOMNAME>ZDOM</DOMNAME></DD04V>".into(),
            ),
        ];
        let d = from_files(&files);
        assert!(matches!(&d.elements[0].1, DdicType::Unsupported(r) if r.contains("FLTP")));
    }

    #[test]
    fn dec_field_maps_to_packed_with_bytes_and_scale() {
        let tabl = "<DD02V><TABNAME>ZD</TABNAME></DD02V>\
<DD03P_TABLE><DD03P><FIELDNAME>PREIS</FIELDNAME><DATATYPE>DEC</DATATYPE><LENG>000010</LENG>\
<DECIMALS>000002</DECIMALS><INTLEN>000006</INTLEN></DD03P></DD03P_TABLE>";
        let d = from_files(&[("zd.tabl.xml".into(), tabl.into())]);
        assert!(d.skipped.is_empty());
        assert_eq!(
            d.structs[0].1,
            vec![(
                "preis".to_string(),
                DdicType::Packed {
                    bytes: 6,
                    digits: 10,
                    scale: 2
                }
            )]
        );
    }

    #[test]
    fn dec_without_intlen_uses_digit_count() {
        let dtel = "<DD04V><ROLLNAME>ZBETR</ROLLNAME><DATATYPE>DEC</DATATYPE><LENG>000011</LENG>\
<DECIMALS>000002</DECIMALS></DD04V>";
        let d = from_files(&[("zbetr.dtel.xml".into(), dtel.into())]);
        assert_eq!(
            d.elements,
            vec![(
                "zbetr".to_string(),
                DdicType::Packed {
                    bytes: 6,
                    digits: 11,
                    scale: 2
                }
            )]
        );
    }

    #[test]
    fn dec_digit_count_from_leng_tells_10_and_11_apart() {
        // LENG 10 und 11 ergeben beide INTLEN 6. Die Ziffernzahl bleibt im Typ (FR-031, Entscheidung A).
        let tabl = |leng: &str| {
            format!(
                "<DD02V><TABNAME>ZD</TABNAME></DD02V>\
<DD03P_TABLE><DD03P><FIELDNAME>X</FIELDNAME><DATATYPE>DEC</DATATYPE><LENG>{leng}</LENG>\
<DECIMALS>000002</DECIMALS><INTLEN>000006</INTLEN></DD03P></DD03P_TABLE>"
            )
        };
        let ten = from_files(&[("zd.tabl.xml".into(), tabl("000010"))]);
        let eleven = from_files(&[("zd.tabl.xml".into(), tabl("000011"))]);
        assert_ne!(ten.structs[0].1, eleven.structs[0].1);
        assert!(matches!(
            ten.structs[0].1[0].1,
            DdicType::Packed {
                digits: 10,
                bytes: 6,
                ..
            }
        ));
        assert!(matches!(
            eleven.structs[0].1[0].1,
            DdicType::Packed {
                digits: 11,
                bytes: 6,
                ..
            }
        ));
    }

    #[test]
    fn element_via_domain() {
        let files = vec![
            (
                "zdom.doma.xml".into(),
                "<DD01V><DOMNAME>ZDOM</DOMNAME><DATATYPE>CHAR</DATATYPE><LENG>000002</LENG></DD01V>".into(),
            ),
            (
                "zel.dtel.xml".into(),
                "<DD04V><ROLLNAME>ZEL</ROLLNAME><DOMNAME>ZDOM</DOMNAME></DD04V>".into(),
            ),
        ];
        let d = from_files(&files);
        assert_eq!(d.elements, vec![("zel".to_string(), DdicType::Char(2))]);
    }

    #[test]
    fn element_carries_conversion_routine_of_its_domain() {
        let files = vec![
            (
                "zdom.doma.xml".into(),
                "<DD01V><DOMNAME>ZDOM</DOMNAME><DATATYPE>CHAR</DATATYPE><LENG>000018</LENG>\
<CONVEXIT>ALPHA</CONVEXIT></DD01V>"
                    .into(),
            ),
            (
                "zel.dtel.xml".into(),
                "<DD04V><ROLLNAME>ZEL</ROLLNAME><DOMNAME>ZDOM</DOMNAME></DD04V>".into(),
            ),
        ];
        let d = from_files(&files);
        assert!(d.skipped.is_empty(), "{:?}", d.skipped);
        assert_eq!(d.elements, vec![("zel".to_string(), DdicType::Char(18))]);
        assert_eq!(
            d.conversions,
            vec![("zel".to_string(), "ALPHA".to_string())]
        );
    }

    #[test]
    fn domain_without_conversion_routine_gives_no_conversion() {
        let files = vec![
            (
                "zdom.doma.xml".into(),
                "<DD01V><DOMNAME>ZDOM</DOMNAME><DATATYPE>CHAR</DATATYPE><LENG>000018</LENG>\
<CONVEXIT></CONVEXIT></DD01V>"
                    .into(),
            ),
            (
                "zel.dtel.xml".into(),
                "<DD04V><ROLLNAME>ZEL</ROLLNAME><DOMNAME>ZDOM</DOMNAME></DD04V>".into(),
            ),
        ];
        let d = from_files(&files);
        assert_eq!(d.elements.len(), 1);
        assert!(d.conversions.is_empty());
    }

    #[test]
    fn element_with_direct_type_has_no_conversion() {
        let files = vec![(
            "zc.dtel.xml".into(),
            "<DD04V><ROLLNAME>ZC</ROLLNAME><DATATYPE>CHAR</DATATYPE><LENG>000018</LENG></DD04V>"
                .into(),
        )];
        let d = from_files(&files);
        assert_eq!(d.elements, vec![("zc".to_string(), DdicType::Char(18))]);
        assert!(d.conversions.is_empty());
    }

    #[test]
    fn dats_domain_is_a_date_with_datum_conversion() {
        // FR-011: DATS wird Datum (8 Stellen, Initialwert 00000000), der CONVEXIT der Domäne ist DATUM
        let files = vec![
            (
                "zd_datum.doma.xml".into(),
                "<DD01V><DOMNAME>ZD_DATUM</DOMNAME><DATATYPE>DATS</DATATYPE><LENG>000008</LENG>\
<CONVEXIT>DATUM</CONVEXIT></DD01V>"
                    .into(),
            ),
            (
                "ze_datum.dtel.xml".into(),
                "<DD04V><ROLLNAME>ZE_DATUM</ROLLNAME><DOMNAME>ZD_DATUM</DOMNAME></DD04V>".into(),
            ),
        ];
        let d = from_files(&files);
        assert!(d.skipped.is_empty(), "{:?}", d.skipped);
        assert_eq!(d.elements, vec![("ze_datum".to_string(), DdicType::Date)]);
        assert_eq!(
            d.conversions,
            vec![("ze_datum".to_string(), "DATUM".to_string())]
        );
    }

    #[test]
    fn include_is_flattened_at_its_position() {
        let files = vec![
            tabl(
                "ZINC",
                &(field("X", "CHAR", "000002") + &field("Y", "INT4", "000010")),
            ),
            tabl(
                "ZOUT",
                &(field("A", "CHAR", "000001") + &include("ZINC") + &field("C", "CHAR", "000003")),
            ),
        ];
        let d = from_files(&files);
        assert!(d.skipped.is_empty());
        assert_eq!(
            struct_fields(&d, "zout"),
            vec![
                ("a".to_string(), DdicType::Char(1)),
                ("x".to_string(), DdicType::Char(2)),
                ("y".to_string(), DdicType::Int),
                ("c".to_string(), DdicType::Char(3)),
            ]
        );
    }

    #[test]
    fn include_chain_is_resolved_recursively_even_when_declared_later() {
        // ZA bindet ZB ein, ZB bindet ZC ein. ZA steht in der Datei vor ZB und ZC.
        let files = vec![
            tabl("ZA", &(include("ZB") + &field("A", "CHAR", "000001"))),
            tabl("ZB", &include("ZC")),
            tabl("ZC", &field("C", "INT4", "000010")),
        ];
        let d = from_files(&files);
        assert_eq!(
            struct_fields(&d, "za"),
            vec![
                ("c".to_string(), DdicType::Int),
                ("a".to_string(), DdicType::Char(1)),
            ]
        );
    }

    #[test]
    fn include_cycle_is_marked_unsupported() {
        let files = vec![
            tabl("ZA", &include("ZB")),
            tabl("ZB", &(include("ZA") + &field("B", "CHAR", "000001"))),
        ];
        let d = from_files(&files);
        let fields = struct_fields(&d, "za");
        assert!(
            matches!(&fields[0].1, DdicType::Unsupported(r) if r.contains("includes itself")),
            "{fields:?}"
        );
    }

    #[test]
    fn include_of_struct_not_in_export_is_marked_unsupported() {
        let files = vec![tabl("ZA", &include("ZFEHLT"))];
        let d = from_files(&files);
        let fields = struct_fields(&d, "za");
        assert!(
            matches!(&fields[0].1, DdicType::Unsupported(r) if r.contains("ZFEHLT")),
            "{fields:?}"
        );
    }

    fn ttyp(name: &str, rowkind: &str, access: &str, row: &str) -> (String, String) {
        (
            format!("{}.ttyp.xml", name.to_lowercase()),
            format!(
                "<DD40V><TYPENAME>{name}</TYPENAME><ROWTYPE>{row}</ROWTYPE><ROWKIND>{rowkind}</ROWKIND>\
<ACCESSMODE>{access}</ACCESSMODE></DD40V>"
            ),
        )
    }

    #[test]
    fn standard_table_type_with_structure_row_is_mapped() {
        let d = from_files(&[ttyp("ZTT", "S", "T", "ZS")]);
        assert_eq!(
            d.table_types,
            vec![(
                "ztt".to_string(),
                TableType::Standard {
                    row: "zs".to_string()
                }
            )]
        );
    }

    #[test]
    fn sorted_table_type_is_unsupported() {
        let d = from_files(&[ttyp("ZTT", "S", "S", "ZS")]);
        assert!(matches!(
            &d.table_types[0].1,
            TableType::Unsupported(r) if r.contains("access mode S")
        ));
    }

    #[test]
    fn datum_is_a_supported_conversion_routine() {
        assert!(SUPPORTED_CONVERSION_ROUTINES.contains(&"DATUM"));
    }

    /// Feld mit `KEYFLAG = X` (Schlüsselfeld der DDIC-Tabelle).
    fn key_field(name: &str, datatype: &str, leng: &str) -> String {
        format!(
            "<DD03P><FIELDNAME>{name}</FIELDNAME><KEYFLAG>X</KEYFLAG><DATATYPE>{datatype}</DATATYPE><LENG>{leng}</LENG></DD03P>"
        )
    }

    #[test]
    fn key_flag_marks_key_fields_in_structure_order() {
        let rows = key_field("CARRID", "CHAR", "000003")
            + &field("CONNID", "NUMC", "000004")
            + &key_field("FLDATE", "DATS", "000008");
        let d = from_files(&[tabl("ZFLUG", &rows)]);
        assert_eq!(
            d.keys,
            vec![(
                "zflug".to_string(),
                vec!["carrid".to_string(), "fldate".to_string()]
            )]
        );
        // Die Felder bleiben unverändert in der Reihenfolge der Struktur.
        let names: Vec<String> = struct_fields(&d, "zflug")
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, vec!["carrid", "connid", "fldate"]);
    }

    #[test]
    fn struct_without_key_flag_has_no_keys_entry() {
        let d = from_files(&[tabl("ZINT", &field("A", "CHAR", "000002"))]);
        assert!(d.keys.is_empty(), "{:?}", d.keys);
    }

    #[test]
    fn key_flag_on_include_row_makes_all_included_fields_keys() {
        let include_key = "<DD03P><FIELDNAME>.INCLUDE</FIELDNAME><KEYFLAG>X</KEYFLAG><PRECFIELD>ZINC</PRECFIELD><COMPTYPE>S</COMPTYPE></DD03P>";
        let files = vec![
            tabl(
                "ZINC",
                &(field("A", "CHAR", "000002") + &field("B", "CHAR", "000003")),
            ),
            tabl(
                "ZA",
                &(include_key.to_string() + &field("C", "CHAR", "000001")),
            ),
        ];
        let d = from_files(&files);
        assert_eq!(
            d.keys,
            vec![("za".to_string(), vec!["a".to_string(), "b".to_string()])]
        );
        let names: Vec<String> = struct_fields(&d, "za")
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, vec!["a", "b", "c"]);
    }

    #[test]
    fn key_flag_inside_included_struct_is_kept_without_key_flag_on_include_row() {
        let include = "<DD03P><FIELDNAME>.INCLUDE</FIELDNAME><PRECFIELD>ZINC</PRECFIELD><COMPTYPE>S</COMPTYPE></DD03P>";
        let files = vec![
            tabl(
                "ZINC",
                &(key_field("A", "CHAR", "000002") + &field("B", "CHAR", "000003")),
            ),
            tabl("ZA", &(include.to_string() + &field("C", "CHAR", "000001"))),
        ];
        let d = from_files(&files);
        assert_eq!(
            d.keys,
            vec![
                ("za".to_string(), vec!["a".to_string()]),
                ("zinc".to_string(), vec!["a".to_string()]),
            ]
        );
    }
}
