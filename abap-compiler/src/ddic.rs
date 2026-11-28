//! DDIC-Definitionen aus einem abapGit-Export: Strukturen (TABL) und Datenelemente (DTEL, DOMA).
//!
//! Nur Typen, die der Compiler abbilden kann, werden übernommen: `CHAR`, `NUMC`, `DATS`, `TIMS`,
//! `INT4`, `STRG`. Eine Struktur mit einem anderen Feldtyp (z.B. `DEC`) oder einem unbekannten
//! Datenelement wird nicht übernommen; der Grund steht in `Ddic::skipped`.

use std::collections::BTreeMap;

use crate::inspect::model::{xml_blocks, xml_value};

/// Typ eines DDIC-Felds, soweit der Compiler ihn abbildet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DdicType {
    /// Zeichenfeld fester Länge (CHAR, NUMC, TIMS, ...)
    Char(usize),
    /// Datum (DATS): 8 Zeichen, Initialwert `00000000` (FR-011)
    Date,
    /// 4-Byte-Ganzzahl (INT4)
    Int,
    /// Variable Zeichenkette (STRG)
    Str,
    /// Gepackte Dezimalzahl (DEC): Bytezahl und Nachkommastellen
    Packed { bytes: usize, scale: usize },
}

/// Konvertierungsroutinen, die `abapc` und `abap-rt` kennen (FR-005 Stufe 1). Eine andere Routine in einer
/// Domäne ist ein Übersetzungsfehler, wenn ein Feld mit dem Datenelement deklariert wird.
pub const SUPPORTED_CONVERSION_ROUTINES: &[&str] = &["ALPHA", "DATUM"];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ddic {
    /// Strukturen (Name in Kleinbuchstaben) mit ihren Feldern in Reihenfolge
    pub structs: Vec<(String, Vec<(String, DdicType)>)>,
    /// Elementare Typen (Datenelemente) in Kleinbuchstaben
    pub elements: Vec<(String, DdicType)>,
    /// Konvertierungsroutinen (CONVEXIT der Domäne, FR-005): Datenelement in Kleinbuchstaben, Routine in
    /// Großbuchstaben, z. B. `("zkonv_nr", "ALPHA")`. Nur Elemente mit einer Domäne, die eine Routine hat.
    pub conversions: Vec<(String, String)>,
    /// Übersprungene Objekte mit Grund
    pub skipped: Vec<String>,
}

/// Abbildung eines DDIC-Datentyps auf einen Compilertyp. `block` ist der XML-Abschnitt mit LENG,
/// DECIMALS und (bei Feldern aus DD03P) INTLEN.
fn base_type(block: &str, datatype: &str) -> Option<DdicType> {
    let leng = leng(block);
    match datatype {
        "CHAR" | "NUMC" | "CLNT" | "LANG" | "ACCP" | "CUKY" | "UNIT" => Some(DdicType::Char(leng)),
        "DATS" => Some(DdicType::Date),
        "TIMS" => Some(DdicType::Char(6)),
        "STRG" => Some(DdicType::Str),
        "INT4" => Some(DdicType::Int),
        "DEC" => {
            // Länge in Ziffern (LENG); INTLEN ist die Bytezahl, sonst gilt LENG / 2 + 1.
            let bytes = xml_value(block, "INTLEN")
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|n| *n > 0)
                .unwrap_or(leng / 2 + 1);
            let scale = xml_value(block, "DECIMALS")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            Some(DdicType::Packed { bytes, scale })
        }
        _ => None,
    }
}

