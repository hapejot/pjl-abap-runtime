//! Akzeptanztests: jedes Verzeichnis unter `tests/acceptance/` ist ein Fall.
//!
//! - `prog.abap`: ABAP-Quelltext
//! - `expected.txt`: erwartete stdout-Ausgabe des übersetzten Programms (exakt)
//! - `expected_error.txt`: Teil der Fehlermeldung, wenn die Übersetzung scheitern muss
//! - `input.keys` und `expected_screen.txt`: Dynpro-Fälle. Eingabeskript und Gitterabzüge der Headless-Laufzeit
//! - `db.sql`: Datenbank-Fall. Die Datenbank wird vor der Übersetzung angelegt und mit `--db-config` geprüft
//! - `db-config.toml`: Konfiguration, die `abapc` mit `--db-config` prüft (ohne `db.sql`)
//! - `data/` und `db-config.toml` mit `adapter = "file"`: Datei-Fall (FR-022). `data/` enthält die Ausgangsdatei(en)
//!   der Verbindung. Beides wird je Lauf in das Arbeitsverzeichnis des Falls kopiert, der Lauf schreibt nie in den Fallordner.
//! - `ddic/`: DDIC-Fall. Verzeichnis mit abapGit-XML (`*.doma.xml`, `*.dtel.xml`, `*.tabl.xml`, `*.ttyp.xml`), geht an `abapc --ddic`
//! - `src/`: Klassen-Fall (FR-008). Verzeichnis mit abapGit-Quellen (`*.clas.abap`, `*.intf.abap`), geht an `abapc --src`
//! - `sources/`: Mehrquellen-Fall (FR-009). Jedes Unterverzeichnis ist eine Quelle für DDIC und Klassen, geht an `abapc --source`
//! - `zu-pruefen.txt`: Erwartung, die gegen den ABAP-Standard noch nicht belegt ist (nur Hinweis im Bericht)

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tracing::info;
use tracing::trace;
use tracing::warn;

/// Platzhalter im Quelltext für den Namen der RFC-Destination (FR-023). Der Name kommt aus der Umgebungsvariable,
/// damit er nicht im Repo steht.
const RFC_DESTINATION_PLACEHOLDER: &str = "@ABAPC_RFC_DESTINATION@";
const RFC_DESTINATION_ENV: &str = "ABAPC_RFC_DESTINATION";

/// Quelltext des Falls. Enthält er den Platzhalter der Destination, liegt im Arbeitsverzeichnis eine Kopie mit dem
/// Namen aus der Umgebungsvariable; sonst wird `prog.abap` direkt benutzt.
fn prepare_program(dir: &Path, name: &str, work: &Path) -> Result<PathBuf, String> {
    let source = dir.join("prog.abap");
    let text = fs::read_to_string(&source).map_err(|e| format!("prog.abap: {e}"))?;
    if !text.contains(RFC_DESTINATION_PLACEHOLDER) {
        return Ok(source);
    }
    let destination =
        env::var(RFC_DESTINATION_ENV).map_err(|_| format!("{RFC_DESTINATION_ENV} is not set"))?;
    let copy = work.join(format!("{name}.abap"));
    fs::write(
        &copy,
        text.replace(RFC_DESTINATION_PLACEHOLDER, &destination),
    )
    .map_err(|e| format!("cannot write {}: {e}", copy.display()))?;
    Ok(copy)
}

/// Liest `requires.txt` im Fallverzeichnis: Zeilen `feature <name>` und `env <NAME>`. Fehlt etwas, wird der Fall
/// übersprungen (mit Grund). Ohne SAP-System laufen die RFC-Fälle deshalb nicht.
fn skip_reason(dir: &Path) -> Option<String> {
    let text = fs::read_to_string(dir.join("requires.txt")).ok()?;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let mut parts = line.split_whitespace();
        match (parts.next(), parts.next()) {
            (Some("feature"), Some("rfc")) if !cfg!(feature = "rfc") => {
                return Some("needs the feature rfc".to_string())
            }
            (Some("env"), Some(var)) if env::var(var).is_err() => {
                return Some(format!("environment variable {var} is not set"))
            }
            _ => {}
        }
    }
    None
}

fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/acceptance")
}

