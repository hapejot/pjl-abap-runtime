//! Systemdatum und Systemuhrzeit (`SY-DATUM`, `SY-UZEIT`, `doc/sprache.md`, Abschnitt 2a). Der Prolog des Programms setzt
//! beide Felder einmal beim Start, aus demselben Zeitpunkt.
//!
//! Festlegung des Projekts: Die Zeit ist UTC. Die Zeitzone des Application Servers ist noch nicht festgelegt, und die
//! Standardbibliothek liefert die lokale Zeit nicht.

use std::time::{SystemTime, UNIX_EPOCH};

/// Länge von `SY-UZEIT` in Zeichen (`HHMMSS`).
pub const TIME_LEN: usize = 6;

/// Länge von `SY-DATUM` in Zeichen (`JJJJMMTT`).
pub const DATE_LEN: usize = 8;

/// Datum (`JJJJMMTT`) und Uhrzeit (`HHMMSS`) des aktuellen Zeitpunkts in UTC.
pub fn jetzt() -> (String, String) {
    let sekunden = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let sekunden = i64::try_from(sekunden).unwrap_or(i64::MAX);
    let (jahr, monat, tag) = gregorianisch(sekunden.div_euclid(86_400));
    let rest = sekunden.rem_euclid(86_400);
    (
        format!("{jahr:04}{monat:02}{tag:02}"),
        format!("{:02}{:02}{:02}", rest / 3600, rest % 3600 / 60, rest % 60),
    )
}

/// Gregorianisches Datum (Jahr, Monat, Tag) zu einer Anzahl Tage seit 1970-01-01 (Algorithmus nach H. Hinnant).
fn gregorianisch(tage: i64) -> (i64, i64, i64) {
    let z = tage + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let tag = doy - (153 * mp + 2) / 5 + 1;
    let monat = if mp < 10 { mp + 3 } else { mp - 9 };
    let jahr = yoe + era * 400 + i64::from(monat <= 2);
    (jahr, monat, tag)
}

/// Schreibt `text` in `ziel` (UTF-16, eine Einheit je Zeichen). Fehlt Text, bleiben Leerzeichen.
fn schreibe(text: &str, ziel: &mut [u16]) {
    let mut einheiten = text.encode_utf16();
    for zeichen in ziel.iter_mut() {
        *zeichen = einheiten.next().unwrap_or(u16::from(b' '));
    }
}

/// Schreibt Systemdatum und Systemuhrzeit aus demselben Zeitpunkt in den Speicher des Programms (`SY-DATUM`,
/// `SY-UZEIT`). Beide Längen stehen im Prolog fest (`DATE_LEN`, `TIME_LEN`).
///
/// # Safety
/// `datum` zeigt auf `datum_len` UTF-16-Einheiten und `uzeit` auf `uzeit_len` Einheiten des Programms, die bis zum
/// Programmende gültig bleiben.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_sy_now(
    datum: *mut u16,
    datum_len: u64,
    uzeit: *mut u16,
    uzeit_len: u64,
) {
    if datum.is_null() || uzeit.is_null() {
        eprintln!("Runtime error: SY-DATUM or SY-UZEIT has no storage");
        std::process::exit(1);
    }
    let (datum_text, uzeit_text) = jetzt();
    schreibe(
        &datum_text,
        std::slice::from_raw_parts_mut(datum, datum_len as usize),
    );
    schreibe(
        &uzeit_text,
        std::slice::from_raw_parts_mut(uzeit, uzeit_len as usize),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gregorianisches_datum_zu_tagen_seit_1970() {
        assert_eq!(gregorianisch(0), (1970, 1, 1));
        assert_eq!(gregorianisch(11_017), (2000, 3, 1));
        assert_eq!(gregorianisch(18_993), (2022, 1, 1));
        // 2000 war ein Schaltjahr: der 29. Februar existiert
        assert_eq!(gregorianisch(11_016), (2000, 2, 29));
    }

    #[test]
    fn jetzt_hat_die_festen_längen() {
        let (datum, uzeit) = jetzt();
        assert_eq!(datum.len(), DATE_LEN);
        assert_eq!(uzeit.len(), TIME_LEN);
        assert!(datum.starts_with("20"));
        assert!(datum.chars().all(|c| c.is_ascii_digit()));
        assert!(uzeit.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn schreiben_füllt_mit_leerzeichen() {
        let mut ziel = [0u16; 4];
        schreibe("ab", &mut ziel);
        assert_eq!(String::from_utf16_lossy(&ziel), "ab  ");
    }
}
