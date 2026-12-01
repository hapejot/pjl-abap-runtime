//! Übersetzungszeit-Prüfung für `CALL FUNCTION 'name' DESTINATION 'dest'` (FR-023, Stufe 1).
//!
//! Die Destination steht in `sapnwrfc.ini` (Pfad über die Umgebungsvariable `RFC_INI`, siehe Wrapper). Der Compiler
//! liest über den Wrapper `librfc-rust` die Parameterbeschreibung des Bausteins und prüft die Aktualparameter
//! dagegen: Name, Richtung, Typ und Länge. Ohne Feature `rfc` gibt es keine SAP-Anbindung; dann scheitert jede
//! Destination als „nicht erreichbar“.
//!
//! Grenzen des Wrappers (Stand dieser Umsetzung, siehe FR-023): Die Pflichtangabe (`optional`) und die
//! Ausnahmenliste des Bausteins sind nicht öffentlich. Pflichtparameter und Ausnahmenamen werden deshalb nicht zur
//! Übersetzungszeit geprüft. Strukturkomponenten werden nicht gelesen; geprüft wird nur, dass alle Komponenten des
//! ABAP-Typs Zeichen sind.
//!
//! Richtungen aus Sicht des Bausteins (wie im Wrapper und im SDK-Header): `Import` ist ABAP `EXPORTING` des
//! Aufrufers, `Export` ist ABAP `IMPORTING`, `Changing` ist `CHANGING`, `Table` ist `TABLES` (Stufe 2).

use crate::lower::FuncKw;

#[cfg(feature = "rfc")]
use std::cell::RefCell;
#[cfg(feature = "rfc")]
use std::collections::HashMap;

/// Meldung, wenn die Destination nicht erreicht werden kann. `cause` ist der Grund (vom Wrapper oder fest).
pub fn unreachable_message(destination: &str, cause: &str) -> String {
    format!("Destination '{destination}' is not reachable: {cause}")
}

/// Meldung, wenn der Baustein im Zielsystem nicht gelesen werden kann (unbekannt oder anderer Fehler).
pub fn unknown_function_message(destination: &str, function: &str, cause: &str) -> String {
    format!("Function module '{function}' cannot be read in destination '{destination}': {cause}")
}

/// Richtung eines Parameters aus Sicht des Bausteins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SapDir {
    /// Baustein-IMPORTING, Aufrufer: EXPORTING
    Import,
    /// Baustein-EXPORTING, Aufrufer: IMPORTING
    Export,
    /// CHANGING in beide Richtungen
    Changing,
    /// TABLES (Stufe 2, nicht umgesetzt)
    Table,
}

/// Parameter eines Bausteins im Zielsystem, wie der Wrapper ihn liefert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteParam {
    /// Name in Großbuchstaben
    pub name: String,
    /// RFCTYPE-Code aus `sapnwrfc.h` (siehe `sap_type_name`)
    pub rfc_type: i32,
    pub dir: SapDir,
    /// Länge in Bytes, wie der Wrapper sie als `ucLength` liefert (zwei Bytes je Zeichen, siehe `sap_char_length`)
    pub length: i32,
}

/// Länge eines Zeichenparameters in Zeichen. `ucLength` des SDK ist die Länge in Bytes in einem System mit
/// zwei Bytes je SAP_CHAR (`sapnwrfc.h`, `RFC_PARAMETER_DESC`). Belegt durch eine Übersetzungsprobe gegen das
/// Zielsystem: `FUNCNAME` meldet 60, ABAP `CHAR 30` passt.
pub fn sap_char_length(param: &RemoteParam) -> usize {
    (param.length.max(0) / 2) as usize
}

/// Art eines ABAP-Aktualparameters, soweit der Compiler sie abbilden kann.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AbapKind {
    /// `c`
    Char,
    /// `n`
    Num,
    /// `t` (TIMS, 6 Zeichen)
    Time,
    /// `d` (DATS, 8 Zeichen)
    Date,
    /// `i` (INT4)
    Int,
    /// Struktur (Komponenten werden getrennt geprüft)
    Struct,
    /// Anderer ABAP-Typ, nur für die Meldung
    Other(String),
}

impl AbapKind {
    /// Bezeichnung für Meldungen.
    pub fn describe(&self) -> String {
        match self {
            AbapKind::Char => "c (CHAR)".to_string(),
            AbapKind::Num => "n (NUMC)".to_string(),
            AbapKind::Time => "t (TIMS)".to_string(),
            AbapKind::Date => "d (DATS)".to_string(),
            AbapKind::Int => "i (INT4)".to_string(),
            AbapKind::Struct => "structure".to_string(),
            AbapKind::Other(name) => name.clone(),
        }
    }
}

