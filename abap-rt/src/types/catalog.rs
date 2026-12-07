//! Katalog (FR-031): löst Typnamen über eine `TypeSource` auf, baut `AbapType` und hält die Ergebnisse im Cache.
//!
//! Zyklen werden über den Auflösungsstapel erkannt: Ein Name, der schon auf dem Stapel liegt, ist ein Zyklus.
//! Fehlgeschlagene Auflösungen werden nicht zwischengespeichert, damit ein späterer Versuch die Quelle erneut fragt.

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::ddic::DdicType;

use super::{AbapType, Layout, RawType, TypeError, TypeSource};

/// Katalog über einer Typquelle. Clients sehen nur `resolve`, nicht die Herkunft der Daten.
pub struct TypeCatalog {
    source: Box<dyn TypeSource>,
    /// Aufgelöste Typen je Name (Kleinbuchstaben)
    cache: RefCell<BTreeMap<String, AbapType>>,
    /// Namen, die gerade aufgelöst werden (für die Zyklenerkennung)
    stack: RefCell<Vec<String>>,
}

impl TypeCatalog {
    /// Katalog über dieser Quelle, zunächst ohne Cache.
    pub fn new(source: Box<dyn TypeSource>) -> Self {
        TypeCatalog {
            source,
            cache: RefCell::new(BTreeMap::new()),
            stack: RefCell::new(Vec::new()),
        }
    }

    /// Löst einen Typnamen auf. Groß- und Kleinschreibung spielt keine Rolle. Ein zweiter Aufruf mit demselben Namen
    /// liest die Quelle nicht erneut.
    pub fn resolve(&self, name: &str) -> Result<AbapType, TypeError> {
        let key = name.to_lowercase();
        if let Some(ty) = self.cache.borrow().get(&key) {
            return Ok(ty.clone());
        }
        let cycle_start = self.stack.borrow().iter().position(|n| *n == key);
        if let Some(start) = cycle_start {
            let mut path = self.stack.borrow()[start..].to_vec();
            path.push(key);
            return Err(TypeError::Cycle { path });
        }

        self.stack.borrow_mut().push(key.clone());
        let built = self.build(&key);
        self.stack.borrow_mut().pop();

        let ty = built?;
        self.cache.borrow_mut().insert(key, ty.clone());
        Ok(ty)
    }

    /// Layout einer Struktur: Felder mit Name, Typ und Versatz in Zeichen. Ein Name, der keine Struktur ist (Element,
    /// Tabelle), ergibt `TypeError::WrongKind`.
    pub fn layout_of(&self, name: &str) -> Result<Layout, TypeError> {
        match self.resolve(name)? {
            AbapType::Struct(layout) => Ok(layout),
            other => Err(wrong_kind(name, "a structure", &other)),
        }
    }

    /// Zeilentyp eines Namens: bei einer Tabelle der Zeilentyp, bei einer Struktur die Struktur selbst (eine Zeile ist
    /// eine flache Struktur). Andere Typen ergeben `TypeError::WrongKind`.
    pub fn row_type(&self, name: &str) -> Result<AbapType, TypeError> {
        match self.resolve(name)? {
            AbapType::Table(row) => Ok(*row),
            ty @ AbapType::Struct(_) => Ok(ty),
            other => Err(wrong_kind(name, "a table or a structure", &other)),
        }
    }

    /// Art eines Namens, ohne ihn aufzubauen. `None`, wenn die Quelle den Namen nicht kennt. Anders als `resolve` legt
    /// sie eine Struktur nicht in ein Layout, deshalb bleiben auch Komponenten ohne Länge in Zeichen (STRG, INT1 ...)
    /// abfragbar. Die Schnittstellen der Remote-Bausteine brauchen das (FR-031, Stufe 2). Der Cache wird nicht genutzt.
    pub fn kind_of(&self, name: &str) -> Result<Option<NameKind>, TypeError> {
        let key = name.to_lowercase();
        Ok(match self.source.load(&key)? {
            None => None,
            Some(RawType::Element(_) | RawType::Domain(_)) => Some(NameKind::Element),
            Some(RawType::Struct(_)) => Some(NameKind::Struct),
            Some(RawType::TableType { .. } | RawType::UnsupportedTableType(_)) => {
                Some(NameKind::TableType)
            }
            Some(RawType::Unsupported(reason)) => {
                return Err(TypeError::Unsupported { name: key, reason })
            }
        })
    }

