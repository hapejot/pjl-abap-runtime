//! Nutzungstests des Typ-Katalogs (FR-031): der typische Ablauf über die öffentliche Schnittstelle. Die Quelle ist eine
//! Test-Quelle im Speicher (`TypeSource`), das Dateisystem wird nicht gelesen.
//!
//! Ablauf: Quelle laden, Typ auflösen, Layout abfragen, Feld über den Namen finden, Initialwert holen, Einpassen.

use std::collections::BTreeMap;

use crate::ddic::DdicType;

use super::{AbapType, RawType, TypeCatalog, TypeError, TypeSource, Value};

/// Test-Quelle: Rohbeschreibungen im Speicher, Schlüssel in Kleinbuchstaben.
struct MemorySource {
    items: BTreeMap<String, RawType>,
}

impl TypeSource for MemorySource {
    fn load(&self, name: &str) -> Result<Option<RawType>, TypeError> {
        Ok(self.items.get(name).cloned())
    }

    fn origin(&self, name: &str) -> String {
        format!("{name}.tabl.xml")
    }
}

/// Katalog über einem kleinen DDIC-Bestand:
/// - `zt_beleg`: Struktur mit Zeichen-, Ziffern-, Datums-, Ganzzahl- und gepackter Komponente (42 Zeichen)
/// - `zt_schluessel`: flache Struktur ohne Ganzzahl und ohne gepackte Zahl (Initialwert möglich)
/// - `ztt_beleg`: Standardtabelle mit dem Zeilentyp `zt_beleg`
/// - `ze_nr`: Datenelement NUMC(10)
/// - `ztt_schleife`: Tabellentyp, der sich selbst als Zeile nennt
fn catalog() -> TypeCatalog<MemorySource> {
    let items = [
        (
            "zt_beleg",
            RawType::Struct(vec![
                ("mandt".into(), DdicType::Char(3)),
                ("belnr".into(), DdicType::Numc(10)),
                ("datum".into(), DdicType::Date),
                ("menge".into(), DdicType::Int),
                (
                    "betrag".into(),
                    DdicType::Packed {
                        bytes: 6,
                        digits: 11,
                        scale: 2,
                    },
                ),
            ]),
        ),
        (
            "zt_schluessel",
            RawType::Struct(vec![
                ("mandt".into(), DdicType::Char(3)),
                ("belnr".into(), DdicType::Numc(10)),
                ("datum".into(), DdicType::Date),
            ]),
        ),
        (
            "ztt_beleg",
            RawType::TableType {
                row: "zt_beleg".into(),
            },
        ),
        ("ze_nr", RawType::Element(DdicType::Numc(10))),
        (
            "ztt_schleife",
            RawType::TableType {
                row: "ztt_schleife".into(),
            },
        ),
    ]
    .into_iter()
    .map(|(n, r)| (n.to_string(), r))
    .collect();
    TypeCatalog::new(MemorySource { items })
}

#[test]
fn typical_flow_resolves_the_structure_and_finds_a_field_by_name() {
    let catalog = catalog();

    let ty = catalog.resolve("ZT_BELEG").expect("type resolves");
    assert!(matches!(ty, AbapType::Struct(_)), "{}", ty.describe());

    let layout = catalog
        .layout_of("zt_beleg")
        .expect("structure has a layout");
    assert_eq!(layout.width(), 42);
    let belnr = layout.field("Belnr").expect("field is found by name");
    assert_eq!((belnr.offset, belnr.width), (3, 10));
    assert_eq!(belnr.ty, AbapType::Num(10));
    let betrag = layout.field("betrag").expect("packed field exists");
    assert_eq!((betrag.offset, betrag.width), (31, 11));
    assert!(layout.field("fehlt").is_none());
}

#[test]
fn the_field_type_fits_a_value_and_reports_an_overflow() {
    let catalog = catalog();
    let layout = catalog.layout_of("zt_beleg").unwrap();
    let belnr = &layout.field("belnr").unwrap().ty;

    assert_eq!(belnr.fit("42").unwrap(), "0000000042");
    assert_eq!(
        belnr.fit("12345678901").unwrap_err(),
        TypeError::Overflow {
            target: "NUM(10)".into(),
            value: "12345678901".into(),
        }
    );
}

#[test]
fn initial_value_of_a_flat_structure_is_blanks_and_zeros() {
    let catalog = catalog();
    let ty = catalog.resolve("zt_schluessel").unwrap();
    assert_eq!(
        ty.initial().unwrap(),
        Value::Text(concat!("   ", "0000000000", "00000000").into())
    );
    assert_eq!(ty.char_len(), Some(21));
}

#[test]
fn initial_value_of_a_structure_with_integer_component_is_not_yet_defined() {
    let catalog = catalog();
    let ty = catalog.resolve("zt_beleg").unwrap();
    assert!(matches!(
        ty.initial().unwrap_err(),
        TypeError::Unsupported { name, .. } if name == "menge"
    ));
}

#[test]
fn row_type_of_a_table_is_the_structure_of_its_lines() {
    let catalog = catalog();
    let row = catalog.row_type("ztt_beleg").unwrap();
    assert_eq!(row, catalog.resolve("zt_beleg").unwrap());
    assert_eq!(row.char_len(), Some(42));
    // Eine Struktur liefert sich selbst als Zeile.
    assert_eq!(catalog.row_type("zt_beleg").unwrap(), row);
}

#[test]
fn asking_for_a_layout_of_a_non_structure_is_a_wrong_kind_error() {
    let catalog = catalog();
    assert_eq!(
        catalog.layout_of("ze_nr").unwrap_err(),
        TypeError::WrongKind {
            name: "ze_nr".into(),
            expected: "a structure".into(),
            found: "NUM(10)".into(),
        }
    );
    assert!(matches!(
        catalog.layout_of("ztt_beleg").unwrap_err(),
        TypeError::WrongKind { .. }
    ));
}

#[test]
fn unknown_name_names_the_expected_origin() {
    let catalog = catalog();
    assert_eq!(
        catalog.resolve("zfehlt").unwrap_err(),
        TypeError::UnknownType {
            name: "zfehlt".into(),
            origin: "zfehlt.tabl.xml".into(),
        }
    );
}

#[test]
fn self_referencing_table_type_is_reported_as_a_cycle() {
    let catalog = catalog();
    assert_eq!(
        catalog.row_type("ztt_schleife").unwrap_err(),
        TypeError::Cycle {
            path: vec!["ztt_schleife".into(), "ztt_schleife".into()],
        }
    );
}