/// Bezeichnung eines RFCTYPE-Codes (`sapnwrfc.h`, belegt über die generierten Bindings des Wrappers).
pub fn sap_type_name(code: i32) -> String {
    match code {
        0 => "CHAR".to_string(),
        1 => "DATS".to_string(),
        2 => "BCD (DEC)".to_string(),
        3 => "TIMS".to_string(),
        4 => "BYTE".to_string(),
        5 => "TABLE".to_string(),
        6 => "NUM".to_string(),
        7 => "FLOAT".to_string(),
        8 => "INT4".to_string(),
        9 => "INT2".to_string(),
        10 => "INT1".to_string(),
        17 => "STRUCTURE".to_string(),
        29 => "STRING".to_string(),
        30 => "XSTRING".to_string(),
        31 => "INT8".to_string(),
        other => format!("RFC type {other}"),
    }
}

fn keyword_of(kw: FuncKw) -> &'static str {
    kw.keyword()
}

/// Schlüsselwort des Aufrufers, das zur Richtung des Bausteins passt (`Import` ist EXPORTING des Aufrufers).
fn caller_keyword_of(dir: SapDir) -> &'static str {
    match dir {
        SapDir::Import => "EXPORTING",
        SapDir::Export => "IMPORTING",
        SapDir::Changing => "CHANGING",
        SapDir::Table => "TABLES",
    }
}

/// Meldung, wenn ein Aktualparameter im Baustein nicht existiert.
pub fn unknown_parameter_message(destination: &str, function: &str, param: &str) -> String {
    format!(
        "Parameter '{param}' does not exist in function module '{function}' in destination '{destination}'"
    )
}

/// Prüft einen Aktualparameter gegen die Parameterbeschreibung des Bausteins. `abap_len` ist die Länge in
/// Zeichen (bei Zeichenarten), sonst ohne Bedeutung.
pub fn check_argument(
    destination: &str,
    function: &str,
    param: &RemoteParam,
    kw: FuncKw,
    abap: &AbapKind,
    abap_len: usize,
) -> Result<(), String> {
    let name = &param.name;
    if kw == FuncKw::Tables || param.dir == SapDir::Table {
        return Err(format!(
            "TABLES parameter '{name}' of a remote function call is not supported yet (FR-023, Stufe 2)"
        ));
    }
    let direction_ok = matches!(
        (kw, param.dir),
        (FuncKw::Exporting, SapDir::Import)
            | (FuncKw::Importing, SapDir::Export)
            | (FuncKw::Changing, SapDir::Changing)
    );
    if !direction_ok {
        return Err(format!(
            "Parameter '{name}' of function module '{function}' in destination '{destination}' is {} in SAP, not {}",
            caller_keyword_of(param.dir),
            keyword_of(kw)
        ));
    }
    let needs_input = matches!(kw, FuncKw::Exporting | FuncKw::Changing);
    let needs_output = matches!(kw, FuncKw::Importing | FuncKw::Changing);
    let sap_kind = match param.rfc_type {
        0 => AbapKind::Char,
        6 => AbapKind::Num,
        3 => AbapKind::Time,
        1 => AbapKind::Date,
        8 => AbapKind::Int,
        17 => AbapKind::Struct,
        other => {
            return Err(format!(
                "Parameter '{name}' of function module '{function}' has SAP type {}, which is not supported in CALL FUNCTION ... DESTINATION yet (FR-023)",
                sap_type_name(other)
            ))
        }
    };
    // Die Wrapper-Funktionen können diese Typen nicht in der jeweiligen Richtung übertragen.
    if matches!(sap_kind, AbapKind::Num | AbapKind::Time) && needs_output {
        return Err(format!(
            "Parameter '{name}' is an output of SAP type {}; the RFC wrapper cannot read it yet (FR-023)",
            sap_type_name(param.rfc_type)
        ));
    }
    if sap_kind == AbapKind::Int && needs_input {
        return Err(format!(
            "Parameter '{name}' is an input of SAP type INT4; the RFC wrapper cannot set it yet (FR-023)"
        ));
    }
    if &sap_kind != abap {
        return Err(format!(
            "Parameter '{name}' of function module '{function}' has SAP type {}, which does not match the ABAP argument of type {}",
            sap_type_name(param.rfc_type),
            abap.describe()
        ));
    }
    if matches!(sap_kind, AbapKind::Char | AbapKind::Num | AbapKind::Time) {
        let sap_chars = sap_char_length(param);
        if abap_len != sap_chars {
            return Err(format!(
                "Parameter '{name}' has length {sap_chars} in SAP and {abap_len} in ABAP"
            ));
        }
    }
    Ok(())
}

