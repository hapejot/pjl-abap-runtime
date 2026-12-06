//! Entfernter Funktionsaufruf `CALL FUNCTION 'NAME' DESTINATION 'DEST'` (FR-023, Stufen 1 und 2).
//!
//! Dieses Modul enthält die Teile ohne SAP-SDK: die Übergabestrukturen des Codegens, die Abbildung von
//! RFC-Fehlern auf Ausnahmen und SY-SUBRC, die Textfelder im ABAP-Speicher (UTF-16) und die Abbildung von Zeilen
//! einer internen Tabelle (TABLES). Der Aufruf über den Wrapper `librfc-rust` steht in `rfc_sap` und braucht das
//! Feature `rfc`.
//!
//! Kodierung (wie im Codegen):
//! - Art (`kind`): 1 CHAR, 2 NUM, 3 DATS, 4 TIMS, 5 INT4, 6 Struktur (nur CHAR-Komponenten), 7 TABLE (Zeilen mit
//!   CHAR- und NUM-Komponenten, siehe `FieldSpec`). Die Art einer Komponente steht im Feld `kind` von `RemoteField`.
//! - Richtung (`dir`): 0 EXPORTING des Aufrufers (Wert wird an den Baustein gesetzt), 1 IMPORTING des Aufrufers
//!   (Wert wird vom Baustein gelesen), 2 CHANGING und TABLES (beides).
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
/// Art: interne Tabelle (TABLES) mit Zeilen aus CHAR-Komponenten
pub const KIND_TABLE: i64 = 7;
/// Art: INT1 (1 Byte, vorzeichenlos). Im Speicher binär, bei der Übergabe als Dezimaltext.
pub const KIND_INT1: i64 = 11;
/// Art: INT2 (2 Byte). Im Speicher binär, bei der Übergabe als Dezimaltext.
pub const KIND_INT2: i64 = 12;
/// Art: INT8 (8 Byte). Im Speicher binär, bei der Übergabe als Dezimaltext.
pub const KIND_INT8: i64 = 13;
/// Art: RAW / BYTE (Länge in Bytes, `len`). Im Speicher binär, bei der Übergabe als Hex-Text (zwei Zeichen je Byte).
pub const KIND_BYTE: i64 = 14;
/// Art: gepackte Zahl (`p`, BCD). Länge in Bytes (`len`), Nachkommastellen (`scale`). Bei der Übergabe als Dezimaltext.
pub const KIND_PACKED: i64 = 15;

/// Größe in Bytes einer Ganzzahl je Art (`KIND_INT`, `KIND_INT1`, `KIND_INT2`, `KIND_INT8`), sonst 0.
pub fn int_size_of_kind(kind: i64) -> usize {
    match kind {
        KIND_INT => 4,
        KIND_INT1 => 1,
        KIND_INT2 => 2,
        KIND_INT8 => 8,
        _ => 0,
    }
}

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
    /// Länge in Zeichen (UTF-16-Einheiten); bei gepackten Zahlen die Länge in Bytes
    pub len: i64,
    /// Versatz in Bytes vom Anfang der Struktur
    pub offset: i64,
    /// Nachkommastellen bei gepackten Zahlen (`KIND_PACKED`), sonst 0
    pub scale: i64,
}

/// Aktualparameter eines entfernten Aufrufs (`repr(C)`, alle Felder 8 Byte). `data` zeigt auf den ABAP-Speicher.
#[repr(C)]
pub struct RemoteArg {
    pub name: *const u16,
    pub name_len: u64,
    pub dir: i64,
    pub kind: i64,
    /// Länge in Zeichen (UTF-16-Einheiten) bei Zeichenarten; bei TABLE die Länge einer Zeile in Bytes; sonst ohne
    /// Bedeutung
    pub len: i64,
    /// Zeiger auf den ABAP-Speicher; bei TABLE der Zeiger auf die interne Tabelle (`RtTable`)
    pub data: *mut u8,
    /// Komponenten (bei `KIND_STRUCT` und `KIND_TABLE`)
    pub fields: *const RemoteField,
    pub nfields: u64,
}