fn leng(block: &str) -> usize {
    xml_value(block, "LENG")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// Baut das DDIC aus den XML-Dateien eines Exports: `(Pfad, Inhalt)`.
pub fn from_files(files: &[(String, String)]) -> Ddic {
    let mut domains: BTreeMap<String, DdicType> = BTreeMap::new();
    let mut domain_exits: BTreeMap<String, String> = BTreeMap::new();
    let mut elements: BTreeMap<String, DdicType> = BTreeMap::new();
    let mut conversions: BTreeMap<String, String> = BTreeMap::new();
    let mut skipped = Vec::new();

    // Domänen: Datentyp, Länge und Konvertierungsroutine (CONVEXIT, z. B. ALPHA)
    for (path, xml) in files.iter().filter(|(p, _)| p.ends_with(".doma.xml")) {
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
        match base_type(block, &datatype) {
            Some(t) => {
                domains.insert(name, t);
            }
            None => skipped.push(format!(
                "{path}: domain {name} has type {datatype}, which is not supported"
            )),
        }
    }

    // Datenelemente: direkter Datentyp oder über die Domäne
    for (path, xml) in files.iter().filter(|(p, _)| p.ends_with(".dtel.xml")) {
        let Some(block) = xml_blocks(xml, "DD04V").first().copied() else {
            continue;
        };
        let name = xml_value(block, "ROLLNAME")
            .unwrap_or_default()
            .to_lowercase();
        let datatype = xml_value(block, "DATATYPE").unwrap_or_default();
        let dom = xml_value(block, "DOMNAME")
            .unwrap_or_default()
            .to_lowercase();
        if let Some(exit) = domain_exits.get(&dom) {
            conversions.insert(name.clone(), exit.clone());
        }
        let ty = if datatype.is_empty() {
            domains.get(&dom).cloned()
        } else {
            base_type(block, &datatype)
        };
        match ty {
            Some(t) => {
                elements.insert(name, t);
            }
            None if datatype.is_empty() => {
                let dom = xml_value(block, "DOMNAME").unwrap_or_default();
                skipped.push(format!("{path}: data element {name} refers to domain {dom}, which is not in the export"));
            }
            None => skipped.push(format!(
                "{path}: data element {name} has type {datatype}, which is not supported"
            )),
        }
    }

    // Strukturen: nur wenn alle Felder abbildbar sind
    let mut structs = Vec::new();
    for (path, xml) in files.iter().filter(|(p, _)| p.ends_with(".tabl.xml")) {
        let Some(head) = xml_blocks(xml, "DD02V").first().copied() else {
            continue;
        };
        let name = xml_value(head, "TABNAME")
            .unwrap_or_default()
            .to_lowercase();
        let mut fields = Vec::new();
        let mut reason: Option<String> = None;
        for block in xml_blocks(xml, "DD03P") {
            let field = xml_value(block, "FIELDNAME").unwrap_or_default();
            if field.starts_with('.') || xml_value(block, "COMPTYPE").as_deref() == Some("S") {
                reason = Some("contains an INCLUDE structure".into());
                break;
            }
            let ty = match xml_value(block, "DATATYPE") {
                Some(dt) => base_type(block, &dt),
                None => xml_value(block, "ROLLNAME")
                    .and_then(|r| elements.get(&r.to_lowercase()).cloned()),
            };
            match ty {
                Some(t) => fields.push((field.to_lowercase(), t)),
                None => {
                    reason = Some(format!("field {field} has an unsupported type"));
                    break;
                }
            }
        }
        match reason {
            None if !fields.is_empty() => structs.push((name, fields)),
            None => {}
            Some(r) => skipped.push(format!("{path}: {r}")),
        }
    }

    Ddic {
        structs,
        elements: elements.into_iter().collect(),
        conversions: conversions.into_iter().collect(),
        skipped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABL: &str = "<DD02V><TABNAME>ZT</TABNAME></DD02V>\
<DD03P_TABLE><DD03P><FIELDNAME>MANDT</FIELDNAME><ROLLNAME>MANDT</ROLLNAME></DD03P>\
<DD03P><FIELDNAME>MENGE</FIELDNAME><ROLLNAME>ZMENGE</ROLLNAME></DD03P>\
<DD03P><FIELDNAME>NAME</FIELDNAME><DATATYPE>CHAR</DATATYPE><LENG>000020</LENG></DD03P></DD03P_TABLE>";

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
    fn unsupported_field_skips_whole_struct_with_reason() {
        let tabl = "<DD02V><TABNAME>ZD</TABNAME></DD02V>\
<DD03P_TABLE><DD03P><FIELDNAME>PREIS</FIELDNAME><DATATYPE>FLTP</DATATYPE><LENG>000016</LENG></DD03P></DD03P_TABLE>";
        let d = from_files(&[("zd.tabl.xml".into(), tabl.into())]);
        assert!(d.structs.is_empty());
        assert_eq!(d.skipped.len(), 1);
        assert!(d.skipped[0].contains("PREIS"));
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
            vec![("preis".to_string(), DdicType::Packed { bytes: 6, scale: 2 })]
        );
    }

    #[test]
    fn dec_without_intlen_uses_digit_count() {
        let dtel = "<DD04V><ROLLNAME>ZBETR</ROLLNAME><DATATYPE>DEC</DATATYPE><LENG>000011</LENG>\
<DECIMALS>000002</DECIMALS></DD04V>";
        let d = from_files(&[("zbetr.dtel.xml".into(), dtel.into())]);
        assert_eq!(
            d.elements,
            vec![("zbetr".to_string(), DdicType::Packed { bytes: 6, scale: 2 })]
        );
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
    fn datum_is_a_supported_conversion_routine() {
        assert!(SUPPORTED_CONVERSION_ROUTINES.contains(&"DATUM"));
    }
}
