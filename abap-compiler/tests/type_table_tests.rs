//! Integrationstest für die eingebettete Typtabelle (FR-030, Stufe 3a). Der Akzeptanz-Runner prüft nur stdout. Dieser Test
//! übersetzt den Fall `m53_ddic_type_table` mit seinem DDIC-Ordner und startet das Programm mit der Diagnose-Variable
//! `ABAPRT_TYPE_INFO`. Geprüft wird die Beschreibung auf stderr, die die Laufzeit aus der eingebetteten Tabelle liest.
//!
//! Erwartete Werte sind von Hand aus den Feldern der Fixture hergeleitet (`zt_head.tabl.xml`): NR NUMC 4, NAME CHAR 20,
//! DATUM DATS 8, BETRAG DEC 15 mit 2 Nachkommastellen, ZAEHLER INT4 (10 Stellen). Versätze in Zeichen 0, 4, 24, 32, 47,
//! Breite 57. Die Struktur ZT_TEXT (mit STRG) fehlt in der Tabelle, weil der Katalog sie nicht darstellen kann.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Struktur `zt_head` als Beschreibung der Laufzeit (JSON).
const ZT_HEAD_JSON: &str = r#"{"kind":"struct","width":57,"components":[{"name":"nr","offset":0,"type":{"kind":"num","len":4}},{"name":"name","offset":4,"type":{"kind":"char","len":20}},{"name":"datum","offset":24,"type":{"kind":"date"}},{"name":"betrag","offset":32,"type":{"kind":"dec","digits":15,"scale":2}},{"name":"zaehler","offset":47,"type":{"kind":"int4"}}]}"#;

fn case_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/acceptance/m53_ddic_type_table")
}

/// Übersetzt den Fall in ein eigenes Arbeitsverzeichnis (je Test) und liefert den Pfad des Programms.
fn compile_case(name: &str) -> PathBuf {
    let work = std::env::temp_dir()
        .join("abapc-type-table-tests")
        .join(name);
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).expect("work directory");
    let exe = work.join("prog.exe");
    let compile = Command::new(env!("CARGO_BIN_EXE_abapc"))
        .arg(case_dir().join("prog.abap"))
        .arg("-o")
        .arg(&exe)
        .arg("--ddic")
        .arg(case_dir().join("ddic"))
        .output()
        .expect("abapc starts");
    assert!(
        compile.status.success(),
        "translation failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );
    exe
}

/// Startet das Programm. Mit `diagnose` wird `ABAPRT_TYPE_INFO` gesetzt, sonst ist die Variable nicht gesetzt.
fn run(exe: &Path, diagnose: Option<&str>) -> Output {
    let mut program = Command::new(exe);
    program.current_dir(exe.parent().expect("program directory"));
    program.env_remove("ABAPRT_TYPE_INFO");
    if let Some(name) = diagnose {
        program.env("ABAPRT_TYPE_INFO", name);
    }
    program.output().expect("program starts")
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn program_with_embedded_table_runs_and_prints_its_output() {
    let exe = compile_case("runs_and_prints");
    let output = run(&exe, None);
    assert!(
        output.status.success(),
        "program failed: {}",
        stderr_of(&output)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "type table embedded\n"
    );
}

#[test]
fn without_the_diagnosis_variable_nothing_is_written_to_stderr() {
    let exe = compile_case("no_variable");
    let output = run(&exe, None);
    assert_eq!(stderr_of(&output), "");
}

#[test]
fn structure_is_described_with_offsets_in_characters() {
    let exe = compile_case("struct_described");
    let output = run(&exe, Some("zt_head"));
    assert_eq!(
        stderr_of(&output),
        format!("type info 'zt_head': {ZT_HEAD_JSON}\n")
    );
}

#[test]
fn name_is_looked_up_without_regard_to_case() {
    let exe = compile_case("case_insensitive");
    let output = run(&exe, Some("ZT_HEAD"));
    assert_eq!(
        stderr_of(&output),
        format!("type info 'ZT_HEAD': {ZT_HEAD_JSON}\n")
    );
}

#[test]
fn table_type_is_described_with_its_row() {
    let exe = compile_case("table_described");
    let output = run(&exe, Some("zt_items"));
    assert_eq!(
        stderr_of(&output),
        format!("type info 'zt_items': {{\"kind\":\"table\",\"row\":{ZT_HEAD_JSON}}}\n")
    );
}

#[test]
fn structure_with_string_component_is_not_in_the_table() {
    let exe = compile_case("left_out");
    let output = run(&exe, Some("zt_text"));
    assert_eq!(stderr_of(&output), "type info 'zt_text': not found\n");
}

#[test]
fn table_type_with_a_left_out_row_is_not_in_the_table() {
    let exe = compile_case("left_out_table");
    let output = run(&exe, Some("zt_texts"));
    assert_eq!(stderr_of(&output), "type info 'zt_texts': not found\n");
}