/// Komponente einer Zeile im Speicher, Rust-Seite: Name in Großbuchstaben, Versatz in Bytes, Länge in Zeichen.
/// `numeric` ist wahr für NUM: der Wert ist eine Ziffernfolge aus `len` Stellen (R23).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSpec {
    pub name: String,
    pub offset: usize,
    pub len: usize,
    pub numeric: bool,
    /// Größe einer Ganzzahl im ABAP-Speicher in Bytes (1, 2, 4, 8). 0 für Zeichenarten. Eine Ganzzahl liegt binär im
    /// Speicher und geht bei der Übergabe als Dezimaltext an den Wrapper.
    pub int_bytes: usize,
    /// Länge eines Bytefelds (RAW) in Bytes. 0 sonst. Die Bytes liegen binär im Speicher und gehen als Hex-Text über.
    pub raw_bytes: usize,
    /// Gepackte Zahl: Länge in Bytes und Nachkommastellen. `None` sonst.
    pub packed: Option<(usize, usize)>,
}

/// Hex-Text (Großbuchstaben, zwei Zeichen je Byte) eines Bytefelds.
pub fn hex_text(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// Bytes eines Bytefelds mit `len` Bytes aus Hex-Text. Der Text wird rechts mit `X'00'` auf `len` Bytes aufgefüllt
/// (wie eine Zuweisung im Programm). Ein Text mit ungerader Stellenzahl, Nicht-Hexziffern oder mehr als `2 * len`
/// Stellen ist ein Fehler.
pub fn raw_bytes_from_hex(len: usize, text: &str) -> Result<Vec<u8>, String> {
    let digits = text.trim();
    if !digits.len().is_multiple_of(2) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("value '{text}' is not hexadecimal"));
    }
    if digits.len() > 2 * len {
        return Err(format!("value '{text}' does not fit into {len} bytes"));
    }
    let mut bytes: Vec<u8> = digits
        .as_bytes()
        .chunks(2)
        .map(|pair| {
            let s = std::str::from_utf8(pair).unwrap_or("0");
            u8::from_str_radix(s, 16).unwrap_or(0)
        })
        .collect();
    bytes.resize(len, 0);
    Ok(bytes)
}

/// Ganzzahl aus Text mit Vorzeichen vorn oder hinten (`-5`, `5-`), Leerraum am Rand. `None` bei leerem oder nicht
/// numerischem Text.
pub fn parse_int_text(text: &str) -> Option<i128> {
    let t = text.trim();
    let (negative, digits) = if let Some(rest) = t.strip_suffix('-') {
        (true, rest)
    } else if let Some(rest) = t.strip_prefix('-') {
        (true, rest)
    } else {
        (false, t.strip_prefix('+').unwrap_or(t))
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let magnitude: i128 = digits.parse().ok()?;
    Some(if negative { -magnitude } else { magnitude })
}

/// Dezimaltext einer Ganzzahl aus ihren Bytes (little endian). INT1 ist vorzeichenlos, die anderen Größen sind mit
/// Vorzeichen.
pub fn int_text(bytes: &[u8]) -> String {
    match bytes.len() {
        1 => bytes[0].to_string(),
        2 => i16::from_le_bytes([bytes[0], bytes[1]]).to_string(),
        4 => i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]).to_string(),
        8 => {
            let mut b = [0u8; 8];
            b.copy_from_slice(bytes);
            i64::from_le_bytes(b).to_string()
        }
        _ => String::new(),
    }
}

/// Bytes (little endian) einer Ganzzahl aus Dezimaltext. Der Wert muss in die Größe passen: INT1 0 bis 255, sonst
/// Vorzeichen wie in ABAP. Ein Verstoß ist ein Fehler, der Wert wird nicht gekürzt.
pub fn int_bytes(size: usize, text: &str) -> Result<Vec<u8>, String> {
    let value = parse_int_text(text).ok_or_else(|| format!("value '{text}' is not an integer"))?;
    let (name, fits) = match size {
        1 => ("INT1", (0..=i128::from(u8::MAX)).contains(&value)),
        2 => (
            "INT2",
            (i128::from(i16::MIN)..=i128::from(i16::MAX)).contains(&value),
        ),
        4 => (
            "INT4",
            (i128::from(i32::MIN)..=i128::from(i32::MAX)).contains(&value),
        ),
        _ => (
            "INT8",
            (i128::from(i64::MIN)..=i128::from(i64::MAX)).contains(&value),
        ),
    };
    if !fits {
        return Err(format!("value '{text}' does not fit into {name}"));
    }
    Ok(match size {
        1 => vec![value as u8],
        2 => (value as i16).to_le_bytes().to_vec(),
        4 => (value as i32).to_le_bytes().to_vec(),
        _ => (value as i64).to_le_bytes().to_vec(),
    })
}

