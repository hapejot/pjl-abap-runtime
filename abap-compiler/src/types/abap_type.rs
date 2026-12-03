//! ABAP-Typen des Moduls (FR-031): Kategorien, Längen, Initialwert und Einpassen eines Textes.
//!
//! Keine Abbildung auf SAP-Typcodes: die gehört an die Grenze zum Wrapper. Die Regeln sind Projektfestlegungen,
//! die bereits im Compiler oder in `abap-rt` gelten. Was dort offen ist, ist in FR-031 (A1 bis A6, O1 bis O8)
//! festgehalten und hier mit `TypeError::Unsupported` abgewiesen.

use super::{Layout, TypeError};

/// Physische Länge von INT4 in Stellen (FR-031, Entscheidung B aus der Messung): 10 bei allen 13 gemessenen
/// INT4-Feldern (LENG 10, INTLEN 4). Eine feste Eigenschaft des eingebauten Typs, keine Angabe aus der Quelle.
pub const INT4_DIGITS: usize = 10;

/// Bytezahl der gepackten Darstellung einer DEC-Zahl mit `digits` Ziffern: `digits / 2 + 1` (Ziffern, je zwei in
/// einem Byte, plus ein Halbbyte für das Vorzeichen). Die Regel stützt sich auf die Messung (91 DEC-Felder mit
/// INTLEN = LENG / 2 + 1). Sie ist nicht aus der SAP-Doku belegt (FR-031, Annahme).
pub fn dec_bytes(digits: usize) -> usize {
    digits / 2 + 1
}

/// Ein aufgelöster ABAP-Typ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AbapType {
    /// Zeichenfeld fester Länge in Zeichen
    Char(usize),
    /// Ziffernfeld fester Länge in Ziffern (Dynpro-Typ `n`, DDIC NUMC)
    Num(usize),
    /// Datum (DATS), 8 Zeichen
    Date,
    /// Uhrzeit (TIMS), 6 Zeichen
    Time,
    /// 1-Byte-Ganzzahl (INT1)
    Int1,
    /// 2-Byte-Ganzzahl (INT2)
    Int2,
    /// 4-Byte-Ganzzahl (INT4, Typ `i`)
    Int4,
    /// 8-Byte-Ganzzahl (INT8)
    Int8,
    /// Gepackte Dezimalzahl: Ziffernzahl (LENG, einschließlich Nachkommastellen) und Nachkommastellen. Die Bytezahl
    /// ist daraus abgeleitet (`dec_bytes`), nicht aus der Quelle (FR-031, Entscheidung A).
    Dec { digits: usize, scale: usize },
    /// Zeichenkette variabler Länge (STRG). Keine feste Größe: das Einpassen kürzt nicht (FR-031, Festlegung 5).
    Str,
    /// Flache Struktur mit Layout in Zeichen
    Struct(Layout),
    /// Interne Tabelle mit diesem Zeilentyp
    Table(Box<AbapType>),
}

/// Initialwert eines Typs: Text für die Zeichenarten, Zahl für die Ganzzahlen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Text(String),
    Int(i64),
}

impl AbapType {
    /// Name des Typs für Meldungen, z. B. `CHAR(3)` oder `NUM(4)`.
    pub fn describe(&self) -> String {
        match self {
            AbapType::Char(n) => format!("CHAR({n})"),
            AbapType::Num(n) => format!("NUM({n})"),
            AbapType::Date => "DATE".into(),
            AbapType::Time => "TIME".into(),
            AbapType::Int1 => "INT1".into(),
            AbapType::Int2 => "INT2".into(),
            AbapType::Int4 => "INT4".into(),
            AbapType::Int8 => "INT8".into(),
            AbapType::Dec { digits, scale } => format!("DEC({digits}, {scale})"),
            AbapType::Str => "STRING".into(),
            AbapType::Struct(l) => format!("STRUCTURE ({} characters)", l.width()),
            AbapType::Table(row) => format!("TABLE OF {}", row.describe()),
        }
    }

