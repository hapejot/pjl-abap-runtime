//! Integrationstest für die Ordner-Quelle (FR-030, Stufe 3b). Der Akzeptanz-Runner prüft nur stdout. Dieser Test übersetzt
//! den Fall `m53_ddic_type_table` mit seiner eingebetteten Typtabelle und startet das Programm mit `ABAPRT_TYPE_INFO`.
//! Der DDIC-Ordner kommt aus dem Abschnitt `[ddic]` der Konfiguration: entweder `<Programm>.toml` neben dem Programm oder
//! die Datei aus `ABAPC_DB_CONFIG`. Geprüft wird die Diagnose auf stderr.
//!
//! Erwartete Werte: ZT_EXTRA ist im Ordner ein Datenelement NUMC 6 und fehlt in der eingebetteten Tabelle. ZT_HEAD steht
//! in beiden Quellen (im Ordner nur mit NR). Es gilt die eingebettete Beschreibung (Breite 57, siehe `type_table_tests.rs`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Struktur `zt_head` als Beschreibung der Laufzeit (JSON), wie die eingebettete Tabelle sie liefert.
const ZT_HEAD_JSON: &str = r#"{"kind":"struct","width":57,"components":[{"name":"nr","offset":0,"type":{"kind":"num","len":4}},{"name":"name","offset":4,"type":{"kind":"char","len":20}},{"name":"datum","offset":24,"type":{"kind":"date"}},{"name":"betrag","offset":32,"type":{"kind":"dec","digits":15,"scale":2}},{"name":"zaehler","offset":47,"type":{"kind":"int4"}}]}"#;

/// Datenelement ZT_EXTRA im Ordner: NUMC 6.
const ZT_EXTRA_DTEL: &str =
    "<DD04V><ROLLNAME>ZT_EXTRA</ROLLNAME><DATATYPE>NUMC</DATATYPE><LENG>000006</LENG></DD04V>";

/// Struktur ZT_HEAD im Ordner, nur mit dem Feld NR. Sie darf die eingebettete Fassung nicht ersetzen.
const ZT_HEAD_FOLDER_TABL: &str = "<DD02V><TABNAME>ZT_HEAD</TABNAME></DD02V><DD03P_TABLE><DD03P><FIELDNAME>NR</FIELDNAME><DATATYPE>NUMC</DATATYPE><LENG>000002</LENG></DD03P></DD03P_TABLE>";

fn case_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/acceptance/m53_ddic_type_table")
}

/// Übersetzt den Fall in ein eigenes Arbeitsverzeichnis (je Test) und liefert den Pfad des Programms.
fn compile_case(name: &str) -> PathBuf {
    let work = std::env::temp_dir()
        .join("abapc-type-folder-tests")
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

/// Schreibt eine Datei mit Inhalt und legt das Verzeichnis an.
fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("parent directory")).expect("directory");
    fs::write(path, text).expect("file");
}

/// Ordner mit einem zusätzlichen Typ und einer zweiten Fassung von ZT_HEAD.
fn write_folder_with_extra(dir: &Path) {
    write(&dir.join("zt_extra.dtel.xml"), ZT_EXTRA_DTEL);
    write(&dir.join("zt_head.tabl.xml"), ZT_HEAD_FOLDER_TABL);
}

