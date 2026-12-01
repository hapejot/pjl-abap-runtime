//! Entfernter Funktionsaufruf `CALL FUNCTION 'NAME' DESTINATION 'DEST'` (FR-023, Stufe 1).
//!
//! Dieses Modul enthält die Teile ohne SAP-SDK: die Übergabestrukturen des Codegens, die Abbildung von
//! RFC-Fehlern auf Ausnahmen und SY-SUBRC sowie die Textfelder im ABAP-Speicher (UTF-16). Der Aufruf über den
//! Wrapper `librfc-rust` steht in `rfc_sap` und braucht das Feature `rfc`.
//!
//! Kodierung (wie im Codegen):
//! - Art (`kind`): 1 CHAR, 2 NUM, 3 DATS, 4 TIMS, 5 INT4, 6 Struktur (nur CHAR-Komponenten).
//! - Richtung (`dir`): 0 EXPORTING des Aufrufers (Wert wird an den Baustein gesetzt), 1 IMPORTING des Aufrufers
//!   (Wert wird vom Baustein gelesen), 2 CHANGING (beides).
//! - Ausnahmen des Aufrufers: `DynException` aus `function.rs` (Name, Nummer; `OTHERS` fängt den Rest).
//!
//! Zuordnung der Fehler (Projektfestlegung, siehe `doc/sprache.md`, Abschnitt 5v): Verbindungsfehler
//! (RFC_COMMUNICATION_FAILURE, RFC_LOGON_FAILURE, RFC_CLOSED, RFC_TIMEOUT) sind COMMUNICATION_FAILURE; Abbruch auf
//! der Gegenseite (RFC_ABAP_RUNTIME_FAILURE, RFC_EXTERNAL_FAILURE) ist SYSTEM_FAILURE; RFC_ABAP_EXCEPTION trägt den
//! Namen der Ausnahme des Bausteins im Schlüssel. Alles andere ist ein Laufzeitfehler.
//!
//! Alle Meldungen sind feste englische Texte.

/// Art: CHAR (`c`)
pub const KIND_CHAR: i64 = 1;
/// Art: NUM (`n`)
pub const KIND_NUM: i64 = 2;
/// Art: DATS (`d`), 8 Zeichen
pub const KIND_DATE: i64 = 3;
/// Art: TIMS (`t`), 6 Zeichen
pub const KIND_TIME: i64 = 4;
/// Art: INT4 (`i`)
pub const KIND_INT: i64 = 5;
/// Art: Struktur mit CHAR-Komponenten
pub const KIND_STRUCT: i64 = 6;

/// Richtung: EXPORTING des Aufrufers, der Wert geht an den Baustein
pub const DIR_TO_FUNCTION: i64 = 0;
/// Richtung: IMPORTING des Aufrufers, der Wert kommt vom Baustein
pub const DIR_FROM_FUNCTION: i64 = 1;
/// Richtung: CHANGING des Aufrufers, in beide Richtungen
pub const DIR_CHANGING: i64 = 2;

/// Komponente einer Struktur im ABAP-Speicher (`repr(C)`, alle Felder 8 Byte).
#[repr(C)]
pub struct RemoteField {
    pub name: *const u16,
    pub name_len: u64,
    pub kind: i64,
    /// Länge in Zeichen (UTF-16-Einheiten)
    pub len: i64,
    /// Versatz in Bytes vom Anfang der Struktur
    pub offset: i64,
}

/// Aktualparameter eines entfernten Aufrufs (`repr(C)`, alle Felder 8 Byte). `data` zeigt auf den ABAP-Speicher.
#[repr(C)]
pub struct RemoteArg {
    pub name: *const u16,
    pub name_len: u64,
    pub dir: i64,
    pub kind: i64,
    /// Länge in Zeichen (UTF-16-Einheiten); bei Struktur ohne Bedeutung
    pub len: i64,
    pub data: *mut u8,
    /// Komponenten (nur bei `KIND_STRUCT`)
    pub fields: *const RemoteField,
    pub nfields: u64,
}

/// Fehler eines entfernten Aufrufs, so wie der Wrapper ihn meldet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// SDK-Fehler mit Code (`RFC_RC`), Gruppe, Schlüssel (bei `RFC_ABAP_EXCEPTION` der Name der Ausnahme),
    /// Meldungstext und ABAP-Meldung (`class type number (v1, v2, v3, v4)`, leer wenn keine vorliegt).
    Sdk {
        code: i32,
        group: i32,
        key: String,
        message: String,
        abap: String,
    },
    /// Anderer Fehler (z. B. Typ nicht unterstützt), nur als Text
    Other(String),
}

/// Ergebnis der Zuordnung eines Fehlers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// SY-SUBRC mit der Nummer der passenden Ausnahme des Aufrufers
    Subrc(i32),
    /// Laufzeitfehler, Meldung englisch
    Runtime(String),
}

