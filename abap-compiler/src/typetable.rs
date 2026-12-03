//! Einbettung der Typtabelle ins Programm (FR-030, Stufe 3a). Der Katalog löst jeden Typ des Projekt-DDIC auf, und die
//! Ergebnisse werden als JSON-Text geschrieben. Die Laufzeit liest sie beim Start (`abap_rt::typeinfo`).
//!
//! Das Format steht in `abap_rt::typeinfo` und wird hier mit denselben Typen geschrieben. Es gibt keine zweite Definition.
//!
//! Auslassungen (ohne Meldung, FR-030 Stufe 3a): Typen, die der Katalog nicht auflöst (nicht abbildbar, Zyklus, Struktur
//! mit STRG oder Tabelle als Komponente), INT1, INT2 und INT8 (keine feste Länge in Zeichen, FR-031, O8) und Tabellen,
//! deren Zeilentyp ausgelassen wird. Diese Typen sind bei der Übersetzung schon statisch behandelt und haben keine Meldung.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use abap_rt::typeinfo::{Component, TypeDesc, TypeTable, TABLE_VERSION};
use abap_rt::types::{AbapType, DirSource, TypeCatalog};

use crate::ddic::Ddic;

/// JSON-Text der Typtabelle für alle Typen des Projekt-DDIC. `None`, wenn das Projekt keinen abbildbaren Typ hat. Dann
/// gibt es im Programm weder Konstante noch Registrierung.
pub fn type_table(ddic: &Ddic) -> Option<String> {
    let names: BTreeSet<String> = ddic
        .structs
        .iter()
        .map(|(name, _)| name.to_lowercase())
        .chain(ddic.elements.iter().map(|(name, _)| name.to_lowercase()))
        .chain(ddic.table_types.iter().map(|(name, _)| name.to_lowercase()))
        .collect();
    let catalog = TypeCatalog::new(DirSource::new(PathBuf::new(), ddic.clone()));
    let mut types = BTreeMap::new();
    for name in names {
        // Ein Typ, den der Katalog nicht auflöst, fehlt in der Tabelle. Die Meldung dazu kommt bei der Verwendung.
        let Ok(ty) = catalog.resolve(&name) else {
            continue;
        };
        let Some(desc) = to_desc(&ty) else {
            continue;
        };
        types.insert(name, desc);
    }
    if types.is_empty() {
        return None;
    }
    // Die Serialisierung eines Tabellentyps aus Zeichenketten und Zahlen schlägt nicht fehl.
    serde_json::to_string(&TypeTable {
        version: TABLE_VERSION,
        types,
    })
    .ok()
}

/// Beschreibung eines aufgelösten Typs für die Laufzeit. `None` für Typen ohne Beschreibung (INT1, INT2, INT8) und für
/// Strukturen oder Tabellen, die einen solchen Typ enthalten.
fn to_desc(ty: &AbapType) -> Option<TypeDesc> {
    Some(match ty {
        AbapType::Char(len) => TypeDesc::Char { len: *len },
        AbapType::Num(len) => TypeDesc::Num { len: *len },
        AbapType::Date => TypeDesc::Date,
        AbapType::Time => TypeDesc::Time,
        AbapType::Int4 => TypeDesc::Int4,
        AbapType::Dec { digits, scale } => TypeDesc::Dec {
            digits: *digits,
            scale: *scale,
        },
        AbapType::Str => TypeDesc::Str,
        AbapType::Struct(layout) => {
            let mut components = Vec::with_capacity(layout.fields().len());
            for field in layout.fields() {
                components.push(Component {
                    name: field.name.clone(),
                    offset: field.offset,
                    ty: to_desc(&field.ty)?,
                });
            }
            TypeDesc::Struct {
                width: layout.width(),
                components,
            }
        }
        AbapType::Table(row) => TypeDesc::Table {
            row: Box::new(to_desc(row)?),
        },
        AbapType::Int1 | AbapType::Int2 | AbapType::Int8 => return None,
    })
}

#[cfg(test)]
mod tests {
    use abap_rt::typeinfo::{EmbeddedSource, TypeSource};

    use crate::ddic::from_files;

    use super::*;

    /// Datei mit einer Struktur. Felder als (Name, Datentyp, Länge, Nachkommastellen oder leer).
    fn tabl(name: &str, fields: &[(&str, &str, &str, &str)]) -> (String, String) {
        let mut body = format!("<DD02V><TABNAME>{name}</TABNAME></DD02V><DD03P_TABLE>");
        for (field, datatype, leng, decimals) in fields {
            body.push_str(&format!(
                "<DD03P><FIELDNAME>{field}</FIELDNAME><DATATYPE>{datatype}</DATATYPE><LENG>{leng}</LENG>"
            ));
            if !decimals.is_empty() {
                body.push_str(&format!("<DECIMALS>{decimals}</DECIMALS>"));
            }
            body.push_str("</DD03P>");
        }
        body.push_str("</DD03P_TABLE>");
        (format!("{name}.tabl.xml"), body)
    }

    /// Datenelement mit Datentyp und Länge.
    fn dtel(name: &str, datatype: &str, leng: &str) -> (String, String) {
        (
            format!("{name}.dtel.xml"),
            format!("<DD04V><ROLLNAME>{name}</ROLLNAME><DATATYPE>{datatype}</DATATYPE><LENG>{leng}</LENG></DD04V>"),
        )
    }