    /// Länge in Zeichen, also die physische Länge (FR-031, Festlegung 5): Char, Num, Date, Time, INT4 (10 Stellen),
    /// DEC (Ziffernzahl) und flache Strukturen aus diesen Komponenten. `None` für INT1, INT2 und INT8, die noch keine
    /// feste Länge haben (O8), für Strings (variable Länge) und für Tabellen.
    pub fn char_len(&self) -> Option<usize> {
        match self {
            AbapType::Char(n) | AbapType::Num(n) => Some(*n),
            AbapType::Date => Some(8),
            AbapType::Time => Some(6),
            AbapType::Int4 => Some(INT4_DIGITS),
            AbapType::Dec { digits, .. } => Some(*digits),
            AbapType::Struct(l) => Some(l.width()),
            _ => None,
        }
    }

    /// Länge in Bytes. Zeichenarten zählen 2 Byte je Zeichen (UTF-16). Ganzzahlen haben ihre Binärgröße, gepackte
    /// Zahlen die aus der Ziffernzahl abgeleitete Bytezahl (`dec_bytes`). Eine Struktur ist die Summe ihrer
    /// Komponenten. `None` für Strings und Tabellen.
    pub fn byte_len(&self) -> Option<usize> {
        match self {
            AbapType::Int1 => Some(1),
            AbapType::Int2 => Some(2),
            AbapType::Int4 => Some(4),
            AbapType::Int8 => Some(8),
            AbapType::Dec { digits, .. } => Some(dec_bytes(*digits)),
            AbapType::Struct(l) => l.fields().iter().map(|f| f.ty.byte_len()).sum(),
            AbapType::Str | AbapType::Table(_) => None,
            other => other.char_len().map(|n| 2 * n),
        }
    }

    /// Initialwert: Leerzeichen für `c`, Nullen für `n`, `00000000` für `d`, `000000` für `t`, 0 für die Ganzzahlen,
    /// leerer Text für Strings (ABAP-Standard, nicht gegen sap-specialist geprüft). Für gepackte Zahlen und Tabellen
    /// ist der Initialwert nicht definiert (FR-031, A6); dann gibt es `TypeError::Unsupported`.
    pub fn initial(&self) -> Result<Value, TypeError> {
        match self {
            AbapType::Char(n) => Ok(Value::Text(" ".repeat(*n))),
            AbapType::Num(n) => Ok(Value::Text("0".repeat(*n))),
            AbapType::Date => Ok(Value::Text("00000000".into())),
            AbapType::Time => Ok(Value::Text("000000".into())),
            AbapType::Int1 | AbapType::Int2 | AbapType::Int4 | AbapType::Int8 => Ok(Value::Int(0)),
            AbapType::Str => Ok(Value::Text(String::new())),
            AbapType::Struct(l) => Ok(Value::Text(l.initial_text()?)),
            AbapType::Dec { .. } | AbapType::Table(_) => {
                Err(unsupported(self, "its initial value is not defined yet"))
            }
        }
    }

    /// Passt einen Text in den Typ ein und liefert den Feldinhalt als Text.
    ///
    /// - `Char(n)`: rechts mit Leerzeichen auffüllen, rechts kürzen (Länge in UTF-16-Einheiten). Ein Schnitt, der ein
    ///   Surrogatpaar teilt, ist `SplitSurrogate`.
    /// - `Num(n)`: Leerraum am Rand wird entfernt (wie `abap-rt/src/rfc.rs`, `num_bytes`), ein leerer Text ergibt
    ///   `0...0`, sonst links mit Nullen auffüllen. Nicht-Ziffern sind `NotDigits`, zu viele Stellen sind `Overflow`.
    ///   Es wird nicht gekürzt.
    ///
    /// - `Str`: der Text bleibt unverändert, weil der Typ keine feste Größe hat (Festlegung 5).
    ///
    /// Für Ganzzahlen, gepackte Zahlen, Datum, Uhrzeit und Tabellen ist das Einpassen nicht definiert (FR-031, A6)
    /// und liefert `Unsupported`.
    pub fn fit(&self, text: &str) -> Result<String, TypeError> {
        match self {
            AbapType::Char(n) => fit_char(*n, text, &self.describe()),
            AbapType::Num(n) => fit_num(*n, text, &self.describe()),
            AbapType::Str => Ok(text.to_string()),
            _ => Err(unsupported(self, "fitting text into it is not defined yet")),
        }
    }
}

