//! Integrationstest für `CREATE DATA` mit Typen, die nur im DDIC-Ordner zur Laufzeit stehen (FR-032). Der Ordner kommt
//! aus dem Abschnitt `[ddic]` der Konfiguration `<Programm>.toml` neben dem Programm. Der Akzeptanz-Runner legt keine
//! solche Datei an, deshalb dieser eigene Test.
//!
//! Erwartete Werte (eigene Vorgabe, FR-032):
//! - Struktur ZT_PAIR (KEY CHAR 10, VAL INT4) nur im Ordner: Komponenten über Name und Position, Zuweisung und Rechnung
//!   laufen über die Zweige der Typen `c` 10 und `i`, die das Programm kennt (Stufe 1).
//! - ZT_LONG (CHAR 37), ZT_NUMC (NUMC 6) und ZT_AMOUNT (DEC 9,3) nur im Ordner, kein Typ gleichen Aufbaus im Programm:
//!   Zuweisung, Vergleich und Rechnung über die Umwandlungsregeln der Laufzeit (Stufe 2, D10 bis D13 in
//!   `doc/sprache.md`). Text, der keine Zahl ist, an DEC: Laufzeitfehler.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const STRUCTURE_PROGRAM: &str = "REPORT zt.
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
";

const CONVERSION_PROGRAM: &str = "REPORT zt.
DATA dref TYPE REF TO data.
DATA text TYPE string.
DATA num TYPE i.
FIELD-SYMBOLS <c>.
FIELD-SYMBOLS <n>.
FIELD-SYMBOLS <p>.
START-OF-SELECTION.
  CREATE DATA dref TYPE ('ZT_LONG').
  ASSIGN dref->* TO <c>.
  <c> = 'hello'.
  WRITE <c>.
  WRITE / '|'.
  text = <c>.
  WRITE / text.
  IF <c> = 'hello'.
    WRITE / 'equal'.
  ENDIF.
  <c> = 42.
  WRITE / <c>.
  num = <c> + 1.
  WRITE / num.
  CREATE DATA dref TYPE ('ZT_NUMC').
  ASSIGN dref->* TO <n>.
  <n> = 42.
  WRITE / <n>.
  <n> = <n> + 8.
  WRITE / <n>.
  <n> = 'a1b2'.
  WRITE / <n>.
  CREATE DATA dref TYPE ('ZT_AMOUNT').
  ASSIGN dref->* TO <p>.
  <p> = '12.3456'.
  WRITE / <p>.
  <p> = <p> * 2.
  WRITE / <p>.
  IF <p> > 20.
    WRITE / 'big'.
  ENDIF.
  CLEAR <p>.
  WRITE / <p>.
  <p> = 'abc'.
  WRITE / 'not reached'.
";

const ZT_LONG_DTEL: &str =
    "<DD04V><ROLLNAME>ZT_LONG</ROLLNAME><DATATYPE>CHAR</DATATYPE><LENG>000037</LENG></DD04V>";

const ZT_NUMC_DTEL: &str =
    "<DD04V><ROLLNAME>ZT_NUMC</ROLLNAME><DATATYPE>NUMC</DATATYPE><LENG>000006</LENG></DD04V>";

const ZT_AMOUNT_DTEL: &str = "<DD04V><ROLLNAME>ZT_AMOUNT</ROLLNAME><DATATYPE>DEC</DATATYPE>\
<LENG>000009</LENG><DECIMALS>000003</DECIMALS></DD04V>";

const ZT_PAIR_TABL: &str = "<DD02V><TABNAME>ZT_PAIR</TABNAME></DD02V><DD03P_TABLE>\
<DD03P><FIELDNAME>KEY</FIELDNAME><DATATYPE>CHAR</DATATYPE><LENG>000010</LENG></DD03P>\
<DD03P><FIELDNAME>VAL</FIELDNAME><DATATYPE>INT4</DATATYPE><LENG>000010</LENG></DD03P>\
</DD03P_TABLE>";

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("parent directory")).expect("directory");
    fs::write(path, text).expect("file");
}

/// Übersetzt das Programm in ein eigenes Arbeitsverzeichnis, mit Ordner und Konfiguration daneben.
fn compile_with_folder(name: &str, program: &str) -> PathBuf {
    let work = std::env::temp_dir()
        .join("abapc-create-data-tests")
        .join(name);
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).expect("work directory");
    let source = work.join("prog.abap");
    write(&source, program);
    let folder = work.join("folder");
    write(&folder.join("zt_long.dtel.xml"), ZT_LONG_DTEL);
    write(&folder.join("zt_numc.dtel.xml"), ZT_NUMC_DTEL);
    write(&folder.join("zt_amount.dtel.xml"), ZT_AMOUNT_DTEL);
    write(&folder.join("zt_pair.tabl.xml"), ZT_PAIR_TABL);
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
    let exe = compile_with_folder("folder_types", STRUCTURE_PROGRAM);
    let output = run(&exe);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let expected = format!("        15\nalpha     \n{}\nend\n", " ".repeat(37));
    assert_eq!(stdout, expected, "stderr: {stderr}");
    assert!(output.status.success(), "stderr: {stderr}");
}

#[test]
fn types_without_counterpart_convert_by_the_runtime_rules() {
    let exe = compile_with_folder("conversions", CONVERSION_PROGRAM);
    let output = run(&exe);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let expected = [
        format!("hello{}", " ".repeat(32)),
        "|".to_string(),
        "hello".to_string(),
        "equal".to_string(),
        format!("{}42 ", " ".repeat(34)),
        "        43".to_string(),
        "000042".to_string(),
        "000050".to_string(),
        "000012".to_string(),
        "12.346".to_string(),
        "24.692".to_string(),
        "big".to_string(),
        "0.000".to_string(),
    ]
    .join("\n");
    assert_eq!(stdout, expected, "stderr: {stderr}");
    assert!(!output.status.success());
    assert!(
        stderr.contains("'abc' cannot be interpreted as a number"),
        "{stderr}"
    );
}