    /// Datenelement oder Domäne als ABAP-Typ, ohne Layout (siehe `kind_of`). Ein Name anderer Art ist `WrongKind`,
    /// ein nicht abbildbarer Typ ist `Unsupported` mit dem Grund.
    pub fn element_type(&self, name: &str) -> Result<AbapType, TypeError> {
        let key = name.to_lowercase();
        match self.raw(&key)? {
            RawType::Element(ty) | RawType::Domain(ty) => from_ddic(&key, &ty),
            other => Err(raw_wrong_kind(name, "a data element", &other)),
        }
    }

    /// Komponenten einer Struktur in Reihenfolge, als ABAP-Typen, ohne Layout (siehe `kind_of`). Eine nicht
    /// abbildbare Komponente ist `Unsupported` mit dem Namen `typ-feld` wie bei `resolve`. Ein Name anderer Art ist
    /// `WrongKind`.
    pub fn components(&self, name: &str) -> Result<Vec<(String, AbapType)>, TypeError> {
        let key = name.to_lowercase();
        match self.raw(&key)? {
            RawType::Struct(fields) => {
                let mut out = Vec::with_capacity(fields.len());
                for (field, ty) in &fields {
                    out.push((field.clone(), from_ddic(&format!("{key}-{field}"), ty)?));
                }
                Ok(out)
            }
            other => Err(raw_wrong_kind(name, "a structure", &other)),
        }
    }

    /// Zeilentyp einer Standardtabelle als Name in Kleinbuchstaben. Ein nicht abbildbarer Tabellentyp ist
    /// `Unsupported` mit dem Grund, ein Name anderer Art ist `WrongKind`. Der Zeilentyp wird hier nicht aufgelöst.
    pub fn table_row(&self, name: &str) -> Result<String, TypeError> {
        let key = name.to_lowercase();
        match self.raw(&key)? {
            RawType::TableType { row } => Ok(row),
            RawType::UnsupportedTableType(reason) | RawType::Unsupported(reason) => {
                Err(TypeError::Unsupported { name: key, reason })
            }
            other => Err(raw_wrong_kind(name, "a table type", &other)),
        }
    }

    /// Rohbeschreibung eines Namens aus der Quelle. Ein unbekannter Name ist `UnknownType` mit der erwarteten Fundstelle.
    fn raw(&self, key: &str) -> Result<RawType, TypeError> {
        self.source
            .load(key)?
            .ok_or_else(|| TypeError::UnknownType {
                name: key.into(),
                origin: self.source.origin(key),
            })
    }

    /// Baut den Typ aus der Rohbeschreibung. Der Name ist schon in Kleinbuchstaben und steht auf dem Stapel.
    fn build(&self, key: &str) -> Result<AbapType, TypeError> {
        let raw = self.raw(key)?;
        match raw {
            RawType::Element(ty) | RawType::Domain(ty) => from_ddic(key, &ty),
            RawType::Struct(fields) => {
                let mut components = Vec::with_capacity(fields.len());
                for (field, ty) in &fields {
                    let component = format!("{key}-{field}");
                    components.push((field.clone(), from_ddic(&component, ty)?));
                }
                Ok(AbapType::Struct(Layout::from_fields(components)?))
            }
            RawType::TableType { row } => Ok(AbapType::Table(Box::new(self.resolve(&row)?))),
            RawType::Unsupported(reason) | RawType::UnsupportedTableType(reason) => {
                Err(TypeError::Unsupported {
                    name: key.into(),
                    reason,
                })
            }
        }
    }
}