fn unsupported(ty: &AbapType, reason: &str) -> TypeError {
    TypeError::Unsupported {
        name: ty.describe(),
        reason: reason.into(),
    }
}

/// `CHAR(n)`: auffüllen oder kürzen, in UTF-16-Einheiten gezählt.
fn fit_char(n: usize, text: &str, target: &str) -> Result<String, TypeError> {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    if units.len() <= n {
        units.resize(n, u16::from(b' '));
    } else {
        // Der Schnitt bei `n` teilt ein Surrogatpaar, wenn die Einheit an dieser Stelle ein tiefes Surrogat ist.
        let cut_splits_pair = (0xDC00..=0xDFFF).contains(&units[n]);
        if cut_splits_pair {
            return Err(TypeError::SplitSurrogate {
                target: target.into(),
            });
        }
        units.truncate(n);
    }
    Ok(String::from_utf16_lossy(&units))
}

/// `NUM(n)`: wie `abap-rt/src/rfc.rs` (`num_bytes`). Der Text wird am Rand von Leerraum befreit.
fn fit_num(n: usize, text: &str, target: &str) -> Result<String, TypeError> {
    let digits = text.trim();
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(TypeError::NotDigits {
            target: target.into(),
            value: text.into(),
        });
    }
    if digits.len() > n {
        return Err(TypeError::Overflow {
            target: target.into(),
            value: text.into(),
        });
    }
    Ok(format!("{digits:0>n$}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(v: Value) -> String {
        match v {
            Value::Text(s) => s,
            other => panic!("expected text, got {other:?}"),
        }
    }

    #[test]
    fn character_lengths_are_in_characters_and_bytes_in_utf16() {
        assert_eq!(AbapType::Char(3).char_len(), Some(3));
        assert_eq!(AbapType::Char(3).byte_len(), Some(6));
        assert_eq!(AbapType::Num(4).byte_len(), Some(8));
        assert_eq!(AbapType::Date.char_len(), Some(8));
        assert_eq!(AbapType::Time.byte_len(), Some(12));
    }

    #[test]
    fn integer_lengths_are_binary_sizes() {
        assert_eq!(AbapType::Int1.byte_len(), Some(1));
        assert_eq!(AbapType::Int2.byte_len(), Some(2));
        assert_eq!(AbapType::Int4.byte_len(), Some(4));
        assert_eq!(AbapType::Int8.byte_len(), Some(8));
    }

    #[test]
    fn int4_is_ten_digits_wide_whatever_the_source_says() {
        assert_eq!(INT4_DIGITS, 10);
        assert_eq!(AbapType::Int4.char_len(), Some(10));
        assert_eq!(AbapType::Int4.byte_len(), Some(4));
    }

    #[test]
    fn int1_int2_int8_have_no_fixed_length_in_characters_yet() {
        assert_eq!(AbapType::Int1.char_len(), None);
        assert_eq!(AbapType::Int2.char_len(), None);
        assert_eq!(AbapType::Int8.char_len(), None);
    }

    #[test]
    fn packed_length_is_the_digit_count_and_bytes_are_derived() {
        let dec = AbapType::Dec {
            digits: 11,
            scale: 2,
        };
        assert_eq!(dec.char_len(), Some(11));
        assert_eq!(dec.byte_len(), Some(6));
        assert_eq!(dec.describe(), "DEC(11, 2)");
    }

    #[test]
    fn packed_byte_count_matches_the_measured_pairs() {
        // Paare (LENG, INTLEN) aus der Messtabelle in FR-031 (Messung Schritt C, H20). Nur gemessene Werte.
        for (digits, bytes) in [
            (1, 1),
            (3, 2),
            (4, 3),
            (5, 3),
            (11, 6),
            (15, 8),
            (21, 11),
            (28, 15),
        ] {
            assert_eq!(dec_bytes(digits), bytes, "LENG {digits}");
        }
    }

    #[test]
    fn dec_lengths_10_and_11_are_distinguishable_by_their_digit_count() {
        let ten = AbapType::Dec {
            digits: 10,
            scale: 2,
        };
        let eleven = AbapType::Dec {
            digits: 11,
            scale: 2,
        };
        assert_ne!(ten, eleven);
        assert_eq!(ten.char_len(), Some(10));
        assert_eq!(eleven.char_len(), Some(11));
        // Beide ergeben 6 Bytes, der Unterschied liegt in der Ziffernzahl.
        assert_eq!(ten.byte_len(), eleven.byte_len());
    }

    #[test]
    fn string_has_no_fixed_length() {
        assert_eq!(AbapType::Str.char_len(), None);
        assert_eq!(AbapType::Str.byte_len(), None);
        assert_eq!(text(AbapType::Str.initial().unwrap()), "");
    }

    #[test]
    fn string_fit_keeps_the_text_without_cutting() {
        let long = "ein sehr langer Text ohne feste Größe, der nicht gekürzt wird";
        assert_eq!(AbapType::Str.fit(long).unwrap(), long);
        assert_eq!(AbapType::Str.fit("").unwrap(), "");
    }

    #[test]
    fn initial_values_of_character_types() {
        assert_eq!(text(AbapType::Char(3).initial().unwrap()), "   ");
        assert_eq!(text(AbapType::Num(4).initial().unwrap()), "0000");
        assert_eq!(text(AbapType::Date.initial().unwrap()), "00000000");
        assert_eq!(text(AbapType::Time.initial().unwrap()), "000000");
    }

    #[test]
    fn initial_values_of_integers_are_zero() {
        for ty in [
            AbapType::Int1,
            AbapType::Int2,
            AbapType::Int4,
            AbapType::Int8,
        ] {
            assert_eq!(ty.initial().unwrap(), Value::Int(0), "{}", ty.describe());
        }
    }

    #[test]
    fn initial_value_of_packed_number_is_unsupported() {
        let err = AbapType::Dec {
            digits: 11,
            scale: 2,
        }
        .initial()
        .unwrap_err();
        assert!(matches!(err, TypeError::Unsupported { name, .. } if name.starts_with("DEC")));
    }

    #[test]
    fn char_fit_pads_on_the_right() {
        assert_eq!(AbapType::Char(5).fit("ab").unwrap(), "ab   ");
    }

    #[test]
    fn char_fit_cuts_on_the_right() {
        assert_eq!(AbapType::Char(3).fit("abcde").unwrap(), "abc");
    }

    #[test]
    fn char_fit_counts_utf16_units_and_refuses_to_split_a_pair() {
        // U+1F600 sind zwei UTF-16-Einheiten. Ein Schnitt nach einer Einheit teilt das Paar.
        let err = AbapType::Char(1).fit("\u{1F600}").unwrap_err();
        assert!(matches!(err, TypeError::SplitSurrogate { target } if target == "CHAR(1)"));
        assert_eq!(AbapType::Char(2).fit("\u{1F600}").unwrap(), "\u{1F600}");
    }

    #[test]
    fn num_fit_pads_with_leading_zeros() {
        assert_eq!(AbapType::Num(6).fit("42").unwrap(), "000042");
    }

    #[test]
    fn num_fit_of_empty_text_is_all_zeros() {
        assert_eq!(AbapType::Num(3).fit("").unwrap(), "000");
    }

    #[test]
    fn num_fit_removes_blanks_at_the_edges() {
        assert_eq!(AbapType::Num(4).fit("  7 ").unwrap(), "0007");
    }

    #[test]
    fn num_fit_overflow_is_an_error_not_a_cut() {
        let err = AbapType::Num(3).fit("12345").unwrap_err();
        assert_eq!(
            err,
            TypeError::Overflow {
                target: "NUM(3)".into(),
                value: "12345".into()
            }
        );
    }

    #[test]
    fn num_fit_rejects_non_digits() {
        let err = AbapType::Num(4).fit("12a4").unwrap_err();
        assert_eq!(
            err,
            TypeError::NotDigits {
                target: "NUM(4)".into(),
                value: "12a4".into()
            }
        );
        assert!(matches!(
            AbapType::Num(4).fit("-12"),
            Err(TypeError::NotDigits { .. })
        ));
    }

    #[test]
    fn fitting_is_not_defined_for_integers() {
        assert!(matches!(
            AbapType::Int4.fit("1"),
            Err(TypeError::Unsupported { .. })
        ));
    }
}
