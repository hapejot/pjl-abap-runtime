//! Datumstyp `d` (DATS), FR-011.
//!
//! Speicher: 8 Zeichen `JJJJMMTT`. Initialwert ist `00000000` (Festlegung 1). Ein Datum enthält nie
//! Leerzeichen.
//!
//! Festlegungen des Auftrags (2026-11-28, nicht vollständig im ABAP-Standard belegt):
//! - Zuweisung eines Zeichenwerts an `d`: enthält der auf 8 Stellen gebrachte Wert ein Leerzeichen (auch ein
//!   leerer oder blanker Wert), wird der Initialwert `00000000` gesetzt (Festlegung 2). Die SAP-Doku belegt
//!   nur die Regel "erste acht Stellen als JJJJMMTT" (Snippet, nicht am Volltext geprüft).
//! - Ausgabe: fest 10 Zeichen. Der Initialwert wird als 10 Leerzeichen ausgegeben, ein Datum als `TT.MM.JJJJ`
//!   (Festlegung 3 und 4). Die SAP-Doku belegt das Format nicht, es ist eine Projektfestlegung.
//! - Annahme: Ein Wert aus 8 Zeichen, die keine Ziffern sind, wird unverändert in 10 Zeichen ausgegeben
//!   (linksbündig, rechts mit Leerzeichen). Die Doku sagt zu ungültigen Werten nur "kein Laufzeitfehler".
//! - Dynpro-Eingabe: nur das Anzeigeformat `TT.MM.JJJJ` oder ein leeres Feld (Annahme, siehe Dynpro-Teil).

use crate::{out, units, BLANK};

/// Speicherlänge eines Datums in Zeichen.
pub const DATE_LEN: usize = 8;
/// Anzeigelänge eines Datums in Zeichen (Festlegung 3).
pub const DATE_DISPLAY_LEN: usize = 10;

const ZERO: u16 = b'0' as u16;

/// `true`, wenn der Wert der Initialwert `00000000` ist.
pub fn is_initial_date(value: &[u16]) -> bool {
    value.iter().all(|&c| c == ZERO)
}

/// Zuweisung eines Zeichenwerts an ein Datum: enthält der Wert ein Leerzeichen, wird `00000000` gesetzt.
/// Der Wert ist bereits auf die Länge des Datums gebracht.
pub fn normalize_date(value: &mut [u16]) {
    if value.contains(&BLANK) {
        value.iter_mut().for_each(|c| *c = ZERO);
    }
}

/// Anzeige eines Datums: immer `DATE_DISPLAY_LEN` Zeichen. Initialwert als Leerzeichen, ein Datum aus acht
/// Ziffern als `TT.MM.JJJJ`, alle anderen Werte unverändert (Annahme).
pub fn date_output_field(value: &[u16]) -> Vec<u16> {
    let digits =
        value.len() == DATE_LEN && value.iter().all(|&c| (ZERO..=b'9' as u16).contains(&c));
    if is_initial_date(value) {
        return vec![BLANK; DATE_DISPLAY_LEN];
    }
    if digits {
        let text = format!(
            "{}.{}.{}",
            String::from_utf16_lossy(&value[6..8]),
            String::from_utf16_lossy(&value[4..6]),
            String::from_utf16_lossy(&value[0..4])
        );
        return text.encode_utf16().collect();
    }
    let mut result: Vec<u16> = value.iter().take(DATE_DISPLAY_LEN).copied().collect();
    result.resize(DATE_DISPLAY_LEN, BLANK);
    result
}

/// WRITE eines Datums (Ausgabe mit der Konvertierung `DATUM` oder ohne Angabe bei Typ `d`).
///
/// # Safety
/// `ptr` muss auf `len` gültige UTF-16-Einheiten zeigen oder null sein.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_write_date(ptr: *const u16, len: u64) {
    let field = date_output_field(units(ptr, len));
    out(String::from_utf16_lossy(&field).as_bytes());
}

/// Setzt ein Datum im Speicher auf die Zuweisungsregel (siehe `normalize_date`).
///
/// # Safety
/// `ptr` muss auf `len` gültige UTF-16-Einheiten zeigen oder null sein; der Speicher wird geändert.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_date_normalize(ptr: *mut u16, len: u64) {
    if ptr.is_null() || len == 0 {
        return;
    }
    normalize_date(std::slice::from_raw_parts_mut(ptr, len as usize));
}

/// `IS INITIAL` für ein Datum: 1, wenn der Wert `00000000` ist, sonst 0.
///
/// # Safety
/// `ptr` muss auf `len` gültige UTF-16-Einheiten zeigen oder null sein.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_is_initial_date(ptr: *const u16, len: u64) -> i32 {
    i32::from(is_initial_date(units(ptr, len)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn s(v: &[u16]) -> String {
        String::from_utf16_lossy(v)
    }

    #[test]
    fn initial_date_is_eight_zeros() {
        assert!(is_initial_date(&u("00000000")));
        assert!(!is_initial_date(&u("20261120")));
        assert!(!is_initial_date(&u("        ")));
    }

    #[test]
    fn blank_value_assigned_to_date_becomes_initial() {
        let mut v = u("        ");
        normalize_date(&mut v);
        assert_eq!(s(&v), "00000000");
    }

    #[test]
    fn value_with_blank_inside_becomes_initial() {
        let mut v = u("2026    ");
        normalize_date(&mut v);
        assert_eq!(s(&v), "00000000");
    }

    #[test]
    fn full_digit_value_is_kept_by_assignment() {
        let mut v = u("20261120");
        normalize_date(&mut v);
        assert_eq!(s(&v), "20261120");
    }

    #[test]
    fn output_of_initial_date_is_ten_blanks() {
        assert_eq!(s(&date_output_field(&u("00000000"))), "          ");
    }

    #[test]
    fn output_of_date_is_day_month_year() {
        assert_eq!(s(&date_output_field(&u("20261120"))), "20.11.2026");
    }

    #[test]
    fn output_is_always_ten_characters() {
        assert_eq!(date_output_field(&u("20261120")).len(), DATE_DISPLAY_LEN);
        assert_eq!(date_output_field(&u("00000000")).len(), DATE_DISPLAY_LEN);
        assert_eq!(date_output_field(&u("abcdefgh")).len(), DATE_DISPLAY_LEN);
    }

    #[test]
    fn output_of_non_digit_value_keeps_its_characters() {
        // Annahme (nicht belegt): unverändert, auf 10 Zeichen aufgefüllt
        assert_eq!(s(&date_output_field(&u("abcdefgh"))), "abcdefgh  ");
    }
}