/// RFC_RC-Werte aus `sapnwrfc.h` (belegt über die generierten Bindings des Wrappers).
pub const RFC_COMMUNICATION_FAILURE: i32 = 1;
pub const RFC_LOGON_FAILURE: i32 = 2;
pub const RFC_ABAP_RUNTIME_FAILURE: i32 = 3;
pub const RFC_ABAP_EXCEPTION: i32 = 5;
pub const RFC_CLOSED: i32 = 6;
pub const RFC_TIMEOUT: i32 = 8;
pub const RFC_EXTERNAL_FAILURE: i32 = 15;

/// Ordnet einen Fehler des entfernten Aufrufs den Ausnahmen des Aufrufers zu. `caller` sind die Namen und
/// Nummern der EXCEPTIONS-Liste. Ohne passenden Eintrag und ohne `OTHERS` ist es ein Laufzeitfehler.
pub fn outcome(failure: &Failure, caller: &[(String, i32)]) -> Outcome {
    let (name, message) = match failure {
        Failure::Other(text) => return Outcome::Runtime(format!("Runtime error: {text}")),
        Failure::Sdk {
            code, key, message, ..
        } => match *code {
            RFC_COMMUNICATION_FAILURE | RFC_LOGON_FAILURE | RFC_CLOSED | RFC_TIMEOUT => {
                ("COMMUNICATION_FAILURE".to_string(), message.clone())
            }
            RFC_ABAP_RUNTIME_FAILURE | RFC_EXTERNAL_FAILURE => {
                ("SYSTEM_FAILURE".to_string(), message.clone())
            }
            RFC_ABAP_EXCEPTION => (key.trim().to_uppercase(), message.clone()),
            _ => {
                return Outcome::Runtime(format!(
                    "Runtime error: remote function call failed (RFC code {code}): {message}"
                ))
            }
        },
    };
    let named = caller
        .iter()
        .find(|(exc, _)| exc.eq_ignore_ascii_case(&name))
        .map(|(_, number)| *number);
    let others = caller
        .iter()
        .find(|(exc, _)| exc.eq_ignore_ascii_case("others"))
        .map(|(_, number)| *number);
    match named.or(others) {
        Some(rc) => Outcome::Subrc(rc),
        None => Outcome::Runtime(format!(
            "Runtime error: exception '{name}' of CALL FUNCTION ... DESTINATION is not handled ({})",
            message.trim()
        )),
    }
}

/// Diagnosezeile für einen fehlgeschlagenen Aufruf (nur bei gesetzter Umgebungsvariable `ABAPC_RFC_TRACE`).
/// `stage` nennt den Schritt (connect, function, set input, execute, get output). Der Zielname der Destination
/// gehört nicht in die Zeile.
pub fn trace_line(function: &str, stage: &str, failure: &Failure, out: &Outcome) -> String {
    let detail = match failure {
        Failure::Sdk {
            code,
            group,
            key,
            message,
            abap,
        } => format!(
            "SDK code {code}, group {group}, key '{}', message '{}', ABAP message '{}'",
            key.trim(),
            message.trim(),
            abap
        ),
        Failure::Other(text) => format!("non-SDK error '{text}'"),
    };
    let result = match out {
        Outcome::Subrc(rc) => format!("SY-SUBRC {rc}"),
        Outcome::Runtime(msg) => format!("runtime error ({msg})"),
    };
    format!("RFC trace: CALL FUNCTION '{function}' failed in stage '{stage}': {detail} -> {result}")
}

/// Liest `n` Zeichen (UTF-16-Einheiten) ab `data`, ohne Ausrichtung vorauszusetzen.
///
/// # Safety
/// `data` zeigt auf mindestens `2 * n` gültige Bytes.
pub unsafe fn read_chars(data: *const u8, n: usize) -> String {
    let units: Vec<u16> = (0..n)
        .map(|i| std::ptr::read_unaligned(data.add(2 * i) as *const u16))
        .collect();
    String::from_utf16_lossy(&units)
}

