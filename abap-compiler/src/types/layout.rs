//! Layout einer flachen Struktur (FR-031): Felder mit Versatz und Breite in Zeichen. Versätze sind kumulativ in der
//! Reihenfolge der Struktur. Nur Komponenten mit Zeichenlänge (Char, Num, Date, Time, flache Strukturen daraus) haben
//! ein Layout; andere Komponenten machen die Struktur nicht flach (Annahme A3 in FR-031).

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
    /// Berechnet das Layout aus den Komponenten in Reihenfolge. Eine Komponente ohne Zeichenlänge ergibt
    /// `TypeError::NotFlat` mit ihrem Namen.
    pub fn from_fields(fields: Vec<(String, AbapType)>) -> Result<Layout, TypeError> {
        let mut out = Vec::with_capacity(fields.len());
        let mut offset = 0;
        for (name, ty) in fields {
            let width = ty.char_len().ok_or_else(|| TypeError::NotFlat {
                component: name.clone(),
            })?;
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

    /// Feld mit diesem Namen (Kleinbuchstaben), falls vorhanden.
    pub fn field(&self, name: &str) -> Option<&LayoutField> {
        self.fields.iter().find(|f| f.name == name)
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
    fn integer_component_makes_the_structure_not_flat() {
        let err = Layout::from_fields(fields(&[
            ("a", AbapType::Char(1)),
            ("menge", AbapType::Int4),
        ]))
        .unwrap_err();
        assert_eq!(
            err,
            TypeError::NotFlat {
                component: "menge".into()
            }
        );
    }

    #[test]
    fn packed_component_makes_the_structure_not_flat() {
        let err = Layout::from_fields(fields(&[("preis", AbapType::Dec { bytes: 6, scale: 2 })]))
            .unwrap_err();
        assert!(matches!(err, TypeError::NotFlat { component } if component == "preis"));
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
    fn empty_structure_has_width_zero() {
        let layout = Layout::from_fields(Vec::new()).unwrap();
        assert_eq!(layout.width(), 0);
        assert!(layout.fields().is_empty());
    }
}