/// Prüft die Komponenten einer Struktur als Argument. Der Wrapper setzt Strukturen nur mit Zeichenkomponenten.
/// `components` sind Name, Art und Länge je Komponente.
pub fn check_struct_components(
    param: &str,
    components: &[(String, AbapKind, usize)],
) -> Result<(), String> {
    for (component, kind, _) in components {
        if *kind != AbapKind::Char {
            return Err(format!(
                "Component '{component}' of structure parameter '{param}' has type {}; only character components are supported in a remote structure yet (FR-023)",
                kind.describe()
            ));
        }
    }
    Ok(())
}

#[cfg(feature = "rfc")]
thread_local! {
    /// Verbindungen je Destination, je Übersetzungslauf einmal aufgebaut (FR-023, Stufe 1).
    static CONNECTIONS: RefCell<HashMap<String, librfc_rust::Connection>> = RefCell::new(HashMap::new());
}

/// Liest die Parameterbeschreibung des Bausteins im Zielsystem. `Err` mit der Übersetzungsmeldung, wenn die
/// Destination oder der Baustein nicht gelesen werden kann.
#[cfg(feature = "rfc")]
pub fn remote_interface(destination: &str, function: &str) -> Result<Vec<RemoteParam>, String> {
    CONNECTIONS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if !cache.contains_key(destination) {
            let connection = librfc_rust::Connection::new()
                .destination(destination)
                .connect()
                .map_err(|e| unreachable_message(destination, &e.to_string()))?;
            cache.insert(destination.to_string(), connection);
        }
        let Some(connection) = cache.get(destination) else {
            return Err(unreachable_message(
                destination,
                "connection cache is empty",
            ));
        };
        let module = connection
            .function(function)
            .map_err(|e| unknown_function_message(destination, function, &e.to_string()))?;
        Ok(module
            .parameters()
            .iter()
            .map(|p| RemoteParam {
                name: p.name.to_uppercase(),
                rfc_type: p.datatype,
                dir: match p.direction {
                    librfc_rust::ParameterDirection::Import => SapDir::Import,
                    librfc_rust::ParameterDirection::Export => SapDir::Export,
                    librfc_rust::ParameterDirection::Changing => SapDir::Changing,
                    librfc_rust::ParameterDirection::Table => SapDir::Table,
                },
                length: p.length,
            })
            .collect())
    })
}

