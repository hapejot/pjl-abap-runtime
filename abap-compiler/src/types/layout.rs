//! Layout einer Struktur (FR-031): Felder mit Versatz und Breite in Zeichen. Versätze sind kumulativ in der
//! Reihenfolge der Struktur. Die Breite ist die physische Länge (Festlegung 5): Stellen für DEC und INT4 (10), Zeichen
//! für die Zeichenarten. Die Regel „Versätze in Zeichen“ ist eine Annahme und nicht belegt (FR-031, O2).
//! Tabellen und Strings haben keine feste Länge und machen die Struktur nicht flach (NotFlat).

use super::{AbapType, TypeError, Value};

/// Ein Feld eines Layouts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutField {
    /// Name der Komponente in Kleinbuchstaben (wie in `ddic.rs`)
    pub name: String,
    /// Typ der Komponente
    pub ty: AbapType,
    /// Versatz in Zeichen ab Beginn der Struktur
    pub offset: usize,
    /// Breite in Zeichen
    pub width: usize,
}

/// Layout einer flachen Struktur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    fields: Vec<LayoutField>,
    width: usize,
}

impl Layout {
    /// Berechnet das Layout aus den Komponenten in Reihenfolge. Eine Komponente ohne Länge in Zeichen (Tabelle,
    /// String) ergibt `TypeError::NotFlat` mit ihrem Namen. INT1, INT2 und INT8 ohne festgelegte Länge ergeben
    /// `TypeError::Unsupported`.
    pub fn from_fields(fields: Vec<(String, AbapType)>) -> Result<Layout, TypeError> {
        let mut out = Vec::with_capacity(fields.len());
        let mut offset = 0;
        for (name, ty) in fields {
            let width = match ty.char_len() {
                Some(width) => width,
                None => return Err(no_length(name, &ty)),
            };
            out.push(LayoutField {
                name,
                ty,
                offset,
                width,
            });
            offset += width;
        }
        Ok(Layout {
            fields: out,
            width: offset,
        })
    }

    /// Felder in Reihenfolge der Struktur.
    pub fn fields(&self) -> &[LayoutField] {
        &self.fields
    }

    /// Gesamtbreite der Struktur in Zeichen.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Feld mit diesem Namen, falls vorhanden. Groß- und Kleinschreibung spielt keine Rolle (wie bei `resolve`).
    pub fn field(&self, name: &str) -> Option<&LayoutField> {
        let key = name.to_lowercase();
        self.fields.iter().find(|f| f.name == key)
    }

    /// Initialwert der Struktur als Text: die Initialwerte der Felder hintereinander. Ein Feld ohne Textwert
    /// ergibt den Fehler seines Typs.
    pub fn initial_text(&self) -> Result<String, TypeError> {
        let mut text = String::with_capacity(self.width);
        for f in &self.fields {
            match f.ty.initial()? {
                Value::Text(s) => text.push_str(&s),
                Value::Int(_) => {
                    return Err(TypeError::Unsupported {
                        name: f.name.clone(),
                        reason: "an integer component has no text initial value".into(),
                    })
                }
            }
        }
        Ok(text)
    }
}

