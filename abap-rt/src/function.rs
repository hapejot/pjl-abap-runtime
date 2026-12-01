//! Dynamischer Funktionsaufruf `CALL FUNCTION lv_name` (FR-025, Stufe 1).
//!
//! Der Compiler erzeugt je Baustein des Programms einen Wrapper, eine Formaltabelle (Name, Richtung, Pflicht,
//! Typdeskriptor) und eine Ausnahmeliste. Alle Bausteine stehen in einer Tabelle, sortiert nach Kleinschreibung.
//! Am Aufrufort baut der Compiler ein Argumentarray (Name, Richtung, Zeiger, Typdeskriptor) und die EXCEPTIONS-Liste
//! des Aufrufers. Zur Laufzeit sucht `abap_rt_dyn_call` den Namen, ruft den Wrapper auf und bildet dessen
//! Ausnahmecode auf die Nummer des Aufrufers ab. Der Wrapper prüft die Argumente über `abap_rt_dyn_bind`.
//!
//! Typdeskriptor: drei `i32` (Art, Länge, Struktur-Id). Ein Nullzeiger steht für einen nicht unterstützten Typ.
//! Art: 1 Ganzzahl, 2 Zeichen, 3 String, 4 Struktur, 5 Datum. Zwei Parameter passen zueinander, wenn ihre
//! Deskriptoren gleich sind (wie `same_ty_ignoring_char_kind` zur Übersetzungszeit).
//!
//! Alle Meldungen sind feste englische Texte. Die Dump-Bezeichnungen in Klammern sind eine Projektfestlegung
//! (nicht aus der SAP-Doku belegt).

use std::io::{self, Write};

/// Schlüsselwort des Parameters, wie es der Compiler kodiert: 0 IMPORTING, 1 EXPORTING, 2 CHANGING, 3 TABLES.
pub const DIR_IMPORTING: i32 = 0;
pub const DIR_EXPORTING: i32 = 1;
pub const DIR_CHANGING: i32 = 2;
/// TABLES (FR-021 Stufe 2): gleiche Richtung auf beiden Seiten, wie CHANGING.
pub const DIR_TABLES: i32 = 3;

/// Typdeskriptor: Art, Länge, Struktur-Id.
pub type Desc = (i32, i32, i32);

/// Formalparameter eines Bausteins in der Tabelle des Compilers (`repr(C)`, Felder wie im Codegen).
#[repr(C)]
pub struct DynFormal {
    pub name: *const u16,
    pub name_len: u64,
    /// Richtung des Formalparameters (siehe `DIR_*`)
    pub kw: i32,
    /// 1, wenn der Parameter fehlen darf (`OPTIONAL` oder `EXPORTING`, FR-027)
    pub optional: i32,
    pub desc: *const i32,
}

/// Argument des Aufrufers (`repr(C)`). `data` zeigt auf den Speicher der Variablen oder des Temporärs.
#[repr(C)]
pub struct DynArg {
    pub name: *const u16,
    pub name_len: u64,
    /// Richtung des Aufrufers: `EXPORTING`, `IMPORTING` oder `CHANGING` (siehe `DIR_*`)
    pub kw: i32,
    pub data: *mut u8,
    pub desc: *const i32,
}

/// Eintrag der EXCEPTIONS-Liste des Aufrufers (`repr(C)`). `name` `others` fängt alle nicht genannten Ausnahmen.
#[repr(C)]
pub struct DynException {
    pub name: *const u16,
    pub name_len: u64,
    pub number: i32,
}

/// Name (Zeiger, Länge) in der Ausnahmeliste eines Bausteins (`repr(C)`).
#[repr(C)]
pub struct DynName {
    pub name: *const u16,
    pub name_len: u64,
}