/// Ohne Feature `rfc`: keine SAP-Anbindung in diesem Build.
#[cfg(not(feature = "rfc"))]
pub fn remote_interface(destination: &str, _function: &str) -> Result<Vec<RemoteParam>, String> {
    Err(unreachable_message(
        destination,
        "this abapc build has no RFC support (feature rfc)",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(name: &str, rfc_type: i32, dir: SapDir, length: i32) -> RemoteParam {
        RemoteParam {
            name: name.to_string(),
            rfc_type,
            dir,
            length,
        }
    }

    fn check(p: &RemoteParam, kw: FuncKw, abap: AbapKind, len: usize) -> Result<(), String> {
        check_argument("H20_TEST", "Z_FM", p, kw, &abap, len)
    }

    #[test]
    fn unreachable_message_names_the_destination_and_the_cause() {
        let msg = unreachable_message("H20_TEST", "logon refused");
        assert_eq!(
            msg,
            "Destination 'H20_TEST' is not reachable: logon refused"
        );
    }

    #[test]
    fn unknown_function_message_names_function_and_destination() {
        let msg = unknown_function_message("H20_TEST", "Z_NOPE", "FU_NOT_FOUND");
        assert!(msg.contains("'Z_NOPE'"), "{msg}");
        assert!(msg.contains("'H20_TEST'"), "{msg}");
    }

    #[cfg(not(feature = "rfc"))]
    #[test]
    fn without_rfc_feature_every_destination_is_unreachable() {
        let err = remote_interface("ABAPC_NO_SUCH_DEST", "RFC_PING")
            .expect_err("no RFC support in this build");
        assert!(
            err.starts_with("Destination 'ABAPC_NO_SUCH_DEST' is not reachable:"),
            "{err}"
        );
    }

    #[test]
    fn exporting_char_matches_sap_import_of_the_same_length() {
        // ucLength 24 sind 12 Zeichen.
        let p = param("BNAME", 0, SapDir::Import, 24);
        assert!(check(&p, FuncKw::Exporting, AbapKind::Char, 12).is_ok());
    }

    #[test]
    fn unknown_direction_is_reported_with_both_keywords() {
        let p = param("BNAME", 0, SapDir::Export, 12);
        let err = check(&p, FuncKw::Exporting, AbapKind::Char, 12).unwrap_err();
        assert!(
            err.contains("'BNAME'") && err.contains("is IMPORTING in SAP, not EXPORTING"),
            "{err}"
        );
    }

    #[test]
    fn tables_parameters_are_stufe_2() {
        let p = param("IT_X", 5, SapDir::Table, 0);
        let err = check(&p, FuncKw::Tables, AbapKind::Struct, 0).unwrap_err();
        assert!(err.contains("Stufe 2"), "{err}");
    }

    #[test]
    fn char_length_must_match_exactly() {
        // 12 Bytes (ucLength) sind 6 Zeichen.
        let p = param("BNAME", 0, SapDir::Import, 12);
        assert!(check(&p, FuncKw::Exporting, AbapKind::Char, 6).is_ok());
        let err = check(&p, FuncKw::Exporting, AbapKind::Char, 10).unwrap_err();
        assert!(err.contains("length 6 in SAP and 10 in ABAP"), "{err}");
    }

    #[test]
    fn char_length_is_counted_in_characters_not_utf16_bytes() {
        // FUNCNAME von RFC_FUNCTION_SEARCH: ucLength 60 auf h20 gemessen, also CHAR 30.
        let p = param("FUNCNAME", 0, SapDir::Import, 60);
        assert_eq!(sap_char_length(&p), 30);
        assert!(check(&p, FuncKw::Exporting, AbapKind::Char, 30).is_ok());
        let err = check(&p, FuncKw::Exporting, AbapKind::Char, 60).unwrap_err();
        assert!(err.contains("length 30 in SAP and 60 in ABAP"), "{err}");
    }

    #[test]
    fn type_mismatch_names_the_parameter_and_both_types() {
        let p = param("DATUM", 1, SapDir::Import, 8);
        let err = check(&p, FuncKw::Exporting, AbapKind::Char, 8).unwrap_err();
        assert!(err.contains("'DATUM'"), "{err}");
        assert!(err.contains("DATS") && err.contains("c (CHAR)"), "{err}");
    }

    #[test]
    fn num_output_is_not_supported_by_the_wrapper() {
        let p = param("ANZAHL", 6, SapDir::Export, 4);
        let err = check(&p, FuncKw::Importing, AbapKind::Num, 4).unwrap_err();
        assert!(err.contains("'ANZAHL'") && err.contains("NUM"), "{err}");
    }

    #[test]
    fn int4_input_is_not_supported_by_the_wrapper() {
        let p = param("N", 8, SapDir::Import, 4);
        let err = check(&p, FuncKw::Exporting, AbapKind::Int, 0).unwrap_err();
        assert!(err.contains("INT4"), "{err}");
    }

    #[test]
    fn int4_output_is_accepted() {
        let p = param("N", 8, SapDir::Export, 4);
        assert!(check(&p, FuncKw::Importing, AbapKind::Int, 0).is_ok());
    }

    #[test]
    fn decimal_parameter_is_reported_with_its_sap_type_name() {
        let p = param("PREIS", 2, SapDir::Import, 8);
        let err = check(&p, FuncKw::Exporting, AbapKind::Other("p".into()), 0).unwrap_err();
        assert!(err.contains("BCD (DEC)"), "{err}");
        assert!(err.contains("FR-023"), "{err}");
    }

    #[test]
    fn unknown_parameter_message_names_the_parameter() {
        let msg = unknown_parameter_message("H20_TEST", "Z_FM", "FOO");
        assert!(msg.contains("'FOO'") && msg.contains("'Z_FM'"), "{msg}");
    }

    #[test]
    fn structure_with_only_character_components_is_accepted() {
        let comps = vec![
            ("BNAME".to_string(), AbapKind::Char, 12usize),
            ("ZZ".to_string(), AbapKind::Char, 2usize),
        ];
        assert!(check_struct_components("S_IN", &comps).is_ok());
    }

    #[test]
    fn structure_with_a_date_component_names_the_component() {
        let comps = vec![("DATUM".to_string(), AbapKind::Date, 8usize)];
        let err = check_struct_components("S_IN", &comps).unwrap_err();
        assert!(err.contains("'DATUM'") && err.contains("'S_IN'"), "{err}");
    }
}