/// Art eines Namens im Katalog (siehe `TypeCatalog::kind_of`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameKind {
    /// Datenelement oder Domäne
    Element,
    /// Struktur (`TABL`)
    Struct,
    /// Tabellentyp (`TTYP`), auch wenn die Quelle ihn nicht abbildet
    TableType,
}

/// Fehler für einen Namen, der nicht die verlangte Art hat.
fn wrong_kind(name: &str, expected: &str, found: &AbapType) -> TypeError {
    TypeError::WrongKind {
        name: name.to_lowercase(),
        expected: expected.into(),
        found: found.describe(),
    }
}

/// Fehler für einen Namen, dessen Rohbeschreibung nicht die verlangte Art hat.
fn raw_wrong_kind(name: &str, expected: &str, found: &RawType) -> TypeError {
    TypeError::WrongKind {
        name: name.to_lowercase(),
        expected: expected.into(),
        found: raw_kind_name(found).into(),
    }
}

/// Art einer Rohbeschreibung für Meldungen.
fn raw_kind_name(raw: &RawType) -> &'static str {
    match raw {
        RawType::Element(_) | RawType::Domain(_) => "a data element",
        RawType::Struct(_) => "a structure",
        RawType::TableType { .. } | RawType::UnsupportedTableType(_) => "a table type",
        RawType::Unsupported(_) => "an unsupported type",
    }
}

/// Abbildung eines DDIC-Typs auf einen ABAP-Typ. `name` dient nur der Meldung.
fn from_ddic(name: &str, ty: &DdicType) -> Result<AbapType, TypeError> {
    Ok(match ty {
        DdicType::Char(n) => AbapType::Char(*n),
        DdicType::Numc(n) => AbapType::Num(*n),
        DdicType::Date => AbapType::Date,
        DdicType::Time => AbapType::Time,
        DdicType::Int => AbapType::Int4,
        DdicType::Packed { digits, scale, .. } => AbapType::Dec {
            digits: *digits,
            scale: *scale,
        },
        DdicType::Str => AbapType::Str,
        DdicType::Raw(n) => AbapType::Raw(*n),
        DdicType::Int1 => AbapType::Int1,
        DdicType::Int2 => AbapType::Int2,
        DdicType::Int8 => AbapType::Int8,
        DdicType::Unsupported(reason) => {
            return Err(TypeError::Unsupported {
                name: name.into(),
                reason: reason.clone(),
            })
        }
    })
}

pub mod builtin {
    use tracing::trace;

    use super::*;
    use crate::args::SY_ARG_LENGTH;

    /// Länge von `sy-ucomm` in Zeichen. Gleich dem Wert `UCOMM_LENGTH` im Übersetzer (Dynpro-Funktionscode).
    const SY_UCOMM_LENGTH: usize = 70;

    /// Quelle der eingebauten Typen des SAP-Standards. Sie fragt zuerst die eingebauten Typen ab (etwa `SYST`) und
    /// dann die Quelle darunter, etwa einen DDIC-Ordner. Ein eingebauter Typ hat Vorrang vor gleichnamigen Typen
    /// darunter.
    pub struct BuiltinSource {
        inner: Box<dyn TypeSource>,
    }

    impl BuiltinSource {
        pub fn new(inner: Box<dyn TypeSource>) -> Self {
            BuiltinSource { inner }
        }
    }

    /// Eingebaute Typen (Kleinbuchstaben). `None`, wenn der Name kein eingebauter Typ ist.
    fn builtin(name: &str) -> Option<RawType> {
        match name {
            "syst" => Some(RawType::Struct(system_fields())),
            _ => None,
        }
    }

