//! Kommandozeilenargumente des Programms: `SY-ARGC` und `SY-ARG0` bis `SY-ARG9` (Festlegung des Projekts, siehe
//! `doc/sprache.md`, Abschnitt 5y). Argument 0 ist das erste Argument nach dem Programmnamen. Der Prolog von `main`
//! ruft die Funktionen auf, bevor die Anweisungen des Programms laufen.

/// Länge von `SY-ARG0` bis `SY-ARG9` in Zeichen.
pub const SY_ARG_LENGTH: usize = 255;

/// Anzahl der Felder `SY-ARG0` bis `SY-ARG9`.
pub const SY_ARG_COUNT: usize = 10;

/// Argumente nach dem Programmnamen als Text. Ungültige Bytes werden ersetzt.
fn argumente() -> Vec<String> {
    std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

/// Schreibt das Argument `index` in `ziel` (UTF-16, eine Einheit je Zeichen). Ein längeres Argument wird
/// abgeschnitten, ein kürzeres mit Leerzeichen aufgefüllt. Fehlt das Argument, sind alle Einheiten Leerzeichen.
fn fuellen(args: &[String], index: usize, ziel: &mut [u16]) {
    let wert: Vec<u16> = args
        .get(index)
        .map(|s| s.encode_utf16().collect())
        .unwrap_or_default();
    for (i, zeichen) in ziel.iter_mut().enumerate() {
        *zeichen = wert.get(i).copied().unwrap_or(u16::from(b' '));
    }
}

/// Anzahl der Argumente nach dem Programmnamen (`SY-ARGC`).
#[no_mangle]
pub extern "C" fn abap_rt_sy_argc() -> i32 {
    i32::try_from(argumente().len()).unwrap_or(i32::MAX)
}

/// Schreibt das Argument `index` (0 bis 9) in den Speicher `ziel` mit `len` UTF-16-Einheiten (`SY-ARGn`).
///
/// # Safety
/// `ziel` zeigt auf `len` UTF-16-Einheiten des Programms, die bis zum Programmende gültig bleiben.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_sy_arg(index: i32, ziel: *mut u16, len: u64) {
    if ziel.is_null() {
        eprintln!("Runtime error: SY-ARG{index} has no storage");
        std::process::exit(1);
    }
    let index = usize::try_from(index).unwrap_or(usize::MAX);
    let ziel = std::slice::from_raw_parts_mut(ziel, len as usize);
    fuellen(&argumente(), index, ziel);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(einheiten: &[u16]) -> String {
        String::from_utf16_lossy(einheiten)
    }

    #[test]
    fn kurzes_argument_wird_mit_leerzeichen_aufgefuellt() {
        let args = vec!["abc".to_string()];
        let mut ziel = [0u16; 6];
        fuellen(&args, 0, &mut ziel);
        assert_eq!(text(&ziel), "abc   ");
    }

    #[test]
    fn langes_argument_wird_abgeschnitten() {
        let args = vec!["abcdef".to_string()];
        let mut ziel = [0u16; 4];
        fuellen(&args, 0, &mut ziel);
        assert_eq!(text(&ziel), "abcd");
    }

    #[test]
    fn fehlendes_argument_ergibt_nur_leerzeichen() {
        let args = vec!["abc".to_string()];
        let mut ziel = [0u16; 3];
        fuellen(&args, 5, &mut ziel);
        assert_eq!(text(&ziel), "   ");
    }

    #[test]
    fn umlaute_sind_je_zeichen_eine_einheit() {
        let args = vec!["Größe".to_string()];
        let mut ziel = [0u16; 5];
        fuellen(&args, 0, &mut ziel);
        assert_eq!(text(&ziel), "Größe");
    }

    #[test]
    fn negativer_index_ergibt_nur_leerzeichen() {
        let mut ziel = [0u16; 2];
        let args = vec!["x".to_string()];
        let index = usize::try_from(-1i32).unwrap_or(usize::MAX);
        fuellen(&args, index, &mut ziel);
        assert_eq!(text(&ziel), "  ");
    }
}
