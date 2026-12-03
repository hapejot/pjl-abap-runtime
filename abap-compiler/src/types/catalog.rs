//! Katalog (FR-031): löst Typnamen über eine `TypeSource` auf, baut `AbapType` und hält die Ergebnisse im Cache.
//!
//! Zyklen werden über den Auflösungsstapel erkannt: Ein Name, der schon auf dem Stapel liegt, ist ein Zyklus.
//! Fehlgeschlagene Auflösungen werden nicht zwischengespeichert, damit ein späterer Versuch die Quelle erneut fragt.

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::ddic::DdicType;

use super::{AbapType, Layout, RawType, TypeError, TypeSource};

/// Katalog über einer Typquelle. Clients sehen nur `resolve`, nicht die Herkunft der Daten.
pub struct TypeCatalog<S: TypeSource> {
    source: S,
    /// Aufgelöste Typen je Name (Kleinbuchstaben)
    cache: RefCell<BTreeMap<String, AbapType>>,
    /// Namen, die gerade aufgelöst werden (für die Zyklenerkennung)
    stack: RefCell<Vec<String>>,
}

impl<S: TypeSource> TypeCatalog<S> {
    /// Katalog über dieser Quelle, zunächst ohne Cache.
    pub fn new(source: S) -> Self {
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

    /// Baut den Typ aus der Rohbeschreibung. Der Name ist schon in Kleinbuchstaben und steht auf dem Stapel.
    fn build(&self, key: &str) -> Result<AbapType, TypeError> {
        let raw = self
            .source
            .load(key)?
            .ok_or_else(|| TypeError::UnknownType {
                name: key.into(),
                origin: self.source.origin(key),
            })?;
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
            RawType::Unsupported(reason) => Err(TypeError::Unsupported {
                name: key.into(),
                reason,
            }),
        }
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
        DdicType::Unsupported(reason) => {
            return Err(TypeError::Unsupported {
                name: name.into(),
                reason: reason.clone(),
            })
        }
    })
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
        fn new(items: Vec<(&str, RawType)>) -> Self {
            FakeSource {
                items: items.into_iter().map(|(n, r)| (n.to_string(), r)).collect(),
                loads: Cell::new(0),
            }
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
        assert_eq!(catalog.source.loads.get(), 1, "the source was asked again");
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
        assert_eq!(catalog.source.loads.get(), 2);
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
    fn failed_resolution_is_not_cached() {
        let catalog = TypeCatalog::new(FakeSource::new(vec![]));
        assert!(catalog.resolve("zfehlt").is_err());
        assert!(catalog.resolve("zfehlt").is_err());
        assert_eq!(catalog.source.loads.get(), 2);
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