/// Richtet die Datenbank eines Falls ein: `db.sql` wird in `<name>.sqlite` im Arbeitsverzeichnis ausgeführt
/// (vorher gelöscht). Danach steht `<name>_db.toml` mit dem absoluten Pfad, und jede Tabelle aus
/// `CREATE TABLE` bekommt einen Eintrag mit dem Namen in Kleinbuchstaben als Ziel. Liefert den Pfad der Konfiguration.
fn prepare_database(dir: &Path, name: &str, work: &Path) -> Result<PathBuf, String> {
    let script = fs::read_to_string(dir.join("db.sql")).map_err(|e| format!("db.sql: {e}"))?;
    let sqlite = work.join(format!("{name}.sqlite"));
    let _ = fs::remove_file(&sqlite);
    {
        let conn = rusqlite::Connection::open(&sqlite).map_err(|e| format!("sqlite: {e}"))?;
        conn.execute_batch(&script)
            .map_err(|e| format!("db.sql could not be executed: {e}"))?;
    }
    // Literal-Zeichenkette in TOML: keine Escapes, daher auch für Windows-Pfade geeignet
    let mut config = format!(
        "[connections.DEFAULT]\nadapter = \"sqlite\"\npath = '{}'\n",
        sqlite.display()
    );
    let create =
        regex::Regex::new(r"(?i)create\s+table\s+([a-z_][a-z0-9_]*)").map_err(|e| e.to_string())?;
    // Der Schlüssel einer Tabelle ist ihr `PRIMARY KEY` (entspricht dem DDIC-Schlüssel, für MODIFY und FROM wa)
    let primary =
        regex::Regex::new(r"(?i)primary\s+key\s*\(([^)]*)\)").map_err(|e| e.to_string())?;
    for caps in create.captures_iter(&script) {
        let whole = caps.get(0).expect("whole match");
        let end = script[whole.end()..]
            .find(';')
            .map_or(script.len(), |i| whole.end() + i);
        let statement = &script[whole.start()..end];
        let key: Vec<String> = primary
            .captures(statement)
            .map(|k| {
                k[1].split(',')
                    .map(|column| format!("\"{}\"", column.trim().to_uppercase()))
                    .collect()
            })
            .unwrap_or_default();
        config.push_str(&format!(
            "[tables.{}]\nconnection = \"DEFAULT\"\ntarget = \"{}\"\nkey = [{}]\n",
            caps[1].to_uppercase(),
            caps[1].to_lowercase(),
            key.join(", ")
        ));
    }
    let path = work.join(format!("{name}_db.toml"));
    fs::write(&path, config).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Richtet einen Datei-Fall ein (`data/` mit den Dateien der Verbindung, `db-config.toml` mit `adapter = "file"`).
/// Beides wird in ein Arbeitsverzeichnis des Falls kopiert, bei jedem Lauf neu. So schreibt der Lauf nie in den
/// Fallordner. Der Pfad der Datei in der Konfiguration ist relativ zur Konfiguration, daher `data/...`.
/// Liefert den Pfad der kopierten Konfiguration.
fn prepare_file_data(dir: &Path, name: &str, work: &Path) -> Result<PathBuf, String> {
    let case_work = work.join(format!("{name}_files"));
    let _ = fs::remove_dir_all(&case_work);
    let data_work = case_work.join("data");
    fs::create_dir_all(&data_work).map_err(|e| format!("{}: {e}", data_work.display()))?;
    let entries = fs::read_dir(dir.join("data")).map_err(|e| format!("data: {e}"))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("data: {e}"))?;
        if entry.path().is_file() {
            let target = data_work.join(entry.file_name());
            fs::copy(entry.path(), &target).map_err(|e| format!("{}: {e}", target.display()))?;
        }
    }
    let config = case_work.join("db-config.toml");
    fs::copy(dir.join("db-config.toml"), &config).map_err(|e| format!("db-config.toml: {e}"))?;
    Ok(config)
}