/// Schreibt `text` in ein Zeichenfeld fester Länge `n` (UTF-16): rechts mit Leerzeichen aufgefüllt, bei
/// Überlänge abgeschnitten.
///
/// # Safety
/// `data` zeigt auf mindestens `2 * n` beschreibbare Bytes.
pub unsafe fn write_chars(data: *mut u8, n: usize, text: &str) {
    let mut units: Vec<u16> = text.encode_utf16().take(n).collect();
    units.resize(n, b' ' as u16);
    for (i, unit) in units.iter().enumerate() {
        std::ptr::write_unaligned(data.add(2 * i) as *mut u16, *unit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sdk(code: i32, key: &str) -> Failure {
        Failure::Sdk {
            code,
            group: 0,
            key: key.to_string(),
            message: "msg".to_string(),
            abap: String::new(),
        }
    }

    fn caller(list: &[(&str, i32)]) -> Vec<(String, i32)> {
        list.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    }

    #[test]
    fn communication_failure_sets_subrc_of_the_named_exception() {
        let out = outcome(
            &sdk(RFC_COMMUNICATION_FAILURE, ""),
            &caller(&[("communication_failure", 2)]),
        );
        assert_eq!(out, Outcome::Subrc(2));
    }

    #[test]
    fn logon_failure_counts_as_communication_failure() {
        let out = outcome(
            &sdk(RFC_LOGON_FAILURE, ""),
            &caller(&[("COMMUNICATION_FAILURE", 7)]),
        );
        assert_eq!(out, Outcome::Subrc(7));
    }

    #[test]
    fn system_failure_sets_subrc_of_the_named_exception() {
        let out = outcome(
            &sdk(RFC_ABAP_RUNTIME_FAILURE, ""),
            &caller(&[("system_failure", 3)]),
        );
        assert_eq!(out, Outcome::Subrc(3));
    }

    #[test]
    fn remote_exception_is_matched_by_its_name_in_the_key() {
        let out = outcome(
            &sdk(RFC_ABAP_EXCEPTION, "PLAUSIBILITY_CHECK_FAILED"),
            &caller(&[("plausibility_check_failed", 4), ("others", 9)]),
        );
        assert_eq!(out, Outcome::Subrc(4));
    }

    #[test]
    fn others_catches_remote_exceptions_not_named_by_the_caller() {
        let out = outcome(
            &sdk(RFC_ABAP_EXCEPTION, "NOT_LISTED"),
            &caller(&[("others", 9)]),
        );
        assert_eq!(out, Outcome::Subrc(9));
    }

    #[test]
    fn unlisted_communication_failure_is_a_runtime_error_naming_it() {
        let out = outcome(
            &sdk(RFC_COMMUNICATION_FAILURE, ""),
            &caller(&[("plausibility_check_failed", 4)]),
        );
        match out {
            Outcome::Runtime(msg) => {
                assert!(msg.contains("COMMUNICATION_FAILURE"), "{msg}");
                assert!(msg.starts_with("Runtime error:"), "{msg}");
            }
            other => panic!("expected a runtime error, got {other:?}"),
        }
    }

    #[test]
    fn unlisted_remote_exception_without_others_is_a_runtime_error() {
        let out = outcome(&sdk(RFC_ABAP_EXCEPTION, "NOT_LISTED"), &caller(&[]));
        assert!(
            matches!(&out, Outcome::Runtime(msg) if msg.contains("'NOT_LISTED'")),
            "{out:?}"
        );
    }

    #[test]
    fn other_rfc_codes_are_runtime_errors_with_the_code() {
        let out = outcome(&sdk(20, ""), &caller(&[("others", 9)]));
        assert!(
            matches!(&out, Outcome::Runtime(msg) if msg.contains("RFC code 20")),
            "{out:?}"
        );
    }

    #[test]
    fn non_sdk_failure_is_a_runtime_error_with_its_text() {
        let out = outcome(
            &Failure::Other("Unsupported type INT4 for input".to_string()),
            &caller(&[("others", 9)]),
        );
        assert_eq!(
            out,
            Outcome::Runtime("Runtime error: Unsupported type INT4 for input".to_string())
        );
    }

    #[test]
    fn trace_line_names_code_group_key_and_abap_message_of_an_sdk_error() {
        let failure = Failure::Sdk {
            code: RFC_ABAP_EXCEPTION,
            group: 103,
            key: "NOT_LISTED ".to_string(),
            message: "Exception raised".to_string(),
            abap: "CA 3 111 (v1, , , )".to_string(),
        };
        let out = outcome(&failure, &caller(&[("others", 2)]));
        let line = trace_line("DATE_CHECK_PLAUSIBILITY", "execute", &failure, &out);
        assert_eq!(
            line,
            "RFC trace: CALL FUNCTION 'DATE_CHECK_PLAUSIBILITY' failed in stage 'execute': SDK code 5, group 103, \
             key 'NOT_LISTED', message 'Exception raised', ABAP message 'CA 3 111 (v1, , , )' -> SY-SUBRC 2"
        );
    }

    #[test]
    fn trace_line_names_a_runtime_error_and_non_sdk_failure() {
        let failure = Failure::Other("Unsupported type INT4 for input".to_string());
        let out = outcome(&failure, &caller(&[]));
        let line = trace_line("F", "set input", &failure, &out);
        assert!(line.contains("stage 'set input'"), "{line}");
        assert!(
            line.contains("non-SDK error 'Unsupported type INT4 for input'"),
            "{line}"
        );
        assert!(line.contains("-> runtime error (Runtime error:"), "{line}");
    }

    #[test]
    fn write_chars_pads_with_spaces_and_truncates() {
        let mut buf = vec![0u8; 8];
        unsafe {
            write_chars(buf.as_mut_ptr(), 4, "ab");
            assert_eq!(read_chars(buf.as_ptr(), 4), "ab  ");
            write_chars(buf.as_mut_ptr(), 4, "abcdef");
            assert_eq!(read_chars(buf.as_ptr(), 4), "abcd");
        }
    }

    #[test]
    fn chars_are_stored_as_utf16_units() {
        let mut buf = vec![0u8; 4];
        unsafe {
            write_chars(buf.as_mut_ptr(), 2, "Ä1");
            assert_eq!(buf[0..2], [0xC4, 0x00]);
            assert_eq!(read_chars(buf.as_ptr(), 2), "Ä1");
        }
    }
}