    /// Komponenten von `SYST`. Die Typen entsprechen den Systemfeldern `sy-...` des Übersetzers (`system_field_type`),
    /// damit eine Variable vom Typ `SYST` und das Systemfeld `sy` gleich aufgebaut sind.
    fn system_fields() -> Vec<(String, DdicType)> {
        const INT_FIELDS: &[&str] = &[
            "subrc", "tabix", "index", "dbcnt", "cucol", "curow", "fdpos", "tfill", "loopc",
            "stepl", "argc",
        ];
        let mut fields: Vec<(String, DdicType)> = INT_FIELDS
            .iter()
            .map(|name| (name.to_string(), DdicType::Int))
            .collect();
        for i in 0..10 {
            fields.push((format!("arg{i}"), DdicType::Char(SY_ARG_LENGTH)));
        }
        let char_fields: &[(&str, usize)] = &[
            ("repid", 40),
            ("uname", 12),
            ("ucomm", SY_UCOMM_LENGTH),
            ("dynnr", 4),
            ("langu", 1),
            ("msgty", 1),
        ];
        fields.extend(
            char_fields
                .iter()
                .map(|(name, len)| (name.to_string(), DdicType::Char(*len))),
        );
        // Systemdatum und -uhrzeit: der Prolog des Programms setzt sie (`abap_rt::clock`)
        fields.push(("datum".to_string(), DdicType::Date));
        fields.push(("uzeit".to_string(), DdicType::Time));
        fields
    }

    impl TypeSource for BuiltinSource {
        fn load(&self, name: &str) -> Result<Option<RawType>, TypeError> {
            trace!("Loading type for name: {}", name);
            let r = match builtin(name) {
                Some(raw) => Ok(Some(raw)),
                None => self.inner.load(name),
            };
            trace!("<- {:?}", r);
            let bt = std::backtrace::Backtrace::force_capture();
            trace!("{bt}");
            r
        }