/// Übersetzt und startet einen Fall. `abapc` ist die Übersetzer-Programmdatei, die den Fall übersetzt.
fn run_case(dir: &Path, work: &Path, abapc: &Path, runtime: &Path) -> Result<(), String> {
    let name = dir.file_name().unwrap().to_string_lossy().to_string();
    let exe = work.join(format!("{name}.exe"));
    let ll = work.join(format!("{name}.ll"));
    let _ = fs::remove_file(&exe);

    // Datenbank-Fall: `db.sql` wird vor der Übersetzung ausgeführt, die Konfiguration geht an `abapc`
    // (`--db-config`) und an den Lauf (`ABAPC_DB_CONFIG`). Datei-Fall: `data/` und `db-config.toml` werden in das
    // Arbeitsverzeichnis kopiert und dort benutzt. Ohne beides prüft `abapc` die Datei `db-config.toml` des
    // Falls, falls sie existiert (z. B. für eine Verbindung, die nicht umgesetzt ist).
    let config = if dir.join("db.sql").exists() {
        Some(prepare_database(dir, &name, work)?)
    } else if dir.join("data").is_dir() {
        Some(prepare_file_data(dir, &name, work)?)
    } else {
        None
    };
    let check_config = match &config {
        Some(path) => Some(path.clone()),
        None => Some(dir.join("db-config.toml")).filter(|p| p.exists()),
    };
    trace!("abapc: {}", abapc.display());
    let mut compile_command = Command::new(abapc);
    compile_command
        .arg(prepare_program(dir, &name, work)?)
        .arg("-o")
        .arg(&exe)
        .arg("--emit-ir")
        .arg(&ll)
        .arg("--runtime")
        .arg(runtime);
    // DDIC-Fall: `ddic/` enthält abapGit-XML (DOMA, DTEL, TABL) als synthetische Testdaten
    if dir.join("ddic").is_dir() {
        compile_command.arg("--ddic").arg(dir.join("ddic"));
    }
    // Klassen-Fall: `src/` enthält abapGit-Quellen (`*.clas.abap`, `*.intf.abap`), geht an `abapc --src` (FR-008)
    if dir.join("src").is_dir() {
        compile_command.arg("--src").arg(dir.join("src"));
    }
    // Mehrquellen-Fall (FR-009): jedes Unterverzeichnis von `sources/` geht als `--source` an abapc (sortiert)
    if dir.join("sources").is_dir() {
        let mut subs: Vec<PathBuf> = fs::read_dir(dir.join("sources"))
            .map_err(|e| format!("sources: {e}"))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        subs.sort();
        for sub in subs {
            compile_command.arg("--source").arg(sub);
        }
    }
    if let Some(path) = &check_config {
        compile_command.arg("--db-config").arg(path);
    }
    let compile = compile_command
        .output()
        .map_err(|e| format!("abapc could not be started: {e}"))?;
    let stderr = String::from_utf8_lossy(&compile.stderr).to_string();

    if let Ok(expected_err) = fs::read_to_string(dir.join("expected_error.txt")) {
        if compile.status.success() {
            return Err("translation should have failed".into());
        }
        if !stderr.contains(expected_err.trim()) {
            return Err(format!("error message does not match: {stderr}"));
        }
        return Ok(());
    }

    if !compile.status.success() {
        return Err(format!("translation failed: {stderr}"));
    }

    // Dynpro-Fall: Eingabeskript und Gitterabzüge über die Headless-Schiene der Laufzeit (Spec 9.2, 9.3a)
    let script = dir.join("input.keys");
    let has_screen = script.exists();
    let screen_out = work.join(format!("{name}.screen.txt"));
    let _ = fs::remove_file(&screen_out);
    // Ohne `db.sql` gibt es keine Konfiguration für den Lauf; eine alte `<name>.toml` im Arbeitsverzeichnis wird entfernt.
    let _ = fs::remove_file(work.join(format!("{name}.toml")));
    let mut program = Command::new(&exe);
    program.current_dir(work);
    match &config {
        Some(path) => {
            program.env("ABAPC_DB_CONFIG", path);
        }
        None => {
            program.env_remove("ABAPC_DB_CONFIG");
        }
    }
    if has_screen {
        program
            .env("ABAPRT_SCREEN_SCRIPT", &script)
            .env("ABAPRT_SCREEN_OUT", &screen_out);
    }
    let run = program
        .output()
        .map_err(|e| format!("program could not be started: {e}"))?;

    // Erwarteter Laufzeitfehler: Programm muss fehlschlagen, stderr muss den Text enthalten
    if let Ok(expected_rt) = fs::read_to_string(dir.join("expected_runtime_error.txt")) {
        let err_out = String::from_utf8_lossy(&run.stderr).to_string();
        if run.status.success() {
            return Err("runtime error expected, but program ran successfully".into());
        }
        if !err_out.contains(expected_rt.trim()) {
            return Err(format!("runtime error does not match: {err_out}"));
        }
        return Ok(());
    }

    if !run.status.success() {
        return Err(format!("program ended with error: {:?}", run.status));
    }
    let actual = String::from_utf8_lossy(&run.stdout).to_string();
    let expected = fs::read_to_string(dir.join("expected.txt"))
        .map_err(|e| format!("expected.txt missing: {e}"))?;
    if actual != expected {
        return Err(format!(
            "Output differs\n  expected: {expected:?}\n  actual: {actual:?}"
        ));
    }
    if has_screen {
        let actual_screen = fs::read_to_string(&screen_out)
            .map_err(|e| format!("screen snapshots missing: {e}"))?;
        let expected_screen = fs::read_to_string(dir.join("expected_screen.txt"))
            .map_err(|e| format!("expected_screen.txt missing: {e}"))?;
        if actual_screen != expected_screen {
            return Err(format!(
                "Screen snapshots differ\n  expected: {expected_screen:?}\n  actual: {actual_screen:?}"
            ));
        }
    }
    Ok(())
}