/// Ein Baustein in der Tabelle des Compilers (`repr(C)`). `invoke` ist der Wrapper; er liefert den Ausnahmecode
/// des Bausteins (0 = keine Ausnahme, sonst Position in `exceptions`, 1-basiert).
#[repr(C)]
pub struct DynFunction {
    pub name: *const u16,
    pub name_len: u64,
    pub invoke: unsafe extern "C" fn(*const DynArg, u64) -> i32,
    pub formals: *const DynFormal,
    pub nformals: u64,
    pub exceptions: *const DynName,
    pub nexceptions: u64,
}

/// Formalparameter für die reine Prüflogik.
#[derive(Debug, Clone, PartialEq)]
pub struct FormalSpec {
    pub name: String,
    pub dir: i32,
    pub optional: bool,
    pub desc: Option<Desc>,
}

/// Aktualparameter für die reine Prüflogik.
#[derive(Debug, Clone, PartialEq)]
pub struct ActualSpec {
    pub name: String,
    pub dir: i32,
    pub desc: Option<Desc>,
}

/// Ergebnis der Abbildung eines Ausnahmecodes auf die Ausnahmeliste des Aufrufers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Raised {
    /// SY-SUBRC nach dem Aufruf
    Subrc(i32),
    /// Ausnahme ohne Zuordnung (kein Eintrag und kein OTHERS): Name der Ausnahme
    Unhandled(String),
}

fn dir_keyword(dir: i32) -> &'static str {
    match dir {
        DIR_IMPORTING => "IMPORTING",
        DIR_EXPORTING => "EXPORTING",
        DIR_TABLES => "TABLES",
        _ => "CHANGING",
    }
}

/// Richtung, die der Formalparameter für einen Aktualparameter der Richtung `actual` haben muss: der Aufrufer
/// `EXPORTING` gibt an den Baustein `IMPORTING` weiter und umgekehrt (wie bei CALL FUNCTION, FR-021). `TABLES`
/// bleibt `TABLES` (FR-021 Stufe 2).
fn formal_dir_for(actual: i32) -> i32 {
    match actual {
        DIR_IMPORTING => DIR_EXPORTING,
        DIR_EXPORTING => DIR_IMPORTING,
        DIR_TABLES => DIR_TABLES,
        _ => DIR_CHANGING,
    }
}

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Ordnet jedem Formalparameter den Index des Aktualparameters zu (oder `None`, wenn er fehlt). Prüft Namen,
/// Richtung, Typ und Länge, doppelte Aktualparameter und fehlende Pflichtparameter. Die Meldungen nennen den
/// Baustein und den Parameter.
pub fn bind_arguments(
    function: &str,
    formals: &[FormalSpec],
    actuals: &[ActualSpec],
) -> Result<Vec<Option<usize>>, String> {
    let mut bound: Vec<Option<usize>> = vec![None; formals.len()];
    for (index, actual) in actuals.iter().enumerate() {
        let Some(slot) = formals
            .iter()
            .position(|f| same_name(&f.name, &actual.name))
        else {
            return Err(format!(
                "Runtime error: parameter '{}' is unknown for function module '{function}' (CALL_FUNCTION_PARAM_NOT_FOUND)",
                actual.name
            ));
        };
        let formal = &formals[slot];
        if bound[slot].is_some() {
            return Err(format!(
                "Runtime error: parameter '{}' is specified twice for function module '{function}' (CALL_FUNCTION_PARAM_DOUBLE)",
                actual.name
            ));
        }
        if formal.dir != formal_dir_for(actual.dir) {
            return Err(format!(
                "Runtime error: parameter '{}' of function module '{function}' is declared {} and cannot be passed with {} (CALL_FUNCTION_PARAM_KIND)",
                actual.name,
                dir_keyword(formal.dir),
                dir_keyword(actual.dir)
            ));
        }
        // Ein fehlender Deskriptor (nicht unterstützter Typ) passt zu nichts
        if formal.desc.is_none() || formal.desc != actual.desc {
            return Err(format!(
                "Runtime error: type or length of parameter '{}' does not match function module '{function}' (CALL_FUNCTION_PARAM_TYPE)",
                actual.name
            ));
        }
        bound[slot] = Some(index);
    }
    for (slot, formal) in formals.iter().enumerate() {
        if bound[slot].is_none() && !formal.optional {
            return Err(format!(
                "Runtime error: mandatory parameter '{}' of function module '{function}' is not passed (CALL_FUNCTION_PARAM_MISSING)",
                formal.name
            ));
        }
    }
    Ok(bound)
}