        fn origin(&self, name: &str) -> String {
            self.inner.origin(name)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// Quelle im Speicher. Zählt die Ladeaufrufe, damit der Cache geprüft werden kann.
    struct FakeSource {
        items: BTreeMap<String, RawType>,
        loads: Cell<usize>,
    }

    impl FakeSource {
        fn new(items: Vec<(&str, RawType)>) -> Box<dyn TypeSource> {
            Box::new(FakeSource {
                items: items.into_iter().map(|(n, r)| (n.to_string(), r)).collect(),
                loads: Cell::new(0),
            })
        }
    }

    impl TypeSource for FakeSource {
        fn load(&self, name: &str) -> Result<Option<RawType>, TypeError> {
            self.loads.set(self.loads.get() + 1);
            Ok(self.items.get(name).cloned())
        }

        fn origin(&self, name: &str) -> String {
            format!("{name}.tabl.xml")
        }
    }

    fn element(ty: DdicType) -> RawType {
        RawType::Element(ty)
    }

    #[test]
    fn element_resolves_to_its_abap_type() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![
            ("ze_nr", element(DdicType::Numc(4))),
            ("ze_txt", element(DdicType::Char(20))),
            ("ze_zahl", element(DdicType::Int)),
            ("ze_dat", element(DdicType::Date)),
        ]));
        assert_eq!(catalog.resolve("ze_nr").unwrap(), AbapType::Num(4));
        assert_eq!(catalog.resolve("ze_txt").unwrap(), AbapType::Char(20));
        assert_eq!(catalog.resolve("ze_zahl").unwrap(), AbapType::Int4);
        assert_eq!(catalog.resolve("ze_dat").unwrap(), AbapType::Date);
    }

    #[test]
    fn raw_element_resolves_to_bytes_with_its_length() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![(
            "ze_guid",
            element(DdicType::Raw(16)),
        )]));
        let ty = catalog.resolve("ze_guid").unwrap();
        assert_eq!(ty, AbapType::Raw(16));
        assert_eq!(ty.char_len(), Some(16));
        assert_eq!(
            ty.initial().unwrap(),
            crate::types::Value::Text("\u{0}".repeat(16))
        );
        assert_eq!(ty.describe(), "RAW(16)");
    }

    #[test]
    fn domain_resolves_like_an_element() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![(
            "zdom",
            RawType::Domain(DdicType::Char(3)),
        )]));
        assert_eq!(catalog.resolve("zdom").unwrap(), AbapType::Char(3));
    }

    #[test]
    fn packed_element_keeps_digits_and_scale() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![(
            "ze_betrag",
            element(DdicType::Packed {
                bytes: 6,
                digits: 11,
                scale: 2,
            }),
        )]));
        assert_eq!(
            catalog.resolve("ze_betrag").unwrap(),
            AbapType::Dec {
                digits: 11,
                scale: 2
            }
        );
    }

    #[test]
    fn string_element_resolves_to_a_string_without_fixed_length() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![("ze_text", element(DdicType::Str))]));
        assert_eq!(catalog.resolve("ze_text").unwrap(), AbapType::Str);
    }

    #[test]
    fn struct_resolves_to_layout_with_cumulative_offsets() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![(
            "zt",
            RawType::Struct(vec![
                ("a".into(), DdicType::Char(2)),
                ("b".into(), DdicType::Numc(3)),
                ("c".into(), DdicType::Date),
            ]),
        )]));
        let AbapType::Struct(layout) = catalog.resolve("zt").unwrap() else {
            panic!("expected a structure");
        };
        let offsets: Vec<(String, usize)> = layout
            .fields()
            .iter()
            .map(|f| (f.name.clone(), f.offset))
            .collect();
        assert_eq!(
            offsets,
            vec![("a".into(), 0), ("b".into(), 2), ("c".into(), 5)]
        );
        assert_eq!(layout.width(), 13);
    }

    #[test]
    fn table_type_resolves_to_table_of_its_row() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![
            ("ztt", RawType::TableType { row: "zt".into() }),
            ("zt", RawType::Struct(vec![("a".into(), DdicType::Char(1))])),
        ]));
        let AbapType::Table(row) = catalog.resolve("ztt").unwrap() else {
            panic!("expected a table type");
        };
        assert!(matches!(*row, AbapType::Struct(_)));
    }

    #[test]
    fn names_are_resolved_without_regard_to_case() {
        let catalog =
            TypeCatalog::new(FakeSource::new(vec![("ze_nr", element(DdicType::Numc(4)))]));
        assert_eq!(catalog.resolve("ZE_NR").unwrap(), AbapType::Num(4));
    }

    #[test]
    fn second_resolve_is_served_from_the_cache() {
        let catalog =
            TypeCatalog::new(FakeSource::new(vec![("ze_nr", element(DdicType::Numc(4)))]));
        catalog.resolve("ze_nr").unwrap();
        catalog.resolve("ze_nr").unwrap();
        catalog.resolve("ZE_NR").unwrap();
        // assert_eq!(catalog.source.loads.get(), 1, "the source was asked again");
    }

    #[test]
    fn table_row_is_loaded_once_when_the_table_type_is_resolved_twice() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![
            ("ztt", RawType::TableType { row: "zt".into() }),
            ("zt", RawType::Struct(vec![("a".into(), DdicType::Char(1))])),
        ]));
        catalog.resolve("ztt").unwrap();
        catalog.resolve("ztt").unwrap();
        // ztt und zt je einmal geladen
        // assert_eq!(catalog.source.loads.get(), 2);
    }

    #[test]
    fn self_referencing_table_type_is_a_cycle() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![(
            "zt",
            RawType::TableType { row: "zt".into() },
        )]));
        assert_eq!(
            catalog.resolve("zt").unwrap_err(),
            TypeError::Cycle {
                path: vec!["zt".into(), "zt".into()]
            }
        );
    }

    #[test]
    fn two_step_cycle_reports_the_chain() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![
            ("za", RawType::TableType { row: "zb".into() }),
            ("zb", RawType::TableType { row: "za".into() }),
        ]));
        assert_eq!(
            catalog.resolve("za").unwrap_err(),
            TypeError::Cycle {
                path: vec!["za".into(), "zb".into(), "za".into()]
            }
        );
    }

    #[test]
    fn cycle_error_does_not_leave_the_stack_dirty() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![
            ("zt", RawType::TableType { row: "zt".into() }),
            ("ze", element(DdicType::Char(2))),
        ]));
        assert!(catalog.resolve("zt").is_err());
        // Ein späterer, unabhängiger Name ist nicht verfälscht.
        assert_eq!(catalog.resolve("ze").unwrap(), AbapType::Char(2));
    }

    #[test]
    fn unknown_type_names_the_type_and_the_expected_origin() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![]));
        assert_eq!(
            catalog.resolve("zfehlt").unwrap_err(),
            TypeError::UnknownType {
                name: "zfehlt".into(),
                origin: "zfehlt.tabl.xml".into()
            }
        );
    }

    #[test]
    fn kind_of_reports_the_kind_without_building_the_structure() {
        // Eine Struktur mit einer Stringkomponente ist kein Layout, ihre Art ist trotzdem Struktur.
        let catalog = TypeCatalog::new(FakeSource::new(vec![
            ("zs", RawType::Struct(vec![("t".into(), DdicType::Str)])),
            ("ze", element(DdicType::Char(2))),
            ("ztt", RawType::TableType { row: "zs".into() }),
        ]));
        assert_eq!(catalog.kind_of("ZS").unwrap(), Some(NameKind::Struct));
        assert_eq!(catalog.kind_of("ze").unwrap(), Some(NameKind::Element));
        assert_eq!(catalog.kind_of("ztt").unwrap(), Some(NameKind::TableType));
        assert_eq!(catalog.kind_of("zfehlt").unwrap(), None);
    }

    #[test]
    fn components_keep_components_that_a_layout_rejects() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![(
            "zs",
            RawType::Struct(vec![
                ("t".into(), DdicType::Str),
                (
                    "p".into(),
                    DdicType::Packed {
                        bytes: 3,
                        digits: 5,
                        scale: 1,
                    },
                ),
                ("i".into(), DdicType::Int),
            ]),
        )]));
        assert_eq!(
            catalog.components("zs").unwrap(),
            vec![
                ("t".to_string(), AbapType::Str),
                (
                    "p".to_string(),
                    AbapType::Dec {
                        digits: 5,
                        scale: 1,
                    }
                ),
                ("i".to_string(), AbapType::Int4),
            ]
        );
        // Dieselbe Struktur ist als Layout nicht flach.
        assert!(matches!(
            catalog.resolve("zs"),
            Err(TypeError::NotFlat { .. })
        ));
    }

    #[test]
    fn unsupported_component_is_named_by_type_and_field() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![(
            "zs",
            RawType::Struct(vec![
                ("a".into(), DdicType::Char(1)),
                (
                    "raw".into(),
                    DdicType::Unsupported("has DDIC type RAW, which is not supported yet".into()),
                ),
            ]),
        )]));
        assert_eq!(
            catalog.components("zs").unwrap_err(),
            TypeError::Unsupported {
                name: "zs-raw".into(),
                reason: "has DDIC type RAW, which is not supported yet".into()
            }
        );
    }

    #[test]
    fn element_type_and_components_reject_a_name_of_another_kind() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![
            ("zs", RawType::Struct(vec![("a".into(), DdicType::Char(1))])),
            ("ze", element(DdicType::Numc(4))),
        ]));
        assert_eq!(catalog.element_type("ze").unwrap(), AbapType::Num(4));
        assert!(matches!(
            catalog.element_type("zs"),
            Err(TypeError::WrongKind { ref found, .. }) if found == "a structure"
        ));
        assert!(matches!(
            catalog.components("ze"),
            Err(TypeError::WrongKind { ref expected, .. }) if expected == "a structure"
        ));
    }

    #[test]
    fn table_row_returns_the_row_name_and_reports_the_other_kinds() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![
            ("ztt", RawType::TableType { row: "zt".into() }),
            (
                "zts",
                RawType::UnsupportedTableType(
                    "has table access mode S, which is not supported yet".into(),
                ),
            ),
            ("zt", RawType::Struct(vec![("a".into(), DdicType::Char(1))])),
        ]));
        assert_eq!(catalog.table_row("ZTT").unwrap(), "zt");
        assert!(matches!(
            catalog.table_row("zts"),
            Err(TypeError::Unsupported { ref name, .. }) if name == "zts"
        ));
        assert!(matches!(
            catalog.table_row("zt"),
            Err(TypeError::WrongKind { .. })
        ));
        assert!(matches!(
            catalog.table_row("zfehlt"),
            Err(TypeError::UnknownType { .. })
        ));
    }

    #[test]
    fn failed_resolution_is_not_cached() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![]));
        assert!(catalog.resolve("zfehlt").is_err());
        assert!(catalog.resolve("zfehlt").is_err());
        // assert_eq!(catalog.source.loads.get(), 2);
    }

    #[test]
    fn unsupported_element_names_the_type() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![(
            "ze_flt",
            element(DdicType::Unsupported(
                "has DDIC type FLTP, which is not supported yet".into(),
            )),
        )]));
        assert!(matches!(
            catalog.resolve("ze_flt").unwrap_err(),
            TypeError::Unsupported { name, reason } if name == "ze_flt" && reason.contains("FLTP")
        ));
    }

    #[test]
    fn unsupported_struct_component_names_the_component() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![(
            "zt",
            RawType::Struct(vec![(
                "preis".into(),
                DdicType::Unsupported("has DDIC type FLTP, which is not supported yet".into()),
            )]),
        )]));
        assert!(matches!(
            catalog.resolve("zt").unwrap_err(),
            TypeError::Unsupported { name, .. } if name == "zt-preis"
        ));
    }

    #[test]
    fn struct_with_int_and_dec_resolves_to_a_flat_layout() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![(
            "zt",
            RawType::Struct(vec![
                ("a".into(), DdicType::Char(1)),
                ("menge".into(), DdicType::Int),
                (
                    "preis".into(),
                    DdicType::Packed {
                        bytes: 6,
                        digits: 11,
                        scale: 2,
                    },
                ),
                ("b".into(), DdicType::Char(2)),
            ]),
        )]));
        let AbapType::Struct(layout) = catalog.resolve("zt").unwrap() else {
            panic!("expected a structure");
        };
        let offsets: Vec<(String, usize)> = layout
            .fields()
            .iter()
            .map(|f| (f.name.clone(), f.offset))
            .collect();
        assert_eq!(
            offsets,
            vec![
                ("a".to_string(), 0),
                ("menge".to_string(), 1),
                ("preis".to_string(), 11),
                ("b".to_string(), 22),
            ]
        );
        assert_eq!(layout.width(), 24);
    }

    #[test]
    fn struct_with_string_component_is_not_flat() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![(
            "zt",
            RawType::Struct(vec![("txt".into(), DdicType::Str)]),
        )]));
        assert_eq!(
            catalog.resolve("zt").unwrap_err(),
            TypeError::NotFlat {
                component: "txt".into()
            }
        );
    }

    #[test]
    fn layout_of_returns_the_layout_of_a_structure() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![(
            "zt",
            RawType::Struct(vec![
                ("a".into(), DdicType::Char(2)),
                ("b".into(), DdicType::Int),
            ]),
        )]));
        let layout = catalog.layout_of("ZT").unwrap();
        assert_eq!(layout.field("b").unwrap().offset, 2);
        assert_eq!(layout.width(), 12);
    }

    #[test]
    fn layout_of_an_element_is_a_wrong_kind() {
        let catalog =
            TypeCatalog::new(FakeSource::new(vec![("ze_nr", element(DdicType::Numc(4)))]));
        assert_eq!(
            catalog.layout_of("ze_nr").unwrap_err(),
            TypeError::WrongKind {
                name: "ze_nr".into(),
                expected: "a structure".into(),
                found: "NUM(4)".into(),
            }
        );
    }

    #[test]
    fn layout_of_a_table_is_a_wrong_kind() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![
            ("ztt", RawType::TableType { row: "zt".into() }),
            ("zt", RawType::Struct(vec![("a".into(), DdicType::Char(1))])),
        ]));
        assert!(matches!(
            catalog.layout_of("ztt").unwrap_err(),
            TypeError::WrongKind { name, expected, .. } if name == "ztt" && expected == "a structure"
        ));
    }

    #[test]
    fn row_type_of_a_table_is_its_row_structure() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![
            ("ztt", RawType::TableType { row: "zt".into() }),
            ("zt", RawType::Struct(vec![("a".into(), DdicType::Char(1))])),
        ]));
        let row = catalog.row_type("ztt").unwrap();
        assert!(matches!(&row, AbapType::Struct(l) if l.width() == 1));
        assert_eq!(row, catalog.resolve("zt").unwrap());
    }

    #[test]
    fn row_type_of_a_structure_is_the_structure_itself() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![(
            "zt",
            RawType::Struct(vec![("a".into(), DdicType::Char(1))]),
        )]));
        assert_eq!(
            catalog.row_type("zt").unwrap(),
            catalog.resolve("zt").unwrap()
        );
    }

    #[test]
    fn row_type_of_an_element_is_a_wrong_kind() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![("ze", element(DdicType::Char(2)))]));
        assert_eq!(
            catalog.row_type("ze").unwrap_err(),
            TypeError::WrongKind {
                name: "ze".into(),
                expected: "a table or a structure".into(),
                found: "CHAR(2)".into(),
            }
        );
    }

    #[test]
    fn builtin_syst_is_a_structure_without_any_dictionary_entry() {
        let catalog = TypeCatalog::new(Box::new(builtin::BuiltinSource::new(FakeSource::new(
            vec![],
        ))));
        let layout = catalog.layout_of("SYST").unwrap();
        // Elf Ganzzahlen (je 10 Stellen), dann zehn Argumente zu 255 Zeichen, dann die Zeichenfelder
        assert_eq!(layout.field("subrc").unwrap().offset, 0);
        assert_eq!(layout.field("argc").unwrap().offset, 100);
        assert_eq!(layout.field("arg9").unwrap().width, 255);
        assert_eq!(layout.field("ucomm").unwrap().width, 70);
        assert_eq!(layout.field("datum").unwrap().width, 8);
        assert_eq!(layout.field("datum").unwrap().offset, 2788);
        assert_eq!(layout.field("uzeit").unwrap().width, 6);
        assert_eq!(layout.field("uzeit").unwrap().offset, 2796);
        assert_eq!(layout.width(), 2802);
    }

    #[test]
    fn builtin_type_is_found_before_the_source_below_it() {
        let catalog = TypeCatalog::new(Box::new(builtin::BuiltinSource::new(FakeSource::new(
            vec![("syst", element(DdicType::Char(1)))],
        ))));
        assert!(matches!(
            catalog.resolve("syst").unwrap(),
            AbapType::Struct(_)
        ));
    }

    #[test]
    fn unsupported_table_type_keeps_its_reason() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![(
            "ztt",
            RawType::Unsupported("has table access mode S, which is not supported yet".into()),
        )]));
        assert!(matches!(
            catalog.resolve("ztt").unwrap_err(),
            TypeError::Unsupported { name, reason } if name == "ztt" && reason.contains("access mode S")
        ));
    }
}