    /// Tabellentyp (Standardtabelle) mit Zeilentyp.
    fn ttyp(name: &str, row: &str) -> (String, String) {
        (
            format!("{name}.ttyp.xml"),
            format!("<DD40V><TYPENAME>{name}</TYPENAME><ROWTYPE>{row}</ROWTYPE><ROWKIND>S</ROWKIND><ACCESSMODE>T</ACCESSMODE></DD40V>"),
        )
    }

    /// Typtabelle des Projekts, als Text erzeugt und im Format der Laufzeit zurück gelesen.
    fn table_of(files: &[(String, String)]) -> Option<TypeTable> {
        let text = type_table(&from_files(files))?;
        Some(serde_json::from_str(&text).expect("the table is JSON of the runtime format"))
    }

    #[test]
    fn struct_with_number_char_date_decimal_and_int4_gets_offsets_in_characters() {
        let files = vec![tabl(
            "zt_head",
            &[
                ("nr", "NUMC", "000004", ""),
                ("name", "CHAR", "000020", ""),
                ("datum", "DATS", "000008", ""),
                ("betrag", "DEC", "000015", "000002"),
                ("zaehler", "INT4", "000010", ""),
            ],
        )];
        let table = table_of(&files).unwrap();
        assert_eq!(
            table.types["zt_head"],
            TypeDesc::Struct {
                width: 57,
                components: vec![
                    Component {
                        name: "nr".into(),
                        offset: 0,
                        ty: TypeDesc::Num { len: 4 },
                    },
                    Component {
                        name: "name".into(),
                        offset: 4,
                        ty: TypeDesc::Char { len: 20 },
                    },
                    Component {
                        name: "datum".into(),
                        offset: 24,
                        ty: TypeDesc::Date,
                    },
                    Component {
                        name: "betrag".into(),
                        offset: 32,
                        ty: TypeDesc::Dec {
                            digits: 15,
                            scale: 2,
                        },
                    },
                    Component {
                        name: "zaehler".into(),
                        offset: 47,
                        ty: TypeDesc::Int4,
                    },
                ],
            }
        );
    }

    #[test]
    fn data_element_and_table_type_are_embedded_with_their_row() {
        let files = vec![
            dtel("zt_nr", "NUMC", "000004"),
            tabl(
                "zt_line",
                &[("nr", "NUMC", "000004", ""), ("txt", "CHAR", "000010", "")],
            ),
            ttyp("zt_lines", "zt_line"),
        ];
        let table = table_of(&files).unwrap();
        assert_eq!(table.version, TABLE_VERSION);
        assert_eq!(table.types["zt_nr"], TypeDesc::Num { len: 4 });
        let TypeDesc::Table { row } = &table.types["zt_lines"] else {
            panic!("zt_lines is not a table");
        };
        assert_eq!(row.char_len(), Some(14));
    }

    #[test]
    fn struct_with_a_string_component_is_left_out_and_the_others_stay() {
        let files = vec![
            tabl(
                "zt_text",
                &[("id", "CHAR", "000010", ""), ("txt", "STRG", "000000", "")],
            ),
            dtel("zt_nr", "NUMC", "000004"),
        ];
        let table = table_of(&files).unwrap();
        assert!(!table.types.contains_key("zt_text"));
        assert!(table.types.contains_key("zt_nr"));
    }

    #[test]
    fn table_whose_row_is_left_out_is_left_out_too() {
        let files = vec![
            tabl(
                "zt_text",
                &[("id", "CHAR", "000010", ""), ("txt", "STRG", "000000", "")],
            ),
            ttyp("zt_texts", "zt_text"),
            dtel("zt_nr", "NUMC", "000004"),
        ];
        let table = table_of(&files).unwrap();
        assert!(!table.types.contains_key("zt_texts"));
        assert!(table.types.contains_key("zt_nr"));
    }

    #[test]
    fn int2_element_is_left_out_without_a_message() {
        let files = vec![
            dtel("zt_small", "INT2", "000005"),
            dtel("zt_nr", "NUMC", "000004"),
        ];
        let table = table_of(&files).unwrap();
        assert!(!table.types.contains_key("zt_small"));
        assert_eq!(table.types["zt_nr"], TypeDesc::Num { len: 4 });
    }

    #[test]
    fn struct_with_an_int1_component_is_left_out() {
        let files = vec![tabl("zt_small", &[("flag", "INT1", "000003", "")])];
        assert_eq!(table_of(&files), None);
    }

    #[test]
    fn project_without_types_gives_no_table() {
        assert_eq!(type_table(&from_files(&[])), None);
    }

    #[test]
    fn project_whose_types_cannot_be_embedded_gives_no_table() {
        let files = vec![dtel("zt_small", "INT2", "000005")];
        assert_eq!(type_table(&from_files(&files)), None);
    }

    #[test]
    fn embedded_table_is_read_by_the_runtime_source_under_lowercase_names() {
        let files = vec![
            tabl("zt_head", &[("nr", "NUMC", "000004", "")]),
            dtel("zt_nr", "NUMC", "000004"),
        ];
        let text = type_table(&from_files(&files)).unwrap();
        let source = EmbeddedSource::from_json(&text).unwrap();
        assert_eq!(
            source.describe("ZT_NR").unwrap(),
            Some(TypeDesc::Num { len: 4 })
        );
        assert!(source.describe("zt_head").unwrap().is_some());
    }
}