/// Startet das Programm. `config_env` setzt `ABAPC_DB_CONFIG`, `diagnose` setzt `ABAPRT_TYPE_INFO`. Nicht gesetzte
/// Variablen werden entfernt, damit die Umgebung des Testlaufs keine Rolle spielt.
fn run(exe: &Path, config_env: Option<&Path>, diagnose: Option<&str>) -> Output {
    let mut program = Command::new(exe);
    program.current_dir(exe.parent().expect("program directory"));
    program.env_remove("ABAPRT_TYPE_INFO");
    program.env_remove("ABAPC_DB_CONFIG");
    if let Some(path) = config_env {
        program.env("ABAPC_DB_CONFIG", path);
    }
    if let Some(name) = diagnose {
        program.env("ABAPRT_TYPE_INFO", name);
    }
    program.output().expect("program starts")
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn ddic_section_next_to_the_program_adds_a_type_that_is_not_embedded() {
    let exe = compile_case("program_config");
    let work = exe.parent().expect("program directory").to_path_buf();
    write_folder_with_extra(&work.join("ddic"));
    // Unbekannte Abschnitte stören die Konfiguration nicht.
    write(
        &work.join("prog.toml"),
        "[ddic]\ndir = \"ddic\"\n\n[zukunft.abschnitt]\nwert = 1\n",
    );
    let output = run(&exe, None, Some("zt_extra"));
    assert!(
        output.status.success(),
        "program failed: {}",
        stderr_of(&output)
    );
    assert_eq!(
        stderr_of(&output),
        "type info 'zt_extra': {\"kind\":\"num\",\"len\":6}\n"
    );
}

#[test]
fn config_named_by_environment_variable_resolves_the_folder_against_its_own_directory() {
    let exe = compile_case("env_config");
    let cfg_dir = std::env::temp_dir()
        .join("abapc-type-folder-tests-cfg")
        .join("env_config");
    let _ = fs::remove_dir_all(&cfg_dir);
    write_folder_with_extra(&cfg_dir.join("ddic"));
    write(&cfg_dir.join("db.toml"), "[ddic]\ndir = \"ddic\"\n");
    let output = run(&exe, Some(&cfg_dir.join("db.toml")), Some("zt_extra"));
    assert_eq!(
        stderr_of(&output),
        "type info 'zt_extra': {\"kind\":\"num\",\"len\":6}\n"
    );
}

#[test]
fn embedded_type_wins_over_the_same_name_in_the_folder() {
    let exe = compile_case("embedded_wins");
    let work = exe.parent().expect("program directory").to_path_buf();
    write_folder_with_extra(&work.join("ddic"));
    write(&work.join("prog.toml"), "[ddic]\ndir = \"ddic\"\n");
    let output = run(&exe, None, Some("zt_head"));
    assert_eq!(
        stderr_of(&output),
        format!("type info 'zt_head': {ZT_HEAD_JSON}\n")
    );
}

#[test]
fn without_any_config_file_a_type_outside_the_table_is_not_found_and_nothing_fails() {
    let exe = compile_case("no_config");
    let output = run(&exe, None, Some("zt_extra"));
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(stderr_of(&output), "type info 'zt_extra': not found\n");
}

#[test]
fn config_without_ddic_section_gives_no_folder_and_no_error() {
    let exe = compile_case("no_ddic_section");
    let work = exe.parent().expect("program directory").to_path_buf();
    write_folder_with_extra(&work.join("ddic"));
    write(
        &work.join("prog.toml"),
        "[connections.DEFAULT]\nadapter = \"sqlite\"\npath = \"flug.sqlite\"\n",
    );
    let output = run(&exe, None, Some("zt_extra"));
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(stderr_of(&output), "type info 'zt_extra': not found\n");
}

#[test]
fn missing_folder_named_by_the_config_is_reported_with_its_path() {
    let exe = compile_case("missing_folder");
    let work = exe.parent().expect("program directory").to_path_buf();
    write(&work.join("prog.toml"), "[ddic]\ndir = \"gibt-es-nicht\"\n");
    let output = run(&exe, None, Some("zt_extra"));
    let stderr = stderr_of(&output);
    assert!(
        stderr.starts_with("type info 'zt_extra': type source failed: "),
        "{stderr}"
    );
    assert!(stderr.contains("gibt-es-nicht"), "{stderr}");
}

#[test]
fn invalid_config_file_is_reported_for_a_name_the_table_lacks() {
    let exe = compile_case("invalid_config");
    let work = exe.parent().expect("program directory").to_path_buf();
    write(&work.join("prog.toml"), "[ddic\ndir = \"ddic\"\n");
    let output = run(&exe, None, Some("zt_extra"));
    let stderr = stderr_of(&output);
    assert!(
        stderr.starts_with(
            "type info 'zt_extra': type source failed: invalid database configuration"
        ),
        "{stderr}"
    );
}

#[test]
fn name_in_the_embedded_table_is_answered_even_when_the_configured_folder_is_missing() {
    let exe = compile_case("missing_folder_embedded");
    let work = exe.parent().expect("program directory").to_path_buf();
    write(&work.join("prog.toml"), "[ddic]\ndir = \"gibt-es-nicht\"\n");
    let output = run(&exe, None, Some("zt_head"));
    assert_eq!(
        stderr_of(&output),
        format!("type info 'zt_head': {ZT_HEAD_JSON}\n")
    );
}