/// Bildet den Ausnahmecode des Bausteins (0 = keine, sonst Position in `callee`, 1-basiert) auf die Liste des
/// Aufrufers ab: erst der Name, dann OTHERS. Ohne Zuordnung ist die Ausnahme unbehandelt.
pub fn map_exception(code: i32, callee: &[String], caller: &[(String, i32)]) -> Raised {
    if code == 0 {
        return Raised::Subrc(0);
    }
    let name = usize::try_from(code - 1)
        .ok()
        .and_then(|i| callee.get(i))
        .cloned()
        .unwrap_or_else(|| format!("#{code}"));
    if let Some((_, number)) = caller.iter().find(|(n, _)| same_name(n, &name)) {
        return Raised::Subrc(*number);
    }
    if let Some((_, number)) = caller.iter().find(|(n, _)| same_name(n, "others")) {
        return Raised::Subrc(*number);
    }
    Raised::Unhandled(name)
}

/// Sucht einen Baustein in einer nach Kleinschreibung sortierten Liste von Namen. Liefert den Index.
pub fn find_sorted(names: &[String], key: &str) -> Option<usize> {
    names.binary_search_by(|n| n.as_str().cmp(key)).ok()
}

/// Name aus dem Aufruf: führende und nachgestellte Leerzeichen entfallen, Groß-/Kleinschreibung ist ohne Bedeutung.
pub fn normalize_name(raw: &str) -> String {
    raw.trim().to_lowercase()
}

/// Beendet das Programm mit einem Laufzeitfehler (Exit-Code 1).
fn fail(message: &str) -> ! {
    let _ = io::stdout().flush();
    eprintln!("{message}");
    std::process::exit(1)
}

/// Ausnahme eines Funktionsbausteins ohne Zuordnung (FR-021, Wortlaut wie bisher).
pub(crate) fn exit_unhandled_function_exception(function: &str, exception: &str) -> ! {
    fail(&format!(
        "Runtime error: exception '{exception}' raised by function module '{function}' is not handled (CALL FUNCTION without matching EXCEPTIONS entry)"
    ))
}

/// Eine Zeichenfolge aus Zeiger und Länge (UTF-16). Nullzeiger oder Länge 0 ergeben die leere Zeichenkette.
unsafe fn text(ptr: *const u16, len: u64) -> String {
    if ptr.is_null() || len == 0 {
        return String::new();
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len as usize))
}

/// Ein Feld aus Zeiger und Anzahl; Nullzeiger oder 0 ergeben einen leeren Ausschnitt.
unsafe fn items<'a, T>(ptr: *const T, count: u64) -> &'a [T] {
    if ptr.is_null() || count == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(ptr, count as usize)
    }
}

/// Typdeskriptor aus dem Zeiger; Nullzeiger ist ein nicht unterstützter Typ.
unsafe fn read_desc(ptr: *const i32) -> Option<Desc> {
    if ptr.is_null() {
        None
    } else {
        Some((*ptr, *ptr.add(1), *ptr.add(2)))
    }
}

