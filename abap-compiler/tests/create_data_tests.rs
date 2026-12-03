//! Integrationstest für `CREATE DATA` mit Typen, die nur im DDIC-Ordner zur Laufzeit stehen (FR-032, Stufe 1). Der
//! Ordner kommt aus dem Abschnitt `[ddic]` der Konfiguration `<Programm>.toml` neben dem Programm. Der Akzeptanz-Runner
//! legt keine solche Datei an, deshalb dieser eigene Test.
//!
//! Erwartete Werte (eigene Vorgabe, FR-032):
//! - Struktur ZT_PAIR (KEY CHAR 10, VAL INT4) nur im Ordner: Komponenten über Name und Position, Zuweisung und Rechnung
//!   laufen über die Zweige der Typen `c` 10 und `i`, die das Programm kennt.
//! - Datenelement ZT_LONG (CHAR 37) nur im Ordner, kein Typ gleicher Länge im Programm: `WRITE` gibt 37 Leerzeichen aus,
//!   eine Zuweisung endet mit einem Laufzeitfehler (Stufe 2 offen).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PROGRAM: &str = "REPORT zt.
DATA dref TYPE REF TO data.
DATA key TYPE c LENGTH 10.
FIELD-SYMBOLS <s>.
FIELD-SYMBOLS <f>.
START-OF-SELECTION.
  CREATE DATA dref TYPE ('ZT_PAIR').
  ASSIGN dref->* TO <s>.
  ASSIGN COMPONENT 'KEY' OF STRUCTURE <s> TO <f>.
  <f> = 'alpha'.
  ASSIGN COMPONENT 'VAL' OF STRUCTURE <s> TO <f>.
  <f> = 5.
  <f> = <f> * 3.
  WRITE <f>.
  ASSIGN COMPONENT 1 OF STRUCTURE <s> TO <f>.
  WRITE / <f>.
  CREATE DATA dref TYPE ('ZT_LONG').
  ASSIGN dref->* TO <f>.
  WRITE / <f>.
  WRITE / 'end'.
  <f> = 'x'.
  WRITE / 'not reached'.
";

const ZT_LONG_DTEL: &str =
    "<DD04V><ROLLNAME>ZT_LONG</ROLLNAME><DATATYPE>CHAR</DATATYPE><LENG>000037</LENG></DD04V>";

const ZT_PAIR_TABL: &str = "<DD02V><TABNAME>ZT_PAIR</TABNAME></DD02V><DD03P_TABLE>\
<DD03P><FIELDNAME>KEY</FIELDNAME><DATATYPE>CHAR</DATATYPE><LENG>000010</LENG></DD03P>\
<DD03P><FIELDNAME>VAL</FIELDNAME><DATATYPE>INT4</DATATYPE><LENG>000010</LENG></DD03P>\
</DD03P_TABLE>";

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("parent directory")).expect("directory");
    fs::write(path, text).expect("file");
}

/// Übersetzt das Programm in ein eigenes Arbeitsverzeichnis, mit Ordner und Konfiguration daneben.
fn compile_with_folder(name: &str) -> PathBuf {
    let work = std::env::temp_dir()
        .join("abapc-create-data-tests")
        .join(name);
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).expect("work directory");
    let source = work.join("prog.abap");
    write(&source, PROGRAM);
    write(&work.join("folder").join("zt_long.dtel.xml"), ZT_LONG_DTEL);
    write(&work.join("folder").join("zt_pair.tabl.xml"), ZT_PAIR_TABL);
    write(&work.join("prog.toml"), "[ddic]\ndir = \"folder\"\n");
    let exe = work.join("prog.exe");
    let compile = Command::new(env!("CARGO_BIN_EXE_abapc"))
        .arg(&source)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("abapc starts");
    assert!(
        compile.status.success(),
        "translation failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );
    exe
}

fn run(exe: &Path) -> Output {
    Command::new(exe)
        .current_dir(exe.parent().expect("program directory"))
        .env_remove("ABAPC_DB_CONFIG")
        .env_remove("ABAPRT_TYPE_INFO")
        .output()
        .expect("program starts")
}

#[test]
fn types_only_in_the_folder_are_created_and_used_at_runtime() {
    let exe = compile_with_folder("folder_types");
    let output = run(&exe);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let expected = format!("        15\nalpha     \n{}\nend", " ".repeat(37));
    assert_eq!(stdout, expected, "stderr: {stderr}");
    assert!(!output.status.success());
    assert!(
        stderr.contains("statement not supported for data of type CHAR 37 created by CREATE DATA"),
        "{stderr}"
    );
}