/// Liest `zu-pruefen.txt` im Fallverzeichnis: Fälle, deren Erwartung gegen den ABAP-Standard
/// noch nicht belegt ist. Der Fall läuft trotzdem wie gewohnt; der Hinweis erscheint nur im Bericht.
fn zu_pruefen_hinweis(dir: &Path) -> Option<String> {
    let text = fs::read_to_string(dir.join("zu-pruefen.txt")).ok()?;
    let erste_zeile = text.lines().next().unwrap_or_default().trim().to_string();
    Some(erste_zeile)
}

/// Führt die Fälle aus, deren Verzeichnisname zum Muster passt. `abapc` ist das Übersetzer-Programm, das jeden Fall
/// übersetzt: `abapc test` übergibt seine eigene Programmdatei, der Test `tests/acceptance.rs` die von Cargo gebaute
/// Binary (`CARGO_BIN_EXE_abapc`). Die Programmdatei des Testprozesses selbst ist dafür nicht geeignet. `runtime` ist
/// die Laufzeit-Staticlib, die zu den Features des Übersetzers passt (`--runtime`).
pub fn acceptance(pattern: glob::Pattern, abapc: &Path, runtime: &Path) {
    let work = std::env::temp_dir().join("abapc-acceptance");
    fs::create_dir_all(&work).unwrap();
    info!("Acceptance tests starting");
    let mut dirs: Vec<PathBuf> = fs::read_dir(cases_dir())
        .expect("tests/acceptance missing")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("prog.abap").exists())
        .filter(|p| pattern.matches_path(p))
        .collect();
    dirs.sort();
    assert!(!dirs.is_empty(), "no test cases found");

    let mut failures = Vec::new();
    let mut skipped = Vec::new();
    let mut idx = 0;
    for dir in &dirs {
        idx += 1;
        if let Some(reason) = skip_reason(dir) {
            info!(
                "{idx:3}/{:3} {:60} Skipped: {reason}",
                dirs.len(),
                dir.file_name().unwrap().to_string_lossy()
            );
            skipped.push(dir.clone());
            continue;
        }
        if let Some(hinweis) = zu_pruefen_hinweis(dir) {
            info!(
                "{idx:3}/{:3} {:60} {hinweis}",
                dirs.len(),
                dir.file_name().unwrap().to_string_lossy()
            );
        }
        if let Err(msg) = run_case(dir, &work, abapc, runtime) {
            warn!(
                "{idx:3}/{:3} {:60} {msg}",
                dirs.len(),
                dir.file_name().unwrap().to_string_lossy()
            );
            failures.push(format!(
                "{}: {msg}",
                dir.file_name().unwrap().to_string_lossy()
            ));
        } else {
            info!(
                "{idx:3}/{:3} {:60} OK",
                dirs.len(),
                dir.file_name().unwrap().to_string_lossy()
            );
        }
    }
    let ran = dirs.len() - skipped.len();
    let passed = ran - failures.len();
    info!(
        "{passed}/{ran} acceptance tests passed, {} skipped",
        skipped.len()
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