/// Text eines Feldes der Zeile: Ganzzahlen und gepackte Zahlen als Dezimaltext, Bytefelder als Hex, Zeichenarten als
/// Zeichen. Eine ungültige gepackte Zahl ist ein Fehler.
///
/// # Safety
/// `row` zeigt für das Feld auf mindestens `f.int_bytes`, `f.raw_bytes`, `f.packed` bzw. `2 * f.len` gültige Bytes am
/// Versatz `f.offset`.
pub unsafe fn field_text(row: *const u8, f: &FieldSpec) -> Result<String, String> {
    if f.int_bytes > 0 {
        Ok(int_text(std::slice::from_raw_parts(
            row.add(f.offset),
            f.int_bytes,
        )))
    } else if f.raw_bytes > 0 {
        Ok(hex_text(std::slice::from_raw_parts(
            row.add(f.offset),
            f.raw_bytes,
        )))
    } else if let Some((bytes, scale)) = f.packed {
        let slice = std::slice::from_raw_parts(row.add(f.offset), bytes);
        let value = crate::decimal::Dec::unpack(slice, scale)
            .map_err(|e| format!("component '{}': {e:?}", f.name))?;
        // RFC-Text: Vorzeichen vorne, wie bei BCD ("-12345.67").
        let text = value.format();
        Ok(match text.strip_suffix('-') {
            Some(magnitude) => format!("-{magnitude}"),
            None => text,
        })
    } else {
        Ok(read_chars(row.add(f.offset), f.len))
    }
}

/// Bytes einer gepackten Zahl mit `bytes` Bytes und `scale` Nachkommastellen aus Dezimaltext.
pub fn packed_bytes_from_text(bytes: usize, scale: usize, text: &str) -> Result<Vec<u8>, String> {
    // Ein leerer BCD-Wert aus SAP (kein Eintrag) ist null.
    let value = if text.trim().is_empty() {
        crate::decimal::Dec::zero(scale)
    } else {
        crate::decimal::Dec::parse(text, scale)?
    };
    value
        .pack(bytes)
        .map_err(|e| format!("value '{text}' does not fit into {bytes} bytes ({e:?})"))
}

/// Zeichen eines CHAR-Feldes als UTF-16-Bytes (little endian): auf `n` Zeichen gekürzt, rechts mit Leerzeichen
/// aufgefüllt.
pub fn chars_bytes(n: usize, text: &str) -> Vec<u8> {
    let mut units: Vec<u16> = text.encode_utf16().take(n).collect();
    units.resize(n, b' ' as u16);
    units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

/// Ziffernfolge eines NUM-Feldes mit `len` Stellen als UTF-16-Bytes (little endian). Der Text wird links mit Nullen
/// auf `len` Stellen aufgefüllt. Ein leerer Text ergibt 0...0, den Initialwert von `n`. Ein Text mit anderen Zeichen
/// als Ziffern oder mit mehr Stellen als `len` ist ein Fehler; er wird nicht gekürzt.
pub fn num_bytes(len: usize, text: &str) -> Result<Vec<u8>, String> {
    let digits = text.trim();
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("value '{text}' is not a number"));
    }
    if digits.len() > len {
        return Err(format!("value '{text}' does not fit into {len} digits"));
    }
    let mut units = vec![u16::from(b'0'); len - digits.len()];
    units.extend(digits.encode_utf16());
    Ok(units.iter().flat_map(|unit| unit.to_le_bytes()).collect())
}