/// Prüft die Argumente eines Aufrufs gegen die Formaltabelle des Bausteins und legt die Zeiger in `out` ab (je
/// Formalparameter, Nullzeiger für einen fehlenden optionalen Parameter). Der Wrapper ruft sie aus dem Codegen auf.
///
/// # Safety
/// `formals` zeigt auf `nformals` Einträge, `actuals` auf `nactuals` Einträge, `out` auf `nformals` Zeiger. `function`
/// zeigt auf `function_len` UTF-16-Einheiten.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_bind(
    function: *const u16,
    function_len: u64,
    formals: *const DynFormal,
    nformals: u64,
    actuals: *const DynArg,
    nactuals: u64,
    out: *mut *mut u8,
) {
    let function = text(function, function_len);
    let formal_specs: Vec<FormalSpec> = items(formals, nformals)
        .iter()
        .map(|f| FormalSpec {
            name: text(f.name, f.name_len),
            dir: f.kw,
            optional: f.optional != 0,
            desc: read_desc(f.desc),
        })
        .collect();
    let raw_actuals = items(actuals, nactuals);
    let actual_specs: Vec<ActualSpec> = raw_actuals
        .iter()
        .map(|a| ActualSpec {
            name: text(a.name, a.name_len),
            dir: a.kw,
            desc: read_desc(a.desc),
        })
        .collect();
    match bind_arguments(&function, &formal_specs, &actual_specs) {
        Err(message) => fail(&message),
        Ok(bound) => {
            for (i, slot) in bound.iter().enumerate() {
                let value = match slot {
                    Some(index) => raw_actuals[*index].data,
                    None => std::ptr::null_mut(),
                };
                *out.add(i) = value;
            }
        }
    }
}

