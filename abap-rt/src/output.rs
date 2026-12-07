//! Ausgabe und Konvertierungsroutinen an einer Stelle.
//!
//! Alle Ausgabepfade (`WRITE` im Codegen, `WRITE <fs>` zur Laufzeit über `dyn_write`, Dynpro-Anzeige) rufen die
//! Funktionen dieses Moduls auf. Typregeln und Breiten stehen nur hier. Das Lowering erkennt eine Routine über
//! `Conversion::from_routine`, der Codegen übergibt sie über `Conversion::abi_code` an die Laufzeit.
//!
//! Umgesetzte eingebaute Routinen (FR-005 Stufe 1): `ALPHA` (Ausgabe und Eingabe) und `DATUM` (Ausgabe `TT.MM.JJJJ`
//! für Datumsfelder). Klassenroutinen (Stufe 2) sind keine Laufzeitsache, sie laufen über den Codegen.

use crate::convexit::alpha_output_field;
use crate::date::date_output_field;
use crate::decimal::Dec;

/// Eingebaute Konvertierungsroutine der Ausgabe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conversion {
    /// `ALPHA`: führende Nullen entfernen (nur bei rein numerischen Werten).
    Alpha,
    /// `DATUM`: Datum als `TT.MM.JJJJ`.
    Datum,
}

impl Conversion {
    /// Eingebaute Routine zu einem Namen aus dem Data Dictionary, sonst `None` (dann ist es eine Klassenroutine
    /// oder unbekannt). Groß- und Kleinschreibung spielt keine Rolle.
    pub fn from_routine(name: &str) -> Option<Self> {
        match name.to_ascii_uppercase().as_str() {
            "ALPHA" => Some(Self::Alpha),
            "DATUM" => Some(Self::Datum),
            _ => None,
        }
    }

    /// Name der Routine im Data Dictionary, für Meldungen.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Alpha => "ALPHA",
            Self::Datum => "DATUM",
        }
    }

    /// Code für die Übergabe an die Laufzeit (ABI). `0` ist keine Konvertierung, siehe `abi_code`.
    pub const fn abi_code(conversion: Option<Self>) -> u32 {
        match conversion {
            None => 0,
            Some(Self::Alpha) => 1,
            Some(Self::Datum) => 2,
        }
    }

    /// Umkehrung von `abi_code`. Unbekannte Codes sind keine Konvertierung.
    pub fn from_abi_code(code: u32) -> Option<Self> {
        match code {
            1 => Some(Self::Alpha),
            2 => Some(Self::Datum),
            _ => None,
        }
    }
}

/// Ausgabetext eines Zeichenwerts (auch `n`, `t` und `d`) mit der Konvertierung `conversion`. Die Ausgabe hat die
/// volle Länge des Wertes, wie bei `WRITE`. Ohne Konvertierung wird der Wert unverändert ausgegeben.
pub fn chars_text(value: &[u16], conversion: Option<Conversion>) -> String {
    let units = match conversion {
        None => value.to_vec(),
        Some(Conversion::Alpha) => alpha_output_field(value),
        Some(Conversion::Datum) => date_output_field(value),
    };
    String::from_utf16_lossy(&units)
}

/// Ziffern einer ganzen Zahl rechtsbündig in 10 Stellen (Projektfestlegung, siehe `doc/sprache.md` Abschnitt 7).
/// Das Vorzeichen wird nicht angehängt, das macht der Aufrufer (`int_text` oder die Dynpro-Anzeige).
pub fn int_digits(value: i64) -> String {
    format!("{:>10}", value.unsigned_abs())
}

/// Ausgabetext einer ganzen Zahl wie bei `WRITE`: Ziffern in 10 Stellen, bei negativen Zahlen das Minuszeichen
/// danach.
pub fn int_text(value: i64) -> String {
    let mut text = int_digits(value);
    if value < 0 {
        text.push('-');
    }
    text
}

/// Ausgabetext einer gepackten Zahl oder Dezimalzahl wie bei `WRITE`: Dezimalpunkt, Vorzeichen nachgestellt.
pub fn dec_text(value: &Dec) -> String {
    value.format()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn routine_names_are_recognised_without_case() {
        assert_eq!(Conversion::from_routine("ALPHA"), Some(Conversion::Alpha));
        assert_eq!(Conversion::from_routine("alpha"), Some(Conversion::Alpha));
        assert_eq!(Conversion::from_routine("DATUM"), Some(Conversion::Datum));
        assert_eq!(Conversion::from_routine("ZCL_CBAM_GJAHR"), None);
    }

    #[test]
    fn abi_codes_round_trip() {
        for conv in [None, Some(Conversion::Alpha), Some(Conversion::Datum)] {
            let code = Conversion::abi_code(conv);
            assert_eq!(code == 0, conv.is_none());
            assert_eq!(conv.and_then(|_| Conversion::from_abi_code(code)), conv);
        }
        assert_eq!(Conversion::from_abi_code(99), None);
    }

    #[test]
    fn chars_without_conversion_are_unchanged() {
        assert_eq!(chars_text(&u("0042  "), None), "0042  ");
    }

    #[test]
    fn chars_with_alpha_drop_leading_zeros() {
        assert_eq!(
            chars_text(&u("0000042 "), Some(Conversion::Alpha)),
            "42      "
        );
    }

    #[test]
    fn chars_with_datum_show_day_month_year() {
        assert_eq!(
            chars_text(&u("20261120"), Some(Conversion::Datum)),
            "20.11.2026"
        );
    }

    #[test]
    fn int_text_puts_sign_after_the_digits() {
        assert_eq!(int_text(42), "        42");
        assert_eq!(int_text(-42), "        42-");
        assert_eq!(int_text(i64::MIN), "9223372036854775808-");
    }

    #[test]
    fn int_digits_have_ten_places() {
        assert_eq!(int_digits(0), "         0");
        assert_eq!(int_digits(-7).len(), 10);
    }
}