/// Zeile einer Tabelle als JSON-Objekt (Eingabe des Aufrufs). `row` zeigt auf die Zeile im ABAP-Speicher.
///
/// # Safety
/// `row` zeigt für jedes Feld auf mindestens `2 * len` gültige Bytes am Versatz `offset`.
pub unsafe fn decode_row(
    row: *const u8,
    fields: &[FieldSpec],
) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    fields
        .iter()
        .map(|f| {
            Ok((
                f.name.clone(),
                serde_json::Value::String(field_text(row, f)?),
            ))
        })
        .collect()
}

/// Zeile einer Tabelle aus den Werten des Ergebnisses (Ausgabe des Aufrufs), `row_bytes` Bytes lang. Je Feld stehen
/// die Zeichen an seinem Versatz. Fehlende CHAR-Felder bleiben leer (Leerzeichen), fehlende NUM-Felder sind 0...0.
/// Ein NUM-Wert, der keine Ziffernfolge ist oder nicht passt, ist ein Fehler (`num_bytes`).
pub fn encode_row(
    row_bytes: usize,
    fields: &[FieldSpec],
    values: &serde_json::Map<String, serde_json::Value>,
) -> Result<Vec<u8>, String> {
    let mut row = vec![0u8; row_bytes];
    for f in fields {
        let text = match values.get(&f.name) {
            Some(serde_json::Value::String(s)) => s.clone(),
            Some(other) => other.to_string(),
            None => String::new(),
        };
        let bytes = if f.int_bytes > 0 {
            int_bytes(f.int_bytes, &text).map_err(|e| format!("component '{}': {e}", f.name))?
        } else if f.raw_bytes > 0 {
            raw_bytes_from_hex(f.raw_bytes, &text)
                .map_err(|e| format!("component '{}': {e}", f.name))?
        } else if let Some((bytes, scale)) = f.packed {
            packed_bytes_from_text(bytes, scale, &text)
                .map_err(|e| format!("component '{}': {e}", f.name))?
        } else if f.numeric {
            num_bytes(f.len, &text).map_err(|e| format!("component '{}': {e}", f.name))?
        } else {
            chars_bytes(f.len, &text)
        };
        let start = f.offset.min(row_bytes);
        let n = bytes.len().min(row_bytes - start);
        row[start..start + n].copy_from_slice(&bytes[..n]);
    }
    Ok(row)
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
    fn chars_bytes_pads_with_spaces_and_truncates() {
        assert_eq!(chars_bytes(4, "ab"), [b'a', 0, b'b', 0, 0x20, 0, 0x20, 0]);
        assert_eq!(chars_bytes(2, "abcdef"), [b'a', 0, b'b', 0]);
    }

    #[test]
    fn chars_are_stored_as_utf16_units() {
        let bytes = chars_bytes(2, "Ä1");
        assert_eq!(bytes, [0xC4, 0x00, 0x31, 0x00]);
        assert_eq!(unsafe { read_chars(bytes.as_ptr(), 2) }, "Ä1");
    }

    fn field(name: &str, offset: usize, len: usize) -> FieldSpec {
        FieldSpec {
            name: name.to_string(),
            offset,
            len,
            numeric: false,
            int_bytes: 0,
            raw_bytes: 0,
            packed: None,
        }
    }

    fn num_field(name: &str, offset: usize, len: usize) -> FieldSpec {
        FieldSpec {
            name: name.to_string(),
            offset,
            len,
            numeric: true,
            int_bytes: 0,
            raw_bytes: 0,
            packed: None,
        }
    }

    fn int_field(name: &str, offset: usize, size: usize) -> FieldSpec {
        FieldSpec {
            name: name.to_string(),
            offset,
            len: 0,
            numeric: false,
            int_bytes: size,
            raw_bytes: 0,
            packed: None,
        }
    }

    fn raw_field(name: &str, offset: usize, len: usize) -> FieldSpec {
        FieldSpec {
            name: name.to_string(),
            offset,
            len: 0,
            numeric: false,
            int_bytes: 0,
            raw_bytes: len,
            packed: None,
        }
    }

    fn packed_field(name: &str, offset: usize, bytes: usize, scale: usize) -> FieldSpec {
        FieldSpec {
            name: name.to_string(),
            offset,
            len: 0,
            numeric: false,
            int_bytes: 0,
            raw_bytes: 0,
            packed: Some((bytes, scale)),
        }
    }

    #[test]
    fn packed_text_round_trips_with_sign_and_scale() {
        // 5 Bytes (9 Stellen), Skala 2
        let fields = vec![packed_field("P", 0, 5, 2)];
        for text in ["-1234567.89", "0.50", "1234567.90", "-0.01"] {
            let mut values = serde_json::Map::new();
            values.insert("P".into(), serde_json::Value::String(text.into()));
            let row = encode_row(5, &fields, &values).unwrap();
            let back = unsafe { decode_row(row.as_ptr(), &fields).unwrap() };
            assert_eq!(back.get("P").unwrap(), text);
        }
    }

    #[test]
    fn packed_text_empty_from_sap_is_zero() {
        // SAP liefert für eine BCD-Komponente ohne Wert einen leeren Text (UCLASS-COUNTRY_SURCHARGE)
        let zero = packed_bytes_from_text(3, 2, "0").unwrap();
        assert_eq!(packed_bytes_from_text(3, 2, "").unwrap(), zero);
        assert_eq!(packed_bytes_from_text(3, 2, "  ").unwrap(), zero);
    }

    #[test]
    fn packed_text_truncates_decimals_beyond_the_scale_and_rejects_overflow() {
        assert_eq!(
            packed_bytes_from_text(3, 2, "1.239").unwrap(),
            packed_bytes_from_text(3, 2, "1.23").unwrap()
        );
        assert!(packed_bytes_from_text(2, 0, "12345")
            .unwrap_err()
            .contains("does not fit"));
        assert!(packed_bytes_from_text(3, 2, "abc")
            .unwrap_err()
            .contains("not a decimal"));
    }

    #[test]
    fn raw_bytes_round_trip_as_hex_and_pad_with_zero_bytes() {
        let fields = vec![raw_field("V", 0, 4)];
        let mut values = serde_json::Map::new();
        values.insert("V".into(), serde_json::Value::String("ab01".into()));
        let row = encode_row(4, &fields, &values).unwrap();
        assert_eq!(row, vec![0xab, 0x01, 0, 0]);
        let back = unsafe { decode_row(row.as_ptr(), &fields).unwrap() };
        assert_eq!(back.get("V").unwrap(), "AB010000");
    }

    #[test]
    fn raw_bytes_reject_odd_length_non_hex_and_too_long_text() {
        assert!(raw_bytes_from_hex(2, "ABC")
            .unwrap_err()
            .contains("not hexadecimal"));
        assert!(raw_bytes_from_hex(2, "XY")
            .unwrap_err()
            .contains("not hexadecimal"));
        assert_eq!(raw_bytes_from_hex(1, "01").unwrap(), vec![1]);
        assert!(raw_bytes_from_hex(1, "010203")
            .unwrap_err()
            .contains("does not fit"));
    }

    #[test]
    fn int_text_reads_the_bytes_of_each_width() {
        assert_eq!(int_text(&[255]), "255");
        assert_eq!(int_text(&(-2i16).to_le_bytes()), "-2");
        assert_eq!(int_text(&i32::MIN.to_le_bytes()), "-2147483648");
        assert_eq!(int_text(&i64::MAX.to_le_bytes()), "9223372036854775807");
    }

    #[test]
    fn int_bytes_accepts_sap_signs_and_checks_the_range() {
        assert_eq!(int_bytes(2, "-5").unwrap(), (-5i16).to_le_bytes().to_vec());
        assert_eq!(
            int_bytes(2, "32768-").unwrap(),
            (-32768i16).to_le_bytes().to_vec()
        );
        assert_eq!(int_bytes(1, "255").unwrap(), vec![255]);
        assert!(int_bytes(1, "256").unwrap_err().contains("INT1"));
        assert!(int_bytes(1, "-1").unwrap_err().contains("INT1"));
        assert!(int_bytes(2, "32768").unwrap_err().contains("INT2"));
        assert!(int_bytes(8, "9223372036854775808")
            .unwrap_err()
            .contains("INT8"));
        assert!(int_bytes(4, "").unwrap_err().contains("not an integer"));
    }

    #[test]
    fn decode_and_encode_row_convert_integers_between_bytes_and_text() {
        // Zeile: CHAR(1) an 0, INT2 an 2 (2 Byte), INT8 an 4 (8 Byte)
        let fields = vec![field("A", 0, 1), int_field("B", 2, 2), int_field("C", 4, 8)];
        let mut values = serde_json::Map::new();
        values.insert("A".into(), serde_json::Value::String("x".into()));
        values.insert("B".into(), serde_json::Value::String("-300".into()));
        values.insert(
            "C".into(),
            serde_json::Value::String("9223372036854775807".into()),
        );
        let row = encode_row(12, &fields, &values).unwrap();
        assert_eq!(&row[2..4], &(-300i16).to_le_bytes());
        let back = unsafe { decode_row(row.as_ptr(), &fields).unwrap() };
        assert_eq!(back.get("B").unwrap(), "-300");
        assert_eq!(back.get("C").unwrap(), "9223372036854775807");
    }

    #[test]
    fn encode_row_names_the_integer_component_that_does_not_fit() {
        let fields = vec![int_field("B", 0, 1)];
        let mut values = serde_json::Map::new();
        values.insert("B".into(), serde_json::Value::String("300".into()));
        let err = encode_row(1, &fields, &values).unwrap_err();
        assert!(
            err.contains("component 'B'") && err.contains("INT1"),
            "{err}"
        );
    }

    /// UTF-16-Bytes eines ASCII-Textes, zum Vergleich mit `num_bytes`.
    fn ascii16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
    }

    #[test]
    fn num_bytes_pads_a_short_value_with_leading_zeros() {
        // POSITION NUM 4: der Wert 1 wird zu 0001, nicht zu „1   “.
        assert_eq!(num_bytes(4, "1").unwrap(), ascii16("0001"));
    }

    #[test]
    fn num_bytes_keeps_a_value_that_already_has_the_full_length() {
        assert_eq!(num_bytes(6, "000030").unwrap(), ascii16("000030"));
    }

    #[test]
    fn num_bytes_writes_zeros_for_an_empty_value() {
        // ABAP-Initialwert von n ist 0...0 mit der vollen Stellenzahl.
        assert_eq!(num_bytes(6, "").unwrap(), ascii16("000000"));
    }

    #[test]
    fn num_bytes_ignores_surrounding_spaces() {
        assert_eq!(num_bytes(4, " 7 ").unwrap(), ascii16("0007"));
    }

    #[test]
    fn num_bytes_rejects_more_digits_than_the_field_has() {
        let err = num_bytes(4, "12345").unwrap_err();
        assert!(err.contains("does not fit into 4 digits"), "{err}");
    }

    #[test]
    fn num_bytes_rejects_text_that_is_not_a_number() {
        let err = num_bytes(4, "1A").unwrap_err();
        assert!(err.contains("'1A' is not a number"), "{err}");
    }

    #[test]
    fn num_bytes_counts_the_length_in_digits_not_bytes() {
        // Vier Stellen sind acht Bytes in UTF-16.
        assert_eq!(num_bytes(4, "9").unwrap().len(), 8);
    }

    #[test]
    fn encode_row_pads_num_fields_and_keeps_char_neighbours() {
        // POSITION NUM 4 bei Versatz 0, TABNAME CHAR 2 bei Versatz 8.
        let fields = [num_field("POSITION", 0, 4), field("TABNAME", 8, 2)];
        let mut values = serde_json::Map::new();
        values.insert("POSITION".into(), serde_json::json!("1"));
        values.insert("TABNAME".into(), serde_json::json!("VB"));
        let row = encode_row(12, &fields, &values).unwrap();
        assert_eq!(&row[0..8], ascii16("0001").as_slice());
        assert_eq!(&row[8..12], ascii16("VB").as_slice());
    }

    #[test]
    fn encode_row_writes_zeros_for_a_missing_num_field() {
        let fields = [num_field("LENG", 0, 6)];
        let row = encode_row(12, &fields, &serde_json::Map::new()).unwrap();
        assert_eq!(&row[0..12], ascii16("000000").as_slice());
    }

    #[test]
    fn encode_row_names_the_component_of_a_num_value_that_is_not_a_number() {
        let fields = [num_field("POSITION", 0, 4)];
        let mut values = serde_json::Map::new();
        values.insert("POSITION".into(), serde_json::json!("x1"));
        let err = encode_row(8, &fields, &values).unwrap_err();
        assert!(
            err.contains("component 'POSITION'") && err.contains("is not a number"),
            "{err}"
        );
    }

    #[test]
    fn decode_row_passes_num_text_through_unchanged() {
        // Beim Lesen aus dem Speicher geht der Text unverändert an den Wrapper.
        let row = ascii16("0001");
        let fields = [num_field("POSITION", 0, 4)];
        let obj = unsafe { decode_row(row.as_ptr(), &fields).unwrap() };
        assert_eq!(obj.get("POSITION"), Some(&serde_json::json!("0001")));
    }

    #[test]
    fn num_value_round_trip_keeps_leading_zeros() {
        // Text vom Wrapper „000030“ (LENG NUM 6) bleibt beim Schreiben und Lesen gleich.
        let fields = [num_field("LENG", 0, 6)];
        let mut values = serde_json::Map::new();
        values.insert("LENG".into(), serde_json::json!("000030"));
        let row = encode_row(12, &fields, &values).unwrap();
        let back = unsafe { decode_row(row.as_ptr(), &fields).unwrap() };
        assert_eq!(back.get("LENG"), Some(&serde_json::json!("000030")));
    }

    #[test]
    fn encode_row_places_each_field_at_its_offset() {
        // Zeile mit FUNCNAME (2 Zeichen, Versatz 0) und GROUPNAME (1 Zeichen, Versatz 4)
        let fields = [field("FUNCNAME", 0, 2), field("GROUPNAME", 4, 1)];
        let mut values = serde_json::Map::new();
        values.insert("FUNCNAME".into(), serde_json::json!("ab"));
        values.insert("GROUPNAME".into(), serde_json::json!("Z"));
        let row = encode_row(6, &fields, &values).unwrap();
        assert_eq!(row, [b'a', 0, b'b', 0, b'Z', 0]);
    }

    #[test]
    fn encode_row_leaves_missing_fields_blank_and_truncates_long_values() {
        let fields = [field("A", 0, 2), field("B", 4, 1)];
        let mut values = serde_json::Map::new();
        values.insert("A".into(), serde_json::json!("xyz"));
        let row = encode_row(6, &fields, &values).unwrap();
        assert_eq!(row, [b'x', 0, b'y', 0, 0x20, 0]);
    }

    #[test]
    fn decode_row_reads_each_field_back_with_its_full_width() {
        let row = [b'a', 0, b'b', 0, b'Z', 0];
        let fields = [field("FUNCNAME", 0, 2), field("GROUPNAME", 4, 1)];
        let obj = unsafe { decode_row(row.as_ptr(), &fields).unwrap() };
        assert_eq!(obj.get("FUNCNAME"), Some(&serde_json::json!("ab")));
        assert_eq!(obj.get("GROUPNAME"), Some(&serde_json::json!("Z")));
    }

    #[test]
    fn row_round_trip_keeps_the_characters_of_every_field() {
        let fields = [field("FUNCNAME", 0, 3), field("GROUPNAME", 6, 2)];
        let mut values = serde_json::Map::new();
        values.insert("FUNCNAME".into(), serde_json::json!("RFC_PING"));
        values.insert("GROUPNAME".into(), serde_json::json!("SR"));
        let row = encode_row(10, &fields, &values).unwrap();
        let back = unsafe { decode_row(row.as_ptr(), &fields).unwrap() };
        assert_eq!(back.get("FUNCNAME"), Some(&serde_json::json!("RFC")));
        assert_eq!(back.get("GROUPNAME"), Some(&serde_json::json!("SR")));
    }
}