/// Fehler für eine Komponente ohne Länge in Zeichen. Tabellen und Strings sind nicht flach (`NotFlat`). Die
/// Ganzzahlen INT1, INT2 und INT8 haben noch keine festgelegte Länge (FR-031, O8) und sind deshalb `Unsupported`.
fn no_length(component: String, ty: &AbapType) -> TypeError {
    match ty {
        AbapType::Int1 | AbapType::Int2 | AbapType::Int8 => TypeError::Unsupported {
            name: component,
            reason: format!(
                "{} has no fixed length in characters yet (FR-031, O8)",
                ty.describe()
            ),
        },
        _ => TypeError::NotFlat { component },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(list: &[(&str, AbapType)]) -> Vec<(String, AbapType)> {
        list.iter()
            .map(|(n, t)| (n.to_string(), t.clone()))
            .collect()
    }

    #[test]
    fn offsets_are_cumulative_in_characters() {
        let layout = Layout::from_fields(fields(&[
            ("a", AbapType::Char(1)),
            ("b", AbapType::Char(2)),
            ("c", AbapType::Num(3)),
        ]))
        .unwrap();
        let offsets: Vec<(usize, usize)> = layout
            .fields()
            .iter()
            .map(|f| (f.offset, f.width))
            .collect();
        assert_eq!(offsets, vec![(0, 1), (1, 2), (3, 3)]);
        assert_eq!(layout.width(), 6);
    }

    #[test]
    fn date_and_time_take_their_character_length() {
        let layout =
            Layout::from_fields(fields(&[("d", AbapType::Date), ("t", AbapType::Time)])).unwrap();
        assert_eq!(layout.field("t").unwrap().offset, 8);
        assert_eq!(layout.width(), 14);
    }

    #[test]
    fn nested_flat_struct_counts_its_full_width() {
        let inner = Layout::from_fields(fields(&[
            ("x", AbapType::Char(2)),
            ("y", AbapType::Char(3)),
        ]))
        .unwrap();
        let outer = Layout::from_fields(fields(&[
            ("a", AbapType::Char(1)),
            ("inner", AbapType::Struct(inner)),
            ("c", AbapType::Char(4)),
        ]))
        .unwrap();
        assert_eq!(outer.field("inner").unwrap().width, 5);
        assert_eq!(outer.field("c").unwrap().offset, 6);
        assert_eq!(outer.width(), 10);
    }

    #[test]
    fn integer_component_takes_ten_characters_in_the_layout() {
        let layout = Layout::from_fields(fields(&[
            ("a", AbapType::Char(1)),
            ("menge", AbapType::Int4),
            ("c", AbapType::Char(2)),
        ]))
        .unwrap();
        assert_eq!(layout.field("menge").unwrap().offset, 1);
        assert_eq!(layout.field("menge").unwrap().width, 10);
        assert_eq!(layout.field("c").unwrap().offset, 11);
        assert_eq!(layout.width(), 13);
    }

    #[test]
    fn packed_component_takes_its_digit_count_in_the_layout() {
        let layout = Layout::from_fields(fields(&[
            ("a", AbapType::Char(2)),
            (
                "preis",
                AbapType::Dec {
                    digits: 11,
                    scale: 2,
                },
            ),
            ("c", AbapType::Char(1)),
        ]))
        .unwrap();
        assert_eq!(layout.field("preis").unwrap().offset, 2);
        assert_eq!(layout.field("preis").unwrap().width, 11);
        assert_eq!(layout.field("c").unwrap().offset, 13);
        assert_eq!(layout.width(), 14);
    }

    #[test]
    fn dec_with_length_10_and_11_gives_different_offsets() {
        let ten = Layout::from_fields(fields(&[
            (
                "x",
                AbapType::Dec {
                    digits: 10,
                    scale: 2,
                },
            ),
            ("y", AbapType::Char(1)),
        ]))
        .unwrap();
        let eleven = Layout::from_fields(fields(&[
            (
                "x",
                AbapType::Dec {
                    digits: 11,
                    scale: 2,
                },
            ),
            ("y", AbapType::Char(1)),
        ]))
        .unwrap();
        assert_eq!(ten.field("y").unwrap().offset, 10);
        assert_eq!(eleven.field("y").unwrap().offset, 11);
    }

    #[test]
    fn struct_with_int_and_dec_components_is_flat_with_offsets_in_characters() {
        let layout = Layout::from_fields(fields(&[
            ("mandt", AbapType::Char(3)),
            ("anzsn", AbapType::Int4),
            (
                "preis",
                AbapType::Dec {
                    digits: 9,
                    scale: 3,
                },
            ),
            ("datum", AbapType::Date),
        ]))
        .unwrap();
        let offsets: Vec<(String, usize, usize)> = layout
            .fields()
            .iter()
            .map(|f| (f.name.clone(), f.offset, f.width))
            .collect();
        assert_eq!(
            offsets,
            vec![
                ("mandt".to_string(), 0, 3),
                ("anzsn".to_string(), 3, 10),
                ("preis".to_string(), 13, 9),
                ("datum".to_string(), 22, 8),
            ]
        );
        assert_eq!(layout.width(), 30);
    }

    #[test]
    fn table_component_makes_the_structure_not_flat() {
        let err = Layout::from_fields(fields(&[
            ("a", AbapType::Char(1)),
            ("tab", AbapType::Table(Box::new(AbapType::Char(2)))),
        ]))
        .unwrap_err();
        assert_eq!(
            err,
            TypeError::NotFlat {
                component: "tab".into()
            }
        );
    }

    #[test]
    fn string_component_makes_the_structure_not_flat() {
        let err = Layout::from_fields(fields(&[("txt", AbapType::Str)])).unwrap_err();
        assert_eq!(
            err,
            TypeError::NotFlat {
                component: "txt".into()
            }
        );
    }

    #[test]
    fn int1_component_is_unsupported_until_its_length_is_defined() {
        let err = Layout::from_fields(fields(&[("k", AbapType::Int1)])).unwrap_err();
        assert!(matches!(err, TypeError::Unsupported { name, .. } if name == "k"));
    }

    #[test]
    fn initial_text_joins_the_initial_values_of_the_fields() {
        let layout = Layout::from_fields(fields(&[
            ("a", AbapType::Char(2)),
            ("n", AbapType::Num(3)),
            ("d", AbapType::Date),
        ]))
        .unwrap();
        // CHAR 2 leer (2 Leerzeichen), NUM 3 mit Nullen (000), DATE 00000000 (8 Nullen)
        assert_eq!(layout.initial_text().unwrap(), "  00000000000");
    }

    #[test]
    fn field_is_found_by_name_without_regard_to_case() {
        let layout = Layout::from_fields(fields(&[
            ("a", AbapType::Char(2)),
            ("menge", AbapType::Int4),
        ]))
        .unwrap();
        let menge = layout.field("MENGE").expect("field exists");
        assert_eq!((menge.offset, menge.width), (2, 10));
        assert!(layout.field("fehlt").is_none());
    }

    #[test]
    fn empty_structure_has_width_zero() {
        let layout = Layout::from_fields(Vec::new()).unwrap();
        assert_eq!(layout.width(), 0);
        assert!(layout.fields().is_empty());
    }
}