/// Ruft einen Baustein über seinen Namen auf (`CALL FUNCTION lv_name`). Liefert SY-SUBRC.
///
/// # Safety
/// `functions` zeigt auf `count` Einträge, `name` auf `name_len` UTF-16-Einheiten, `args` auf `nargs` Argumente und
/// `exceptions` auf `nexceptions` Einträge. Die Tabelle ist nach Kleinschreibung der Namen sortiert.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_call(
    functions: *const DynFunction,
    count: u64,
    name: *const u16,
    name_len: u64,
    args: *const DynArg,
    nargs: u64,
    exceptions: *const DynException,
    nexceptions: u64,
) -> i32 {
    let shown = text(name, name_len);
    let key = normalize_name(&shown);
    let table = items(functions, count);
    let names: Vec<String> = table.iter().map(|f| text(f.name, f.name_len)).collect();
    let Some(index) = find_sorted(&names, &key) else {
        fail(&format!(
            "Runtime error: function module '{}' is not defined in the program (CALL_FUNCTION_NOT_FOUND)",
            shown.trim()
        ))
    };
    let function = &table[index];
    let caller: Vec<(String, i32)> = items(exceptions, nexceptions)
        .iter()
        .map(|e| (text(e.name, e.name_len), e.number))
        .collect();
    let callee: Vec<String> = items(function.exceptions, function.nexceptions)
        .iter()
        .map(|e| text(e.name, e.name_len))
        .collect();
    let code = (function.invoke)(args, nargs);
    match map_exception(code, &callee, &caller) {
        Raised::Subrc(rc) => rc,
        Raised::Unhandled(exception) => {
            exit_unhandled_function_exception(&names[index], &exception)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formal(name: &str, dir: i32, optional: bool, desc: Option<Desc>) -> FormalSpec {
        FormalSpec {
            name: name.into(),
            dir,
            optional,
            desc,
        }
    }

    fn actual(name: &str, dir: i32, desc: Option<Desc>) -> ActualSpec {
        ActualSpec {
            name: name.into(),
            dir,
            desc,
        }
    }

    const INT: Desc = (1, 4, 0);
    const CHAR8: Desc = (2, 8, 0);

    #[test]
    fn matching_arguments_bind_to_their_formal_parameters() {
        let formals = [
            formal("a", DIR_IMPORTING, false, Some(INT)),
            formal("sum", DIR_EXPORTING, false, Some(INT)),
        ];
        // Aufrufer: EXPORTING a (Formal IMPORTING), IMPORTING sum (Formal EXPORTING); Reihenfolge egal
        let actuals = [
            actual("sum", DIR_IMPORTING, Some(INT)),
            actual("a", DIR_EXPORTING, Some(INT)),
        ];
        assert_eq!(
            bind_arguments("zf_add", &formals, &actuals),
            Ok(vec![Some(1), Some(0)])
        );
    }

    #[test]
    fn name_comparison_ignores_case() {
        let formals = [formal("Value", DIR_IMPORTING, false, Some(INT))];
        let actuals = [actual("VALUE", DIR_EXPORTING, Some(INT))];
        assert_eq!(bind_arguments("zf", &formals, &actuals), Ok(vec![Some(0)]));
    }

    #[test]
    fn unknown_parameter_is_a_runtime_error_naming_it() {
        let formals = [formal("a", DIR_IMPORTING, false, Some(INT))];
        let actuals = [
            actual("a", DIR_EXPORTING, Some(INT)),
            actual("b", DIR_EXPORTING, Some(INT)),
        ];
        let message = bind_arguments("zf", &formals, &actuals).unwrap_err();
        assert!(
            message.contains("parameter 'b' is unknown for function module 'zf'"),
            "{message}"
        );
    }

    #[test]
    fn missing_mandatory_parameter_is_a_runtime_error_naming_it() {
        let formals = [formal("a", DIR_IMPORTING, false, Some(INT))];
        let message = bind_arguments("zf", &formals, &[]).unwrap_err();
        assert!(
            message.contains("mandatory parameter 'a' of function module 'zf' is not passed"),
            "{message}"
        );
    }

    #[test]
    fn optional_and_exporting_parameters_may_be_missing() {
        let formals = [
            formal("a", DIR_IMPORTING, true, Some(INT)),
            formal("out", DIR_EXPORTING, true, Some(INT)),
        ];
        assert_eq!(bind_arguments("zf", &formals, &[]), Ok(vec![None, None]));
    }

    #[test]
    fn wrong_direction_is_a_runtime_error_naming_the_parameter() {
        // Formal IMPORTING, Aufrufer CHANGING
        let formals = [formal("a", DIR_IMPORTING, false, Some(INT))];
        let actuals = [actual("a", DIR_CHANGING, Some(INT))];
        let message = bind_arguments("zf", &formals, &actuals).unwrap_err();
        assert!(
            message.contains("parameter 'a' of function module 'zf' is declared IMPORTING and cannot be passed with CHANGING"),
            "{message}"
        );
    }

    #[test]
    fn type_or_length_mismatch_is_a_runtime_error_naming_the_parameter() {
        let formals = [formal("a", DIR_IMPORTING, false, Some(INT))];
        let actuals = [actual("a", DIR_EXPORTING, Some(CHAR8))];
        let message = bind_arguments("zf", &formals, &actuals).unwrap_err();
        assert!(
            message.contains("type or length of parameter 'a' does not match function module 'zf'"),
            "{message}"
        );
    }

    #[test]
    fn character_length_must_match_exactly() {
        let formals = [formal("c", DIR_IMPORTING, false, Some((2, 10, 0)))];
        let actuals = [actual("c", DIR_EXPORTING, Some(CHAR8))];
        assert!(bind_arguments("zf", &formals, &actuals).is_err());
    }

    #[test]
    fn unsupported_type_never_matches() {
        // Ein fehlender Deskriptor passt weder auf die Formal- noch auf die Aktualseite
        let formals = [formal("a", DIR_IMPORTING, false, None)];
        let actuals = [actual("a", DIR_EXPORTING, None)];
        assert!(bind_arguments("zf", &formals, &actuals).is_err());
        let formals = [formal("a", DIR_IMPORTING, false, Some(INT))];
        let actuals = [actual("a", DIR_EXPORTING, None)];
        assert!(bind_arguments("zf", &formals, &actuals).is_err());
    }

    #[test]
    fn same_parameter_passed_twice_is_a_runtime_error() {
        let formals = [formal("a", DIR_IMPORTING, false, Some(INT))];
        let actuals = [
            actual("a", DIR_EXPORTING, Some(INT)),
            actual("A", DIR_EXPORTING, Some(INT)),
        ];
        let message = bind_arguments("zf", &formals, &actuals).unwrap_err();
        assert!(message.contains("'A' is specified twice"), "{message}");
    }

    #[test]
    fn exception_code_zero_means_success_with_subrc_zero() {
        assert_eq!(map_exception(0, &["kaputt".into()], &[]), Raised::Subrc(0));
    }

    #[test]
    fn exception_is_mapped_to_the_number_of_the_caller_by_name() {
        let callee = vec!["nicht_da".to_string(), "leer".to_string()];
        let caller = vec![("leer".to_string(), 7), ("others".to_string(), 9)];
        assert_eq!(map_exception(2, &callee, &caller), Raised::Subrc(7));
    }

    #[test]
    fn others_catches_exceptions_not_named_by_the_caller() {
        let callee = vec!["nicht_da".to_string()];
        let caller = vec![("others".to_string(), 3)];
        assert_eq!(map_exception(1, &callee, &caller), Raised::Subrc(3));
    }

    #[test]
    fn exception_without_entry_is_unhandled() {
        let callee = vec!["nicht_da".to_string()];
        let caller = vec![("leer".to_string(), 1)];
        assert_eq!(
            map_exception(1, &callee, &caller),
            Raised::Unhandled("nicht_da".into())
        );
    }

    #[test]
    fn function_lookup_uses_the_sorted_lowercase_table() {
        let names = vec![
            "zf_add".to_string(),
            "zf_fail".to_string(),
            "zf_move".to_string(),
        ];
        assert_eq!(find_sorted(&names, "zf_fail"), Some(1));
        assert_eq!(find_sorted(&names, "zf_nope"), None);
    }

    #[test]
    fn name_is_trimmed_and_lowercased_before_lookup() {
        assert_eq!(normalize_name("  ZF_Add   "), "zf_add");
        assert_eq!(normalize_name("zf_add\u{20}\u{20}"), "zf_add");
    }

    /// Tabelle mit Zeilentyp Ganzzahl (FR-021 Stufe 2): Deskriptor wie der Compiler ihn bildet (Art 100 + 1).
    const TABLE_OF_INT: Desc = (101, 4, 0);

    #[test]
    fn tables_argument_binds_to_tables_formal_with_same_descriptor() {
        let formals = [formal("t", DIR_TABLES, false, Some(TABLE_OF_INT))];
        let actuals = [actual("t", DIR_TABLES, Some(TABLE_OF_INT))];
        let bound = bind_arguments("zf", &formals, &actuals).expect("tables bind");
        assert_eq!(bound, vec![Some(0)]);
    }

    #[test]
    fn tables_argument_with_other_row_type_is_a_type_error() {
        let formals = [formal("t", DIR_TABLES, false, Some(TABLE_OF_INT))];
        let actuals = [actual("t", DIR_TABLES, Some((101, 8, 0)))];
        let err = bind_arguments("zf", &formals, &actuals).expect_err("row type differs");
        assert!(err.contains("CALL_FUNCTION_PARAM_TYPE"), "{err}");
    }

    #[test]
    fn tables_argument_for_a_changing_formal_is_a_kind_error() {
        let formals = [formal("t", DIR_CHANGING, false, Some(TABLE_OF_INT))];
        let actuals = [actual("t", DIR_TABLES, Some(TABLE_OF_INT))];
        let err = bind_arguments("zf", &formals, &actuals).expect_err("TABLES is not CHANGING");
        assert!(
            err.contains("declared CHANGING and cannot be passed with TABLES"),
            "{err}"
        );
    }

    #[test]
    fn missing_mandatory_tables_parameter_is_reported() {
        let formals = [formal("t", DIR_TABLES, false, Some(TABLE_OF_INT))];
        let err = bind_arguments("zf", &formals, &[]).expect_err("mandatory TABLES");
        assert!(err.contains("CALL_FUNCTION_PARAM_MISSING"), "{err}");
    }
}
