//! Übersetzungszeit-Prüfung für `CALL FUNCTION 'name' DESTINATION 'dest'` (FR-023, Stufen 1 und 2).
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
//! Quelle der Schnittstelle (FR-030, Stufe 1): Liegt der Baustein in einer `<gruppe>.fugr.xml` im DDIC-Ordner des
//! Projekts, kommt die Schnittstelle von dort (`interface_from_ddic`), ohne Verbindung. Sonst liest der Übersetzer sie
//! über die Destination (`remote_interface`), wie bisher. Die Typen aus dem Ordner löst der Typ-Katalog auf
//! (`types`, FR-031, Stufe 2).
//!
//! Richtungen aus Sicht des Bausteins (wie im Wrapper und im SDK-Header): `Import` ist ABAP `EXPORTING` des
//! Aufrufers, `Export` ist ABAP `IMPORTING`, `Changing` ist `CHANGING`, `Table` ist `TABLES`.
//!
//! TABLES (Stufe 2): Die Zeile des Zeilentyps kommt aus `ParameterDescription::fields`. Die lokale Zeile (Struktur)
//! muss dieselben Komponenten haben, Namen ohne Unterschied zwischen Groß und Klein. Zeichenkomponenten (CHAR) sind
//! gleich lang in Zeichen und vom lokalen Typ `c`. NUM-Komponenten sind gleich lang in Stellen und vom lokalen Typ
//! `c` oder `n` (R23). Andere Typen sind Übersetzungsfehler, bis ihre Übergabe umgesetzt ist (FR-023, offen).
//! Komponenten, die nur eine Seite hat, sind Übersetzungsfehler. Die Reihenfolge der Komponenten ist frei (Annahme,
//! siehe `doc/sprache.md`, 5v, R22).

use crate::ddic::Ddic;
use crate::fugr_xml::{ParamKind, XmlFunction, XmlParam};
use crate::lower::FuncKw;
use crate::types::{AbapType, DirSource, NameKind, TypeCatalog, TypeError};
use std::path::PathBuf;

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
    /// TABLES: die Zeilen werden gegen den Zeilentyp geprüft (`check_table_argument`)
    Table,
}

/// Komponente des Zeilentyps eines TABLES-Parameters im Zielsystem (`ParameterDescription::fields`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteComponent {
    /// Name in Großbuchstaben
    pub name: String,
    /// RFCTYPE-Code aus `sapnwrfc.h` (siehe `sap_type_name`)
    pub rfc_type: i32,
    /// `ucLength` in Bytes (bei CHAR zwei Bytes je Zeichen)
    pub uc_length: u32,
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
    /// Komponenten des Zeilentyps bei TABLES (`ParameterDescription::fields`), sonst leer
    pub row: Vec<RemoteComponent>,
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
    /// INT1 (1 Byte, vorzeichenlos)
    Int1,
    /// INT2 (2 Byte)
    Int2,
    /// INT8 (8 Byte)
    Int8,
    /// RAW / BYTE (Bytefeld, Länge in Bytes)
    Byte,
    /// gepacktes DEC / BCD (`p`), mit der Anzahl der Nachkommastellen (Skala). Die Länge in Bytes folgt aus der Stellenzahl.
    Packed(usize),
    /// Struktur (Komponenten werden getrennt geprüft)
    Struct,
    /// Interne Tabelle (TABLES), Art 7 für die Laufzeit
    Table,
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
            AbapKind::Int1 => "INT1".to_string(),
            AbapKind::Int2 => "INT2".to_string(),
            AbapKind::Int8 => "INT8".to_string(),
            AbapKind::Byte => "x (RAW)".to_string(),
            AbapKind::Packed(_) => "p (DEC)".to_string(),
            AbapKind::Struct => "structure".to_string(),
            AbapKind::Table => "table".to_string(),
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
    // TABLES-Aktualparameter werden gegen ihren Zeilentyp geprüft (`check_table_argument`), nicht hier.
    if kw == FuncKw::Tables {
        return Err(format!(
            "TABLES parameter '{name}' of a remote function call is checked against its row type (check_table_argument)"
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

/// Prüft die Komponenten einer Struktur als Argument. Zeichen-, Zahl-, Datums- und Zeitkomponenten gehen über den
/// Wrapper (`fill_structure` und `read_field` in `sapnwrfc`). Ganzzahlen (INT4) nicht: die Übergabe schickt jede
/// Komponente als Text, und der Wrapper setzt eine INT4-Komponente aus Text nicht.
/// `components` sind Name, Art und Länge je Komponente.
pub fn check_struct_components(
    param: &str,
    components: &[(String, AbapKind, usize)],
) -> Result<(), String> {
    for (component, kind, _) in components {
        if !matches!(
            kind,
            AbapKind::Char
                | AbapKind::Num
                | AbapKind::Date
                | AbapKind::Time
                | AbapKind::Int
                | AbapKind::Int1
                | AbapKind::Int2
                | AbapKind::Int8
                | AbapKind::Byte
                | AbapKind::Packed(_)
        ) {
            return Err(format!(
                "Component '{component}' of structure parameter '{param}' has type {}; only character, number, date, time and integer components are supported in a remote structure yet (FR-023)",
                kind.describe()
            ));
        }
    }
    Ok(())
}

/// Komponente der lokalen Zeile eines TABLES-Aktualparameters: Name in Großbuchstaben, Art, Länge in Zeichen und
/// Versatz in Bytes vom Anfang der Zeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalComponent {
    pub name: String,
    pub kind: AbapKind,
    pub len: usize,
    pub offset: usize,
}

/// Komponente einer Remote-Zeile, abgebildet auf die lokale Zeile: Name (SAP), Versatz in Bytes und Länge in Zeichen.
/// `numeric` ist wahr für NUM (Ziffernfolge, die Laufzeit füllt mit führenden Nullen auf). Die Laufzeit schreibt und
/// liest die Zeile über diese Angaben.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowField {
    pub name: String,
    pub offset: usize,
    pub len: usize,
    pub numeric: bool,
}

/// Länge einer Zeichenkomponente in Zeichen (`ucLength / 2`, siehe `sap_char_length`). Bei NUM ist es die Anzahl der
/// Stellen (`ucLength` 8 für `POSITION NUM 4`, gemessen in FR-030).
fn component_chars(component: &RemoteComponent) -> usize {
    (component.uc_length / 2) as usize
}

/// Bezeichnung einer Remote-Komponente für Meldungen, etwa `FUNCNAME CHAR 30` oder `POSITION NUM 4`.
fn describe_remote_component(component: &RemoteComponent) -> String {
    if component.rfc_type == 0 || component.rfc_type == 6 {
        format!(
            "{} {} {}",
            component.name,
            sap_type_name(component.rfc_type),
            component_chars(component)
        )
    } else {
        format!(
            "{} {} (ucLength {})",
            component.name,
            sap_type_name(component.rfc_type),
            component.uc_length
        )
    }
}

/// Prüft einen TABLES-Aktualparameter gegen den Zeilentyp des Bausteins. `local` sind die Komponenten der lokalen
/// Zeile. Ergebnis: je Remote-Komponente der Versatz und die Länge in der lokalen Zeile (Reihenfolge der Remote-Seite).
/// Fehlende oder zusätzliche Komponenten, andere Typen und falsche Längen sind Übersetzungsfehler, mit dem Namen der
/// Komponente. Bei fehlender Komponente listet die Meldung die Komponenten im Zielsystem.
pub fn check_table_argument(
    destination: &str,
    function: &str,
    param: &RemoteParam,
    local: &[LocalComponent],
) -> Result<Vec<RowField>, String> {
    let name = &param.name;
    if param.dir != SapDir::Table {
        return Err(format!(
            "Parameter '{name}' of function module '{function}' in destination '{destination}' is {} in SAP, not TABLES",
            caller_keyword_of(param.dir)
        ));
    }
    if param.row.is_empty() {
        return Err(format!(
            "TABLES parameter '{name}' of function module '{function}' in destination '{destination}' has no components in SAP"
        ));
    }
    let sap_list = param
        .row
        .iter()
        .map(describe_remote_component)
        .collect::<Vec<_>>()
        .join(", ");
    let mut fields = Vec::with_capacity(param.row.len());
    for component in &param.row {
        let Some(found) = local
            .iter()
            .find(|l| l.name.eq_ignore_ascii_case(&component.name))
        else {
            return Err(format!(
                "Component '{}' of TABLES parameter '{name}' is missing in the row type of the table (SAP components: {sap_list})",
                component.name
            ));
        };
        // Zulässig: CHAR gegen lokales `c`, NUM gegen lokales `c` oder `n` (R23), DATS gegen `d`, TIMS gegen `t`.
        // Andere SAP-Typen sind noch Übersetzungsfehler.
        let (expected_kind, expected) = match component.rfc_type {
            0 => (AbapKind::Char, "CHAR"),
            6 => (AbapKind::Num, "NUM (c or n)"),
            1 => (AbapKind::Date, "DATE (d)"),
            3 => (AbapKind::Time, "TIME (t)"),
            8 => (AbapKind::Int, "INT4 (i)"),
            9 => (AbapKind::Int2, "INT2"),
            10 => (AbapKind::Int1, "INT1"),
            31 => (AbapKind::Int8, "INT8"),
            4 => (AbapKind::Byte, "BYTE (x)"),
            2 => (AbapKind::Packed(0), "BCD (p)"),
            other => {
                return Err(format!(
                    "Component '{}' of TABLES parameter '{name}' has SAP type {}, which is not supported in a remote table row yet (FR-023)",
                    component.name,
                    sap_type_name(other)
                ))
            }
        };
        let kind_matches = match found.kind {
            AbapKind::Char => matches!(expected_kind, AbapKind::Char | AbapKind::Num),
            AbapKind::Num => expected_kind == AbapKind::Num,
            AbapKind::Date => expected_kind == AbapKind::Date,
            AbapKind::Time => expected_kind == AbapKind::Time,
            AbapKind::Int | AbapKind::Int1 | AbapKind::Int2 | AbapKind::Int8 | AbapKind::Byte => {
                found.kind == expected_kind
            }
            // Die Skala der lokalen Komponente gilt; SAP-Nachkommastellen liefert der Wrapper nicht.
            AbapKind::Packed(_) => matches!(expected_kind, AbapKind::Packed(_)),
            _ => false,
        };
        if !kind_matches {
            return Err(format!(
                "Component '{}' of the row type of TABLES parameter '{name}' has type {}, which does not match SAP type {expected}",
                component.name,
                found.kind.describe()
            ));
        }
        // Ganzzahlen und Bytefelder: die Breite folgt aus der Art (Bytes oder Stellen), nicht aus ucLength.
        let is_integer = matches!(
            found.kind,
            AbapKind::Int
                | AbapKind::Int1
                | AbapKind::Int2
                | AbapKind::Int8
                | AbapKind::Byte
                | AbapKind::Packed(_)
        );
        let sap_chars = component_chars(component);
        if !is_integer && found.len != sap_chars {
            return Err(format!(
                "Component '{}' of TABLES parameter '{name}' has length {sap_chars} in SAP and {} in ABAP",
                component.name, found.len
            ));
        }
        fields.push(RowField {
            name: component.name.clone(),
            offset: found.offset,
            len: if is_integer { found.len } else { sap_chars },
            numeric: expected_kind == AbapKind::Num,
        });
    }
    if let Some(extra) = local.iter().find(|l| {
        !param
            .row
            .iter()
            .any(|c| c.name.eq_ignore_ascii_case(&l.name))
    }) {
        return Err(format!(
            "Component '{}' of the row type of TABLES parameter '{name}' does not exist in SAP (SAP components: {sap_list})",
            extra.name
        ));
    }
    Ok(fields)
}

/// Der Aktualparameter muss eine Variable sein, wenn der Baustein ihn liest oder schreibt (IMPORTING, CHANGING,
/// TABLES). Ausdrücke sind dort ein Übersetzungsfehler. EXPORTING nimmt Ausdrücke an.
pub fn check_actual_is_variable(kw: FuncKw, param: &str, is_variable: bool) -> Result<(), String> {
    if matches!(kw, FuncKw::Importing | FuncKw::Changing | FuncKw::Tables) && !is_variable {
        return Err(format!(
            "{} parameter '{param}' of CALL FUNCTION ... DESTINATION expects a variable",
            kw.keyword()
        ));
    }
    Ok(())
}

/// Meldung, wenn der Zeilentyp eines TABLES-Parameters im Zielsystem nicht gelesen werden kann.
pub fn row_type_message(destination: &str, function: &str, param: &str, cause: &str) -> String {
    format!(
        "Row type of TABLES parameter '{param}' of function module '{function}' cannot be read in destination '{destination}': {cause}"
    )
}

/// Meldung, wenn ein Typ im DDIC-Ordner des Projekts fehlt. Sie nennt den Typ und die Datei, die dazu fehlt.
pub fn missing_type_message(function: &str, owner: &str, typ: &str, file: &str) -> String {
    format!(
        "DDIC type '{typ}' of {owner} in function module '{function}' is not in the DDIC folder of the project (expected file {file})"
    )
}

/// Schnittstelle eines Remote-Bausteins aus dem DDIC-Ordner des Projekts (FR-030, Stufe 1). Quelle sind die
/// Parameter aus `<gruppe>.fugr.xml` (Abschnitt `FUNCTIONS`) und die Typen aus den DDIC-Dateien des Ordners:
/// Datenelemente (`DTEL`), Strukturen (`TABL`) und Tabellentypen (`TTYP`). Ergebnis wie bei `remote_interface`, aber
/// ohne Verbindung zum System. Ein Typ, der im Ordner fehlt, ist ein Fehler mit dem Typnamen und der Datei.
///
/// Die Typen löst der Katalog (`TypeCatalog`) über `DirSource` auf (FR-031, Stufe 2). Der Katalog bekommt das bereits
/// gelesene `Ddic` des Projekts, nicht den Ordner: der Übersetzer hat hier keinen Ordnerpfad. Der Ort dient nur den
/// Meldungen des Katalogs, die hier nicht verwendet werden.
///
/// Richtungen wie bei `remote_interface`: Ein `IMPORTING` im Baustein ist `Import` (ABAP `EXPORTING` des
/// Aufrufers). Die Länge ist in Bytes wie `ucLength` (zwei je Zeichen); sie wird nur bei CHAR, NUM und TIMS geprüft.
///
/// Dieser Einstieg baut einen eigenen Katalog. Der Übersetzer nutzt `interface_from_catalog` mit einem Katalog für alle
/// Bausteine, damit das `Ddic` nur einmal kopiert wird.
pub fn interface_from_ddic(
    function: &XmlFunction,
    ddic: &Ddic,
) -> Result<Vec<RemoteParam>, String> {
    let catalog = TypeCatalog::new(Box::new(DirSource::new(PathBuf::new(), ddic.clone())));
    interface_from_catalog(function, &catalog)
}

/// Schnittstelle eines Bausteins aus einem vorhandenen Katalog (FR-031, Stufe 2). Wie `interface_from_ddic`, nur ohne
/// eigene Kopie des `Ddic`.
pub fn interface_from_catalog(
    function: &XmlFunction,
    catalog: &TypeCatalog,
) -> Result<Vec<RemoteParam>, String> {
    let fname = function.name.to_uppercase();
    function
        .params
        .iter()
        .map(|p| param_from_ddic(&fname, p, catalog))
        .collect()
}

fn param_from_ddic(
    function: &str,
    p: &XmlParam,
    catalog: &TypeCatalog,
) -> Result<RemoteParam, String> {
    let name = p.name.to_uppercase();
    let dir = match p.kind {
        ParamKind::Importing => SapDir::Import,
        ParamKind::Exporting => SapDir::Export,
        ParamKind::Changing => SapDir::Changing,
        ParamKind::Tables => SapDir::Table,
    };
    if dir == SapDir::Table {
        // Zeilentyp: DBSTRUCT ist die Struktur selbst, TYP ein Tabellentyp mit Standardzugriff (wie in FR-021).
        let owner = format!("TABLES parameter '{name}'");
        let row = if p.dbstruct.is_empty() {
            table_type_row(function, &owner, &p.typ, catalog)?
        } else {
            p.dbstruct.clone()
        };
        return Ok(RemoteParam {
            row: struct_components(function, &owner, &row, catalog)?,
            name,
            rfc_type: 5,
            dir,
            length: 0,
        });
    }
    let (rfc_type, length) = scalar_type(function, &name, &p.typ, catalog)?;
    Ok(RemoteParam {
        name,
        rfc_type,
        dir,
        length,
        row: Vec::new(),
    })
}

/// Zeilentyp eines Tabellentyps aus dem Ordner (`TTYP`, Zeilenart Struktur). Fehlt die Datei, ist das ein Fehler.
fn table_type_row(
    function: &str,
    owner: &str,
    typ: &str,
    catalog: &TypeCatalog,
) -> Result<String, String> {
    let key = typ.to_lowercase();
    catalog.table_row(&key).map_err(|e| match e {
        TypeError::Unsupported { reason, .. } => format!(
            "Table type '{}' of {owner} in function module '{function}' {reason}",
            typ.to_uppercase()
        ),
        // Ein Name, der kein Tabellentyp ist (etwa eine Struktur), fehlt als Tabellentyp im Ordner.
        TypeError::UnknownType { .. } | TypeError::WrongKind { .. } => missing_type_message(
            function,
            owner,
            &typ.to_uppercase(),
            &format!("{key}.ttyp.xml"),
        ),
        other => other.to_string(),
    })
}

/// Komponenten einer Struktur aus dem Ordner als Zeilentyp. Fehlt die Struktur, ist das ein Fehler mit dem Namen.
fn struct_components(
    function: &str,
    owner: &str,
    row: &str,
    catalog: &TypeCatalog,
) -> Result<Vec<RemoteComponent>, String> {
    let key = row.to_lowercase();
    let fields = catalog.components(&key).map_err(|e| match e {
        // Der Name des Fehlers ist `typ-feld` (siehe `TypeCatalog::components`).
        TypeError::Unsupported { name, reason } => {
            let field = name.rsplit_once('-').map_or(name.as_str(), |(_, f)| f);
            format!(
                "Component '{}' of row type '{}' of {owner} in function module '{function}' {reason}",
                field.to_uppercase(),
                row.to_uppercase()
            )
        }
        // Ein Name, der keine Struktur ist, fehlt als Struktur im Ordner.
        TypeError::UnknownType { .. } | TypeError::WrongKind { .. } => missing_type_message(
            function,
            owner,
            &row.to_uppercase(),
            &format!("{key}.tabl.xml"),
        ),
        other => other.to_string(),
    })?;
    fields
        .iter()
        .map(|(field, ty)| {
            let (rfc_type, length) = wire_type(ty).map_err(|reason| {
                format!(
                    "Component '{}' of row type '{}' of {owner} in function module '{function}' {reason}",
                    field.to_uppercase(),
                    row.to_uppercase()
                )
            })?;
            Ok(RemoteComponent {
                name: field.to_uppercase(),
                rfc_type,
                uc_length: length as u32,
            })
        })
        .collect()
}

/// RFC-Typ und Länge (`ucLength`) eines skalaren Parameters aus dem Ordner. Datenelement, Struktur (RFC-Typ
/// STRUCTURE) oder Tabellentyp (Fehler). Ein Name, der Datenelement und Struktur zugleich ist, ergibt die Struktur, weil
/// der Katalog sie zuerst sucht (FR-031, O4).
fn scalar_type(
    function: &str,
    param: &str,
    typ: &str,
    catalog: &TypeCatalog,
) -> Result<(i32, i32), String> {
    let key = typ.to_lowercase();
    let owner = format!("parameter '{param}'");
    let type_message = |reason: &str| {
        format!(
            "Type '{}' of {owner} in function module '{function}' {reason}",
            typ.to_uppercase()
        )
    };
    // Die Art bestimmt der Katalog (FR-031, O4 zu gleichen Namen in zwei Arten).
    let kind = catalog.kind_of(&key).map_err(|e| e.to_string())?;
    match kind {
        Some(NameKind::Element) => {
            let ty = catalog.element_type(&key).map_err(|e| match e {
                TypeError::Unsupported { reason, .. } => type_message(&reason),
                other => other.to_string(),
            })?;
            wire_type(&ty).map_err(|reason| type_message(&reason))
        }
        Some(NameKind::Struct) => Ok((17, 0)),
        Some(NameKind::TableType) => Err(type_message(
            "is a table type, which is only supported for TABLES",
        )),
        None => Err(missing_type_message(
            function,
            &owner,
            &typ.to_uppercase(),
            &format!("{key}.dtel.xml or {key}.tabl.xml"),
        )),
    }
}

/// RFC-Typ und `ucLength` eines ABAP-Typs aus dem Katalog. `Err` mit dem Grund, wenn der Typ nicht abbildbar ist.
/// Die Länge ist 2 je Zeichen (`ucLength`); bei den übrigen Typen ohne Längenprüfung ist sie 0. Die Zuordnung
/// folgt der Tabelle in `doc/sprache.md`, 5w (W5, W6).
fn wire_type(ty: &AbapType) -> Result<(i32, i32), String> {
    Ok(match ty {
        AbapType::Char(n) => (0, (*n as i32) * 2),
        AbapType::Num(n) => (6, (*n as i32) * 2),
        AbapType::Date => (1, 16),
        AbapType::Time => (3, 12),
        AbapType::Int4 => (8, 0),
        AbapType::Int2 => (9, 0),
        AbapType::Int1 => (10, 0),
        AbapType::Int8 => (31, 0),
        AbapType::Raw(n) => (4, *n as i32),
        AbapType::Dec { .. } => (2, 0),
        AbapType::Str => (29, 0),
        other => {
            return Err(format!(
                "has type {}, which is not supported yet",
                other.describe()
            ))
        }
    })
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
        module
            .parameters()
            .iter()
            .map(|p| -> Result<RemoteParam, String> {
                let dir = match p.direction {
                    librfc_rust::ParameterDirection::Import => SapDir::Import,
                    librfc_rust::ParameterDirection::Export => SapDir::Export,
                    librfc_rust::ParameterDirection::Changing => SapDir::Changing,
                    librfc_rust::ParameterDirection::Table => SapDir::Table,
                };
                // Der Zeilentyp wird nur für TABLES gelesen
                let row = if dir == SapDir::Table {
                    p.fields()
                        .map_err(|e| {
                            row_type_message(destination, function, &p.name, &e.to_string())
                        })?
                        .into_iter()
                        .map(|f| RemoteComponent {
                            name: f.name.to_uppercase(),
                            rfc_type: f.datatype.code(),
                            uc_length: f.uc_length,
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                Ok(RemoteParam {
                    name: p.name.to_uppercase(),
                    rfc_type: p.datatype.code(),
                    dir,
                    length: p.uc_length as i32,
                    row,
                })
            })
            .collect()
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
            row: Vec::new(),
        }
    }

    fn component(name: &str, rfc_type: i32, uc_length: u32) -> RemoteComponent {
        RemoteComponent {
            name: name.to_string(),
            rfc_type,
            uc_length,
        }
    }

    fn table_param(row: Vec<RemoteComponent>) -> RemoteParam {
        RemoteParam {
            name: "FUNCTIONS".to_string(),
            rfc_type: 5,
            dir: SapDir::Table,
            length: 0,
            row,
        }
    }

    fn local(name: &str, kind: AbapKind, len: usize, offset: usize) -> LocalComponent {
        LocalComponent {
            name: name.to_string(),
            kind,
            len,
            offset,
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
    fn tables_actual_is_not_checked_as_a_scalar_argument() {
        let p = param("FUNCTIONS", 5, SapDir::Table, 0);
        let err = check(&p, FuncKw::Tables, AbapKind::Struct, 0).unwrap_err();
        assert!(err.contains("check_table_argument"), "{err}");
    }

    #[test]
    fn tables_row_with_matching_char_components_maps_offsets_in_remote_order() {
        let p = table_param(vec![
            component("FUNCNAME", 0, 60),
            component("GROUPNAME", 0, 52),
        ]);
        let locals = [
            local("groupname", AbapKind::Char, 26, 60),
            local("funcname", AbapKind::Char, 30, 0),
        ];
        let fields = check_table_argument("H20_TEST", "RFC_FUNCTION_SEARCH", &p, &locals)
            .expect("matching row");
        assert_eq!(
            fields,
            vec![
                RowField {
                    name: "FUNCNAME".into(),
                    offset: 0,
                    len: 30,
                    numeric: false,
                },
                RowField {
                    name: "GROUPNAME".into(),
                    offset: 60,
                    len: 26,
                    numeric: false,
                },
            ]
        );
    }

    #[test]
    fn tables_row_component_missing_locally_lists_the_sap_components() {
        let p = table_param(vec![
            component("FUNCNAME", 0, 60),
            component("GROUPNAME", 0, 52),
        ]);
        let locals = [local("FUNCNAME", AbapKind::Char, 30, 0)];
        let err = check_table_argument("H20_TEST", "RFC_FUNCTION_SEARCH", &p, &locals).unwrap_err();
        assert!(
            err.contains("Component 'GROUPNAME' of TABLES parameter 'FUNCTIONS' is missing"),
            "{err}"
        );
        assert!(
            err.contains("SAP components: FUNCNAME CHAR 30, GROUPNAME CHAR 26"),
            "{err}"
        );
    }

    #[test]
    fn tables_row_char_component_with_wrong_length_names_both_lengths() {
        let p = table_param(vec![component("FUNCNAME", 0, 60)]);
        let locals = [local("FUNCNAME", AbapKind::Char, 60, 0)];
        let err = check_table_argument("H20_TEST", "RFC_FUNCTION_SEARCH", &p, &locals).unwrap_err();
        assert!(
            err.contains("'FUNCNAME'") && err.contains("length 30 in SAP and 60 in ABAP"),
            "{err}"
        );
    }

    #[test]
    fn tables_row_with_an_extra_local_component_is_a_translation_error() {
        let p = table_param(vec![component("FUNCNAME", 0, 60)]);
        let locals = [
            local("FUNCNAME", AbapKind::Char, 30, 0),
            local("EXTRA", AbapKind::Char, 4, 60),
        ];
        let err = check_table_argument("H20_TEST", "RFC_FUNCTION_SEARCH", &p, &locals).unwrap_err();
        assert!(
            err.contains("'EXTRA'") && err.contains("does not exist in SAP"),
            "{err}"
        );
    }

    #[test]
    fn tables_row_decimal_component_needs_a_local_packed_field() {
        // DEC (BCD) in Zeilen: nur gegen lokales `p` (Art Packed), ein anderer lokaler Typ ist ein Fehler.
        let p = table_param(vec![component("PREIS", 2, 16)]);
        let locals = [local("PREIS", AbapKind::Other("string".into()), 8, 0)];
        let err = check_table_argument("H20_TEST", "Z_FM", &p, &locals).unwrap_err();
        assert!(err.contains("'PREIS'") && err.contains("BCD (p)"), "{err}");
    }

    #[test]
    fn tables_row_num_component_matches_a_local_n_of_the_same_digits() {
        // POSITION NUM 4: ucLength 8 (gemessen, FR-030), also 4 Stellen.
        let p = table_param(vec![component("POSITION", 6, 8)]);
        let locals = [local("POSITION", AbapKind::Num, 4, 0)];
        let fields = check_table_argument("H20_TEST", "DDIF_FIELDINFO_GET", &p, &locals)
            .expect("n of the same digits");
        assert_eq!(
            fields,
            vec![RowField {
                name: "POSITION".into(),
                offset: 0,
                len: 4,
                numeric: true,
            }]
        );
    }

    #[test]
    fn tables_row_num_component_accepts_a_local_c_of_the_same_length() {
        let p = table_param(vec![component("LENG", 6, 12)]);
        let locals = [local("LENG", AbapKind::Char, 6, 4)];
        let fields = check_table_argument("H20_TEST", "DDIF_FIELDINFO_GET", &p, &locals)
            .expect("c of the same length");
        assert_eq!(
            fields,
            vec![RowField {
                name: "LENG".into(),
                offset: 4,
                len: 6,
                numeric: true,
            }]
        );
    }

    #[test]
    fn tables_row_num_component_with_another_digit_count_names_both_lengths() {
        // POSITION NUM 4 gegen lokales n 6: Stellen weichen ab.
        let p = table_param(vec![component("POSITION", 6, 8)]);
        let locals = [local("POSITION", AbapKind::Num, 6, 0)];
        let err = check_table_argument("H20_TEST", "DDIF_FIELDINFO_GET", &p, &locals).unwrap_err();
        assert!(
            err.contains("'POSITION'") && err.contains("length 4 in SAP and 6 in ABAP"),
            "{err}"
        );
    }

    #[test]
    fn tables_row_date_component_with_a_date_local_is_accepted() {
        // DATS (SAP-Typ 1, 16 Bytes Wire) gegen lokales `d` (8 Zeichen)
        let p = table_param(vec![component("FROM_DAT", 1, 16)]);
        let locals = [local("FROM_DAT", AbapKind::Date, 8, 0)];
        let fields = check_table_argument("H20_TEST", "BAPI_USER_GET_DETAIL", &p, &locals).unwrap();
        assert_eq!(fields.len(), 1);
        assert!(!fields[0].numeric);
        assert_eq!(fields[0].len, 8);
    }

    #[test]
    fn tables_row_date_component_with_a_char_local_is_a_type_error() {
        let p = table_param(vec![component("FROM_DAT", 1, 16)]);
        let locals = [local("FROM_DAT", AbapKind::Char, 8, 0)];
        let err =
            check_table_argument("H20_TEST", "BAPI_USER_GET_DETAIL", &p, &locals).unwrap_err();
        assert!(
            err.contains("'FROM_DAT'") && err.contains("DATE (d)"),
            "{err}"
        );
    }

    #[test]
    fn tables_row_num_component_with_a_date_local_is_a_type_error() {
        let p = table_param(vec![component("POSITION", 6, 8)]);
        let locals = [local("POSITION", AbapKind::Date, 8, 0)];
        let err = check_table_argument("H20_TEST", "DDIF_FIELDINFO_GET", &p, &locals).unwrap_err();
        assert!(
            err.contains("'POSITION'")
                && err.contains("d (DATS)")
                && err.contains("SAP type NUM (c or n)"),
            "{err}"
        );
    }

    #[test]
    fn char_component_does_not_accept_a_local_n() {
        // Umgekehrt: CHAR in SAP verlangt lokal `c`, auch bei gleicher Länge.
        let p = table_param(vec![component("TABNAME", 0, 60)]);
        let locals = [local("TABNAME", AbapKind::Num, 30, 0)];
        let err = check_table_argument("H20_TEST", "DDIF_FIELDINFO_GET", &p, &locals).unwrap_err();
        assert!(
            err.contains("'TABNAME'") && err.contains("n (NUMC)") && err.contains("SAP type CHAR"),
            "{err}"
        );
    }

    #[test]
    fn missing_num_component_lists_it_with_its_digit_count() {
        let p = table_param(vec![
            component("TABNAME", 0, 60),
            component("POSITION", 6, 8),
        ]);
        let locals = [local("TABNAME", AbapKind::Char, 30, 0)];
        let err = check_table_argument("H20_TEST", "DDIF_FIELDINFO_GET", &p, &locals).unwrap_err();
        assert!(
            err.contains("Component 'POSITION' of TABLES parameter 'FUNCTIONS' is missing")
                && err.contains("POSITION NUM 4"),
            "{err}"
        );
    }

    #[test]
    fn tables_row_with_a_non_char_local_component_is_a_type_error() {
        let p = table_param(vec![component("FUNCNAME", 0, 60)]);
        let locals = [local("FUNCNAME", AbapKind::Int, 4, 0)];
        let err = check_table_argument("H20_TEST", "Z_FM", &p, &locals).unwrap_err();
        assert!(
            err.contains("'FUNCNAME'") && err.contains("i (INT4)") && err.contains("SAP type CHAR"),
            "{err}"
        );
    }

    #[test]
    fn tables_row_without_components_in_sap_is_a_translation_error() {
        let p = table_param(Vec::new());
        let err = check_table_argument("H20_TEST", "Z_FM", &p, &[]).unwrap_err();
        assert!(err.contains("has no components in SAP"), "{err}");
    }

    #[test]
    fn tables_argument_for_an_importing_parameter_is_a_direction_error() {
        let p = param("FUNCNAME", 0, SapDir::Import, 60);
        let err = check_table_argument("H20_TEST", "Z_FM", &p, &[]).unwrap_err();
        assert!(
            err.contains("'FUNCNAME'") && err.contains("is EXPORTING in SAP, not TABLES"),
            "{err}"
        );
    }

    #[test]
    fn expression_for_importing_changing_or_tables_is_rejected() {
        assert!(check_actual_is_variable(FuncKw::Tables, "functions", false).is_err());
        let err = check_actual_is_variable(FuncKw::Tables, "functions", false).unwrap_err();
        assert!(
            err.contains("TABLES parameter 'functions'") && err.contains("expects a variable"),
            "{err}"
        );
        assert!(check_actual_is_variable(FuncKw::Importing, "x", false).is_err());
        assert!(check_actual_is_variable(FuncKw::Changing, "x", false).is_err());
    }

    #[test]
    fn expression_for_exporting_and_variables_for_tables_are_accepted() {
        assert!(check_actual_is_variable(FuncKw::Exporting, "x", false).is_ok());
        assert!(check_actual_is_variable(FuncKw::Tables, "functions", true).is_ok());
    }

    #[test]
    fn row_type_message_names_parameter_function_and_destination() {
        let msg = row_type_message("H20_TEST", "RFC_FUNCTION_SEARCH", "FUNCTIONS", "no fields");
        assert!(
            msg.contains("'FUNCTIONS'")
                && msg.contains("'RFC_FUNCTION_SEARCH'")
                && msg.contains("'H20_TEST'"),
            "{msg}"
        );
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
    fn structure_with_number_date_and_time_components_is_accepted() {
        // Wie in BAPI_USER_GET_DETAIL (ADMINDATA: ERDAT, MODDATE; NUMC und TIMS nach FR-023)
        let comps = vec![
            ("ERDAT".to_string(), AbapKind::Date, 8usize),
            ("NUMC".to_string(), AbapKind::Num, 4usize),
            ("TIMS".to_string(), AbapKind::Time, 6usize),
        ];
        assert!(check_struct_components("S_IN", &comps).is_ok());
    }

    #[test]
    fn structure_with_integer_components_is_accepted_and_others_are_named() {
        let comps = vec![
            ("A".to_string(), AbapKind::Int, 0usize),
            ("B".to_string(), AbapKind::Int1, 0),
            ("C".to_string(), AbapKind::Int2, 0),
            ("D".to_string(), AbapKind::Int8, 0),
        ];
        assert!(check_struct_components("S_IN", &comps).is_ok());
        let bad = vec![("P".to_string(), AbapKind::Other("p".into()), 0usize)];
        let err = check_struct_components("S_IN", &bad).unwrap_err();
        assert!(err.contains("'P'") && err.contains("'S_IN'"), "{err}");
    }

    #[test]
    fn table_row_integer_component_matches_its_sap_type_and_keeps_its_digits() {
        // BAPIUSEXTIDHEAD.EXTID_LEN: LONG_LEN, INT2 mit 5 Stellen (h20)
        let p = table_param(vec![component("LONG_LEN", 9, 0)]);
        let locals = [local("LONG_LEN", AbapKind::Int2, 5, 0)];
        let fields = check_table_argument("H20_TEST", "BAPI_TEST", &p, &locals).unwrap();
        assert_eq!(fields[0].len, 5);
        assert!(!fields[0].numeric);
        let char_local = [local("LONG_LEN", AbapKind::Char, 5, 0)];
        let err = check_table_argument("H20_TEST", "BAPI_TEST", &p, &char_local).unwrap_err();
        assert!(err.contains("does not match SAP type INT2"), "{err}");
    }

    #[test]
    fn packed_components_are_accepted_in_structures_and_rows() {
        // BAPI_USER_GET_DETAIL, UCLASS-COUNTRY_SURCHARGE: DEC/BCD (rfc_type 2) als Komponente
        let comps = vec![("COUNTRY_SURCHARGE".to_string(), AbapKind::Packed(2), 0usize)];
        assert!(check_struct_components("UCLASS", &comps).is_ok());
        let p = table_param(vec![component("SURCHARGE", 2, 0)]);
        let locals = [local("SURCHARGE", AbapKind::Packed(2), 5, 0)];
        let fields = check_table_argument("H20_TEST", "BAPI_TEST", &p, &locals).unwrap();
        assert_eq!(fields[0].len, 5, "packed width is the local byte count");
        assert!(!fields[0].numeric);
        let char_local = [local("SURCHARGE", AbapKind::Char, 5, 0)];
        let err = check_table_argument("H20_TEST", "BAPI_TEST", &p, &char_local).unwrap_err();
        assert!(err.contains("does not match SAP type BCD"), "{err}");
    }

    /// Schnittstelle wie in einer `*.fugr.xml`: `IMPORTING TABNAME TYPE ZRFC_TABNAME`, `EXPORTING DFIES_WA TYPE DFIES`,
    /// `TABLES DFIES_TAB` mit `DBSTRUCT DFIES`.
    const FM_FUNCTIONS: &str = r#"<FUNCTIONS><item><FUNCNAME>DDIF_TEST</FUNCNAME><IMPORT><RSIMP><PARAMETER>TABNAME</PARAMETER><TYP>ZRFC_TABNAME</TYP></RSIMP></IMPORT><EXPORT><RSEXP><PARAMETER>DFIES_WA</PARAMETER><TYP>DFIES</TYP></RSEXP></EXPORT><TABLES><RSTBL><PARAMETER>DFIES_TAB</PARAMETER><DBSTRUCT>DFIES</DBSTRUCT></RSTBL></TABLES></item></FUNCTIONS>"#;

    /// Der erste Baustein einer `*.fugr.xml` mit dem Abschnitt `FUNCTIONS` `functions` (Hülle wie bei abapGit).
    fn first_function(functions: &str) -> XmlFunction {
        let src = format!(
            r#"<abapGit><asx:abap xmlns:asx="http://www.sap.com/abapxml"><asx:values>{functions}</asx:values></asx:abap></abapGit>"#
        );
        crate::fugr_xml::read_functions("ddic/zf.fugr.xml", &src)
            .expect("reads")
            .remove(0)
    }

    /// Datenelement mit Länge (Art CHAR), wie `dtel.xml` im Ordner.
    fn dtel_char(name: &str, len: &str) -> (String, String) {
        (
            format!("{name}.dtel.xml"),
            format!(
                "<DD04V><ROLLNAME>{}</ROLLNAME><DATATYPE>CHAR</DATATYPE><LENG>{len}</LENG></DD04V>",
                name.to_uppercase()
            ),
        )
    }

    /// Struktur mit Feldern `(Name, Art, Länge)`, wie `tabl.xml` im Ordner (Art und Länge direkt in DD03P).
    fn tabl(name: &str, fields: &[(&str, &str, &str)]) -> (String, String) {
        let rows: String = fields
            .iter()
            .map(|(f, t, l)| {
                format!("<DD03P><FIELDNAME>{f}</FIELDNAME><DATATYPE>{t}</DATATYPE><LENG>{l}</LENG></DD03P>")
            })
            .collect();
        (
            format!("{name}.tabl.xml"),
            format!(
                "<DD02V><TABNAME>{}</TABNAME></DD02V><DD03P_TABLE>{rows}</DD03P_TABLE>",
                name.to_uppercase()
            ),
        )
    }

    /// DDIC-Ordner mit der Struktur DFIES (3 Felder) und dem Datenelement ZRFC_TABNAME.
    fn folder_with_dfies() -> Ddic {
        crate::ddic::from_files(&[
            tabl(
                "dfies",
                &[
                    ("TABNAME", "CHAR", "000030"),
                    ("POSITION", "NUMC", "000004"),
                    ("LANGU", "CHAR", "000001"),
                ],
            ),
            dtel_char("zrfc_tabname", "000030"),
        ])
    }

    #[test]
    fn interface_from_ddic_takes_directions_types_and_the_row_type_from_the_folder() {
        let list = interface_from_ddic(&first_function(FM_FUNCTIONS), &folder_with_dfies())
            .expect("interface");
        // Parameter in Dokumentreihenfolge: IMPORTING (Baustein), EXPORTING (Baustein), TABLES
        assert_eq!(
            list[0],
            RemoteParam {
                name: "TABNAME".to_string(),
                rfc_type: 0,
                dir: SapDir::Import,
                length: 60,
                row: Vec::new(),
            }
        );
        assert_eq!(list[1].name, "DFIES_WA");
        assert_eq!((list[1].dir, list[1].rfc_type), (SapDir::Export, 17));
        assert_eq!(list[2].name, "DFIES_TAB");
        assert_eq!((list[2].dir, list[2].rfc_type), (SapDir::Table, 5));
        let row: Vec<(&str, i32, u32)> = list[2]
            .row
            .iter()
            .map(|c| (c.name.as_str(), c.rfc_type, c.uc_length))
            .collect();
        // NUMC 4 ist NUM mit ucLength 8 (zwei je Stelle), wie in der Messung von FR-030
        assert_eq!(
            row,
            vec![("TABNAME", 0, 60), ("POSITION", 6, 8), ("LANGU", 0, 2)]
        );
    }

    #[test]
    fn interface_from_ddic_reports_a_missing_row_structure_by_name_and_file() {
        let src = r#"<FUNCTIONS><item><FUNCNAME>DDIF_TEST</FUNCNAME><TABLES><RSTBL><PARAMETER>DFIES_TAB</PARAMETER><DBSTRUCT>DFIES</DBSTRUCT></RSTBL></TABLES></item></FUNCTIONS>"#;
        let ddic = crate::ddic::from_files(&[dtel_char("zrfc_tabname", "000030")]);
        let err = interface_from_ddic(&first_function(src), &ddic).expect_err("row type missing");
        assert!(err.contains("'DFIES'"), "{err}");
        assert!(err.contains("dfies.tabl.xml"), "{err}");
        assert!(err.contains("TABLES parameter 'DFIES_TAB'"), "{err}");
    }

    #[test]
    fn interface_from_ddic_reports_a_missing_scalar_type_by_name_and_file() {
        let ddic = crate::ddic::from_files(&[tabl("dfies", &[("LANGU", "CHAR", "000001")])]);
        let err =
            interface_from_ddic(&first_function(FM_FUNCTIONS), &ddic).expect_err("type missing");
        assert!(err.contains("'ZRFC_TABNAME'"), "{err}");
        assert!(
            err.contains("zrfc_tabname.dtel.xml or zrfc_tabname.tabl.xml"),
            "{err}"
        );
    }

    #[test]
    fn interface_from_ddic_resolves_a_row_type_given_by_a_table_type() {
        let src = r#"<FUNCTIONS><item><FUNCNAME>DDIF_TEST</FUNCNAME><TABLES><RSTBL><PARAMETER>T</PARAMETER><TYP>ZT_DFIES</TYP></RSTBL></TABLES></item></FUNCTIONS>"#;
        let ttyp = (
            "zt_dfies.ttyp.xml".to_string(),
            "<DD40V><TYPENAME>ZT_DFIES</TYPENAME><ROWTYPE>DFIES</ROWTYPE><ROWKIND>S</ROWKIND><ACCESSMODE>T</ACCESSMODE></DD40V>".to_string(),
        );
        let files = vec![ttyp, tabl("dfies", &[("LANGU", "CHAR", "000001")])];
        let list = interface_from_ddic(&first_function(src), &crate::ddic::from_files(&files))
            .expect("interface");
        assert_eq!(list[0].rfc_type, 5);
        assert_eq!(list[0].row.len(), 1);
        assert_eq!(list[0].row[0].name, "LANGU");
    }

    #[test]
    fn interface_from_ddic_names_a_missing_table_type_file() {
        let src = r#"<FUNCTIONS><item><FUNCNAME>DDIF_TEST</FUNCNAME><TABLES><RSTBL><PARAMETER>T</PARAMETER><TYP>ZT_DFIES</TYP></RSTBL></TABLES></item></FUNCTIONS>"#;
        let err = interface_from_ddic(&first_function(src), &folder_with_dfies())
            .expect_err("table type missing");
        assert!(err.contains("'ZT_DFIES'"), "{err}");
        assert!(err.contains("zt_dfies.ttyp.xml"), "{err}");
    }

    #[test]
    fn interface_from_ddic_reports_an_unsupported_type_with_its_reason() {
        let src = r#"<FUNCTIONS><item><FUNCNAME>DDIF_TEST</FUNCNAME><IMPORT><RSIMP><PARAMETER>UCLEN</PARAMETER><TYP>ZRFC_RAW</TYP></RSIMP></IMPORT></item></FUNCTIONS>"#;
        let raw = (
            "zrfc_raw.dtel.xml".to_string(),
            "<DD04V><ROLLNAME>ZRFC_RAW</ROLLNAME><DATATYPE>FLTP</DATATYPE><LENG>000016</LENG></DD04V>".to_string(),
        );
        let err = interface_from_ddic(&first_function(src), &crate::ddic::from_files(&[raw]))
            .expect_err("FLTP is not supported");
        assert!(
            err.contains("'ZRFC_RAW'") && err.contains("'UCLEN'"),
            "{err}"
        );
        assert!(
            err.contains("has DDIC type FLTP, which is not supported yet"),
            "{err}"
        );
    }

    /// DDIC-Datenelement mit Art und Länge, wie `dtel.xml` im Ordner.
    fn dtel_typed(name: &str, datatype: &str, len: &str) -> (String, String) {
        (
            format!("{name}.dtel.xml"),
            format!(
                "<DD04V><ROLLNAME>{}</ROLLNAME><DATATYPE>{datatype}</DATATYPE><LENG>{len}</LENG></DD04V>",
                name.to_uppercase()
            ),
        )
    }

    /// Tabellentyp mit Zeilentyp und Zugriffsart, wie `ttyp.xml` im Ordner.
    fn ttyp(name: &str, row: &str, access: &str) -> (String, String) {
        (
            format!("{name}.ttyp.xml"),
            format!(
                "<DD40V><TYPENAME>{}</TYPENAME><ROWTYPE>{}</ROWTYPE><ROWKIND>S</ROWKIND><ACCESSMODE>{access}</ACCESSMODE></DD40V>",
                name.to_uppercase(),
                row.to_uppercase()
            ),
        )
    }

    /// Baustein mit einem TABLES-Parameter `TAB`, dessen Zeilenstruktur `ZROW` ist (DBSTRUCT).
    const FM_TABLES_ZROW: &str = r#"<FUNCTIONS><item><FUNCNAME>DDIF_TEST</FUNCNAME><TABLES><RSTBL><PARAMETER>TAB</PARAMETER><DBSTRUCT>ZROW</DBSTRUCT></RSTBL></TABLES></item></FUNCTIONS>"#;

    #[test]
    fn interface_from_ddic_keeps_string_decimal_and_integer_components_for_the_call_check() {
        // STRG, DEC und INT4 sind keine Zeichenkomponenten. Die Schnittstelle nimmt sie mit ihrem RFC-Typ auf, die
        // Prüfung am Aufruf lehnt sie ab (wie vor der Verdrahtung über den Katalog).
        let ddic = crate::ddic::from_files(&[tabl(
            "zrow",
            &[
                ("PREIS", "DEC", "000011"),
                ("ANZ", "INT4", "000010"),
                ("TXT", "STRG", "000000"),
            ],
        )]);
        let list = interface_from_ddic(&first_function(FM_TABLES_ZROW), &ddic).expect("interface");
        let row: Vec<(&str, i32, u32)> = list[0]
            .row
            .iter()
            .map(|c| (c.name.as_str(), c.rfc_type, c.uc_length))
            .collect();
        assert_eq!(row, vec![("PREIS", 2, 0), ("ANZ", 8, 0), ("TXT", 29, 0)]);
    }

    #[test]
    fn unsupported_row_component_is_reported_with_row_function_and_reason_as_before() {
        let ddic = crate::ddic::from_files(&[tabl("zrow", &[("ZZ", "FLTP", "000016")])]);
        let err = interface_from_ddic(&first_function(FM_TABLES_ZROW), &ddic)
            .expect_err("FLTP is not supported");
        assert_eq!(
            err,
            "Component 'ZZ' of row type 'ZROW' of TABLES parameter 'TAB' in function module 'DDIF_TEST' has DDIC type FLTP, which is not supported yet"
        );
    }

    #[test]
    fn decimal_and_string_elements_take_their_wire_types() {
        let ddic = crate::ddic::from_files(&[
            dtel_typed("zrfc_preis", "DEC", "000011"),
            dtel_typed("zrfc_txt", "STRG", "000000"),
        ]);
        let src = r#"<FUNCTIONS><item><FUNCNAME>DDIF_TEST</FUNCNAME><IMPORT><RSIMP><PARAMETER>PREIS</PARAMETER><TYP>ZRFC_PREIS</TYP></RSIMP></IMPORT><EXPORT><RSEXP><PARAMETER>TXT</PARAMETER><TYP>ZRFC_TXT</TYP></RSEXP></EXPORT></item></FUNCTIONS>"#;
        let list = interface_from_ddic(&first_function(src), &ddic).expect("interface");
        assert_eq!((list[0].rfc_type, list[0].length), (2, 0));
        assert_eq!((list[1].rfc_type, list[1].length), (29, 0));
    }

    #[test]
    fn structure_named_as_table_type_is_a_missing_table_type_as_before() {
        // DFIES ist eine Struktur, kein Tabellentyp: die Meldung nennt die fehlende Datei `dfies.ttyp.xml`.
        let src = r#"<FUNCTIONS><item><FUNCNAME>DDIF_TEST</FUNCNAME><TABLES><RSTBL><PARAMETER>T</PARAMETER><TYP>DFIES</TYP></RSTBL></TABLES></item></FUNCTIONS>"#;
        let err = interface_from_ddic(&first_function(src), &folder_with_dfies())
            .expect_err("DFIES is no table type");
        assert!(
            err.contains("'DFIES'") && err.contains("dfies.ttyp.xml"),
            "{err}"
        );
    }

    #[test]
    fn unsupported_table_type_keeps_its_reason_for_tables_and_its_kind_for_scalars() {
        let folder = crate::ddic::from_files(&[
            ttyp("zt_s", "dfies", "S"),
            tabl("dfies", &[("LANGU", "CHAR", "000001")]),
        ]);
        let tables = r#"<FUNCTIONS><item><FUNCNAME>DDIF_TEST</FUNCNAME><TABLES><RSTBL><PARAMETER>T</PARAMETER><TYP>ZT_S</TYP></RSTBL></TABLES></item></FUNCTIONS>"#;
        let err = interface_from_ddic(&first_function(tables), &folder)
            .expect_err("access mode S is not supported");
        assert_eq!(
            err,
            "Table type 'ZT_S' of TABLES parameter 'T' in function module 'DDIF_TEST' has table access mode S, which is not supported yet"
        );
        // Als skalarer Parameter bleibt die Art erhalten: ein Tabellentyp, nur für TABLES.
        let scalar = r#"<FUNCTIONS><item><FUNCNAME>DDIF_TEST</FUNCNAME><IMPORT><RSIMP><PARAMETER>X</PARAMETER><TYP>ZT_S</TYP></RSIMP></IMPORT></item></FUNCTIONS>"#;
        let err = interface_from_ddic(&first_function(scalar), &folder)
            .expect_err("a table type is no scalar");
        assert_eq!(
            err,
            "Type 'ZT_S' of parameter 'X' in function module 'DDIF_TEST' is a table type, which is only supported for TABLES"
        );
    }
}
