//! Konfiguration der Datenbankverbindungen (`doc/sql-spezifikation.md`, Abschnitt 9).
//!
//! Die Datei ist TOML mit `[connections.<NAME>]` und `[tables.<DDIC-NAME>]`. Pfade (SQLite-Datei, Adapterprogramm)
//! sind relativ zum Verzeichnis der Konfigurationsdatei. Namen werden ohne Unterschied der Groß- und
//! Kleinschreibung verglichen. Die Datei enthält nur Namen von Umgebungsvariablen, keine Geheimnisse.
//!
//! Optional: `[ddic]` mit `dir` (FR-030, Stufe 3b). Das ist der DDIC-Ordner für die Typinformation zur Laufzeit. Fehlt
//! der Abschnitt, gibt es keine Ordner-Quelle. Andere, unbekannte Abschnitte stören die Konfiguration nicht.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// Name der Umgebungsvariable, die die Konfigurationsdatei festlegt.
pub const CONFIG_ENV: &str = "ABAPC_DB_CONFIG";
/// Standard-Zeitlimit des externen Adapters in Millisekunden.
pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;
/// Standard-Obergrenze einer Datendatei des Datei-Adapters in Bytes (16 MiB, `max_bytes`).
pub const DEFAULT_MAX_BYTES: u64 = 16 * 1024 * 1024;

/// Art eines Adapters aus `connections.<NAME>.adapter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterKind {
    Sqlite,
    External,
    /// Datei mit festem Satzaufbau, eine Tabelle je Verbindung (`doc/sql-spezifikation.md`, Abschnitt 7.4)
    File,
    /// Nur lesbar, in Phase 1 nicht implementiert.
    Postgres,
    /// Nur lesbar, in Phase 1 nicht implementiert.
    Odata,
}

impl AdapterKind {
    /// Name wie in der Konfiguration.
    pub fn as_str(self) -> &'static str {
        match self {
            AdapterKind::Sqlite => "sqlite",
            AdapterKind::External => "extern",
            AdapterKind::File => "file",
            AdapterKind::Postgres => "postgres",
            AdapterKind::Odata => "odata",
        }
    }
}

/// Eine Verbindung mit aufgelösten Pfaden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionConfig {
    /// Name wie in der Konfiguration (für Meldungen).
    pub name: String,
    pub kind: AdapterKind,
    /// SQLite-Datei oder Datendatei des Datei-Adapters, absolut oder relativ zur Konfigurationsdatei aufgelöst.
    pub path: Option<PathBuf>,
    /// Adapterprogramm, relativ zur Konfigurationsdatei aufgelöst, wenn nicht absolut.
    pub command: Option<PathBuf>,
    pub args: Vec<String>,
    pub timeout_ms: u64,
    /// Obergrenze der Dateigröße in Bytes beim Datei-Adapter (`max_bytes`, Standard `DEFAULT_MAX_BYTES`).
    pub max_bytes: u64,
}

/// Abbildung einer DDIC-Tabelle auf das Ziel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableConfig {
    /// DDIC-Name in Großbuchstaben.
    pub ddic: String,
    /// Name der Verbindung (wie in der Konfiguration).
    pub connection: String,
    /// Tabellenname im Ziel, unverändert wie konfiguriert.
    pub target: String,
    /// DDIC-Spalte (Großbuchstaben) -> Zielspalte. Fehlende Spalten behalten ihren Namen.
    pub columns: HashMap<String, String>,
    /// Schlüssel (nur gespeichert, Phase 1 nutzt ihn nicht).
    pub key: Vec<String>,
}

impl TableConfig {
    /// Zielspaltenname für eine DDIC-Spalte (Groß-/Kleinschreibung egal).
    pub fn column(&self, ddic_column: &str) -> String {
        self.columns
            .get(&ddic_column.to_uppercase())
            .cloned()
            .unwrap_or_else(|| ddic_column.to_string())
    }
}

/// Geladene Konfiguration. Schlüssel der Maps sind Großbuchstaben.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Config {
    connections: HashMap<String, ConnectionConfig>,
    tables: HashMap<String, TableConfig>,
    /// DDIC-Ordner aus `[ddic] dir`, relativ zur Konfigurationsdatei aufgelöst. `None`, wenn der Abschnitt fehlt.
    ddic_dir: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct RawConfig {
    #[serde(default)]
    connections: BTreeMap<String, RawConnection>,
    #[serde(default)]
    tables: BTreeMap<String, RawTable>,
    #[serde(default)]
    ddic: Option<RawDdic>,
}

#[derive(Debug, Deserialize)]
struct RawDdic {
    /// DDIC-Ordner mit abapGit-XML. Fehlt der Wert, ist der Abschnitt ungültig.
    dir: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawConnection {
    adapter: String,
    path: Option<String>,
    command: Option<String>,
    #[serde(default)]
    args: Vec<String>,
    timeout_ms: Option<u64>,
    max_bytes: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct RawTable {
    connection: String,
    /// Tabellenname im Ziel. Beim Datei-Adapter optional (Standard: DDIC-Name in Kleinbuchstaben).
    target: Option<String>,
    #[serde(default)]
    columns: BTreeMap<String, String>,
    #[serde(default)]
    key: Vec<String>,
}

/// Ein Bezeichner für SQL: ASCII-Buchstabe oder `_` am Anfang, danach Buchstaben, Ziffern und `_`.
/// Anführungszeichen, Leerzeichen und Sonderzeichen sind damit ausgeschlossen.
pub fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl Config {
    /// Liest die Konfiguration aus TOML-Text. `dir` ist das Verzeichnis der Konfigurationsdatei.
    pub fn from_toml(text: &str, dir: &Path) -> Result<Config, String> {
        let raw: RawConfig =
            toml::from_str(text).map_err(|e| format!("invalid database configuration: {e}"))?;
        let ddic_dir = match raw.ddic {
            None => None,
            Some(RawDdic { dir: Some(value) }) if !value.trim().is_empty() => {
                Some(resolve_path(dir, value.trim()))
            }
            Some(_) => return Err("section [ddic] needs a dir".to_string()),
        };
        let mut config = Config {
            ddic_dir,
            ..Config::default()
        };
        for (name, conn) in raw.connections {
            let kind = match conn.adapter.as_str() {
                "sqlite" => AdapterKind::Sqlite,
                "extern" => AdapterKind::External,
                "file" => AdapterKind::File,
                "postgres" => AdapterKind::Postgres,
                "odata" => AdapterKind::Odata,
                other => return Err(format!("unknown adapter '{other}' for connection {name}")),
            };
            let path = match (kind, conn.path) {
                (AdapterKind::Sqlite | AdapterKind::File, Some(p)) => Some(resolve_path(dir, &p)),
                (AdapterKind::Sqlite | AdapterKind::File, None) => {
                    return Err(format!(
                        "connection {name} needs a path for adapter {}",
                        kind.as_str()
                    ))
                }
                _ => None,
            };
            let max_bytes = match (kind, conn.max_bytes) {
                (AdapterKind::File, Some(0)) => {
                    return Err(format!("max_bytes of connection {name} must be at least 1"))
                }
                (AdapterKind::File, Some(bytes)) => bytes,
                (_, Some(_)) => {
                    return Err(format!(
                        "max_bytes is only supported by adapter file (connection {name})"
                    ))
                }
                (_, None) => DEFAULT_MAX_BYTES,
            };
            let command = match (kind, conn.command) {
                (AdapterKind::External, Some(c)) => Some(resolve_path(dir, &c)),
                (AdapterKind::External, None) => {
                    return Err(format!(
                        "connection {name} needs a command for adapter extern"
                    ))
                }
                _ => None,
            };
            let connection = ConnectionConfig {
                name: name.clone(),
                kind,
                path,
                command,
                args: conn.args,
                timeout_ms: conn.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS),
                max_bytes,
            };
            config.connections.insert(name.to_uppercase(), connection);
        }
        for (ddic, table) in raw.tables {
            // Beim Datei-Adapter ist das Ziel optional. Der Standard ist der DDIC-Name in Kleinbuchstaben.
            let file_connection = config
                .connection(&table.connection)
                .is_some_and(|c| c.kind == AdapterKind::File);
            let target = match (table.target, file_connection) {
                (Some(target), _) => target,
                (None, true) => ddic.to_lowercase(),
                (None, false) => return Err(format!("table {ddic} needs a target")),
            };
            if !is_identifier(&target) {
                return Err(format!(
                    "invalid target table name '{target}' for table {ddic}"
                ));
            }
            let mut columns = HashMap::new();
            for (ddic_column, target_column) in table.columns {
                if !is_identifier(&target_column) {
                    return Err(format!(
                        "invalid target column name '{target_column}' for table {ddic}"
                    ));
                }
                columns.insert(ddic_column.to_uppercase(), target_column);
            }
            let entry = TableConfig {
                ddic: ddic.to_uppercase(),
                connection: table.connection,
                target,
                columns,
                key: table.key,
            };
            config.tables.insert(ddic.to_uppercase(), entry);
        }
        // Eine Datei-Verbindung bedient genau eine Tabelle (Spezifikation, Abschnitt 7.4). Sonst wäre unklar,
        // welche Datei zu welcher Tabelle gehört.
        let mut files: Vec<&ConnectionConfig> = config
            .connections
            .values()
            .filter(|c| c.kind == AdapterKind::File)
            .collect();
        files.sort_by(|a, b| a.name.cmp(&b.name));
        for connection in files {
            let mut served: Vec<&str> = config
                .tables
                .values()
                .filter(|t| t.connection.eq_ignore_ascii_case(&connection.name))
                .map(|t| t.ddic.as_str())
                .collect();
            served.sort();
            if served.len() > 1 {
                return Err(format!(
                    "file connection {} serves more than one table ({}); use one file connection per table",
                    connection.name,
                    served.join(", ")
                ));
            }
        }
        Ok(config)
    }

    /// Liest die Konfiguration aus einer Datei. Relative Pfade beziehen sich auf das Dateiverzeichnis.
    pub fn from_file(path: &Path) -> Result<Config, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read database configuration {}: {e}", path.display()))?;
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        Config::from_toml(&text, dir)
    }

    /// DDIC-Ordner aus `[ddic] dir` (absolut oder relativ zur Konfigurationsdatei). `None` ohne Abschnitt.
    pub fn ddic_dir(&self) -> Option<&Path> {
        self.ddic_dir.as_deref()
    }

    /// Verbindung nach Name (Groß-/Kleinschreibung egal).
    pub fn connection(&self, name: &str) -> Option<&ConnectionConfig> {
        self.connections.get(&name.to_uppercase())
    }

    /// Tabelle nach DDIC-Name (Groß-/Kleinschreibung egal).
    pub fn table(&self, ddic: &str) -> Option<&TableConfig> {
        self.tables.get(&ddic.to_uppercase())
    }

    /// Alle Tabellen, die über die Verbindung `connection` laufen.
    pub fn tables_of(&self, connection: &str) -> Vec<TableConfig> {
        let key = connection.to_uppercase();
        self.tables
            .values()
            .filter(|t| t.connection.to_uppercase() == key)
            .cloned()
            .collect()
    }
}

fn resolve_path(dir: &Path, text: &str) -> PathBuf {
    let path = Path::new(text);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        dir.join(path)
    }
}

/// Sucht die Konfigurationsdatei in der Reihenfolge aus Abschnitt 9:
/// 1. `ABAPC_DB_CONFIG` (gesetzt und nicht leer, dann muss die Datei existieren),
/// 2. `<Programm>.toml` neben der EXE, 3. `<Programm>.toml` im Arbeitsverzeichnis.
///
/// `None`, wenn nichts gefunden wurde.
pub fn find_config(
    env_value: Option<&str>,
    exe: Option<&Path>,
    cwd: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    if let Some(value) = env_value.filter(|v| !v.trim().is_empty()) {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Ok(Some(path));
        }
        return Err(format!(
            "database configuration file not found: {} (from {CONFIG_ENV})",
            path.display()
        ));
    }
    // Ohne Programmname gibt es keinen Dateinamen für die Suche.
    let Some(stem) = exe.and_then(|e| e.file_stem()) else {
        return Ok(None);
    };
    let file_name = format!("{}.toml", stem.to_string_lossy());
    if let Some(dir) = exe.and_then(|e| e.parent()) {
        let candidate = dir.join(&file_name);
        if candidate.is_file() {
            return Ok(Some(candidate));
        }
    }
    if let Some(dir) = cwd {
        let candidate = dir.join(&file_name);
        if candidate.is_file() {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

/// DDIC-Ordner aus der Konfiguration, mit der Suchreihenfolge aus `find_config`. Ohne Konfigurationsdatei oder ohne
/// Abschnitt `[ddic]` ist das `Ok(None)`, kein Fehler. Eine Datei, die nicht gelesen oder geprüft werden kann, ist ein
/// Fehler (der Text nennt den Grund).
pub fn load_ddic_dir_with(
    env_value: Option<&str>,
    exe: Option<&Path>,
    cwd: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    match find_config(env_value, exe, cwd)? {
        None => Ok(None),
        Some(path) => Ok(Config::from_file(&path)?.ddic_dir.clone()),
    }
}

/// DDIC-Ordner für das laufende Programm (Suchreihenfolge aus `load_default`). Liest die Umgebungsvariable
/// `ABAPC_DB_CONFIG` und die Dateien neben dem Programm und im Arbeitsverzeichnis.
pub fn load_ddic_dir() -> Result<Option<PathBuf>, String> {
    let env_value = std::env::var(CONFIG_ENV).ok();
    let exe = std::env::current_exe().ok();
    let cwd = std::env::current_dir().ok();
    load_ddic_dir_with(env_value.as_deref(), exe.as_deref(), cwd.as_deref())
}

/// Lädt die Konfiguration über die Suchreihenfolge des laufenden Programms.
pub fn load_default() -> Result<Config, String> {
    let env_value = std::env::var(CONFIG_ENV).ok();
    let exe = std::env::current_exe().ok();
    let cwd = std::env::current_dir().ok();
    match find_config(env_value.as_deref(), exe.as_deref(), cwd.as_deref())? {
        Some(path) => Config::from_file(&path),
        None => Err(format!(
            "no database configuration found: set {CONFIG_ENV} or place <program>.toml next to the program or in the working directory"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "abap-rt-config-{tag}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    const SAMPLE: &str = r#"
[connections.DEFAULT]
adapter = "sqlite"
path = "data/flug.sqlite"

[connections.EXTERN]
adapter = "extern"
command = "adapter/meinadapter.exe"
args = ["--modus", "lesen"]
timeout_ms = 1500

[connections.ARCHIV]
adapter = "postgres"
host = "db.example.internal"
password_env = "ABAPC_ARCHIV_PASSWORD"

[tables.ZFLUG]
connection = "DEFAULT"
target = "flug"
columns = { CARRID = "carrier_id", connid = "connection_id" }
key = ["CARRID", "CONNID"]
"#;

    #[test]
    fn environment_variable_wins_over_program_directory_and_working_directory() {
        let exe_dir = unique_dir("order-exe");
        let cwd_dir = unique_dir("order-cwd");
        let env_dir = unique_dir("order-env");
        let exe = exe_dir.join("flug.exe");
        std::fs::write(exe_dir.join("flug.toml"), "").unwrap();
        std::fs::write(cwd_dir.join("flug.toml"), "").unwrap();
        let env_file = env_dir.join("anders.toml");
        std::fs::write(&env_file, "").unwrap();

        let found =
            find_config(Some(env_file.to_str().unwrap()), Some(&exe), Some(&cwd_dir)).unwrap();
        assert_eq!(found, Some(env_file));
    }

    #[test]
    fn program_directory_wins_over_working_directory() {
        let exe_dir = unique_dir("pref-exe");
        let cwd_dir = unique_dir("pref-cwd");
        let exe = exe_dir.join("flug.exe");
        std::fs::write(exe_dir.join("flug.toml"), "").unwrap();
        std::fs::write(cwd_dir.join("flug.toml"), "").unwrap();

        let found = find_config(None, Some(&exe), Some(&cwd_dir)).unwrap();
        assert_eq!(found, Some(exe_dir.join("flug.toml")));
    }

    #[test]
    fn working_directory_is_used_when_program_directory_has_no_file() {
        let exe_dir = unique_dir("cwd-exe");
        let cwd_dir = unique_dir("cwd-cwd");
        let exe = exe_dir.join("flug.exe");
        std::fs::write(cwd_dir.join("flug.toml"), "").unwrap();

        let found = find_config(None, Some(&exe), Some(&cwd_dir)).unwrap();
        assert_eq!(found, Some(cwd_dir.join("flug.toml")));
    }

    #[test]
    fn nothing_found_gives_none() {
        let dir = unique_dir("none");
        let found = find_config(None, Some(&dir.join("flug.exe")), Some(&dir)).unwrap();
        assert_eq!(found, None);
    }

    #[test]
    fn empty_environment_variable_is_ignored() {
        let dir = unique_dir("empty-env");
        std::fs::write(dir.join("flug.toml"), "").unwrap();
        let found = find_config(Some("  "), Some(&dir.join("flug.exe")), Some(&dir)).unwrap();
        assert_eq!(found, Some(dir.join("flug.toml")));
    }

    #[test]
    fn missing_file_named_by_environment_variable_is_an_error() {
        let dir = unique_dir("missing-env");
        let missing = dir.join("gibt-es-nicht.toml");
        let err = find_config(Some(missing.to_str().unwrap()), None, None).unwrap_err();
        assert!(err.contains("not found"), "{err}");
        assert!(err.contains("ABAPC_DB_CONFIG"), "{err}");
    }

    #[test]
    fn relative_paths_resolve_against_configuration_directory() {
        let dir = unique_dir("relative");
        let config = Config::from_toml(SAMPLE, &dir).expect("parses");
        let default = config.connection("DEFAULT").expect("connection");
        assert_eq!(default.path, Some(dir.join("data/flug.sqlite")));
        let external = config.connection("EXTERN").expect("connection");
        assert_eq!(external.command, Some(dir.join("adapter/meinadapter.exe")));
        assert_eq!(
            external.args,
            vec!["--modus".to_string(), "lesen".to_string()]
        );
        assert_eq!(external.timeout_ms, 1500);
    }

    #[test]
    fn absolute_paths_are_kept() {
        let dir = unique_dir("absolute");
        let absolute = std::env::temp_dir().join("x.sqlite");
        let text = format!(
            "[connections.D]\nadapter = \"sqlite\"\npath = {:?}\n",
            absolute.to_str().unwrap()
        );
        let config = Config::from_toml(&text, &dir).expect("parses");
        assert_eq!(config.connection("D").unwrap().path, Some(absolute));
    }

    #[test]
    fn default_timeout_is_thirty_seconds() {
        let dir = unique_dir("timeout");
        let text = "[connections.E]\nadapter = \"extern\"\ncommand = \"a.exe\"\n";
        let config = Config::from_toml(text, &dir).expect("parses");
        assert_eq!(config.connection("E").unwrap().timeout_ms, 30_000);
    }

    #[test]
    fn table_and_connection_names_ignore_case() {
        let dir = unique_dir("case");
        let config = Config::from_toml(SAMPLE, &dir).expect("parses");
        assert!(config.table("zflug").is_some());
        assert!(config.table("ZFLUG").is_some());
        assert!(config.connection("default").is_some());
        assert_eq!(config.table("zflug").unwrap().target, "flug");
    }

    #[test]
    fn column_mapping_uses_target_name_or_keeps_unmapped_names() {
        let dir = unique_dir("columns");
        let config = Config::from_toml(SAMPLE, &dir).expect("parses");
        let table = config.table("ZFLUG").unwrap();
        assert_eq!(table.column("carrid"), "carrier_id");
        assert_eq!(table.column("CONNID"), "connection_id");
        assert_eq!(table.column("fldate"), "fldate");
        assert_eq!(table.key, vec!["CARRID".to_string(), "CONNID".to_string()]);
    }

    #[test]
    fn tables_of_lists_only_tables_of_that_connection() {
        let dir = unique_dir("tables-of");
        let text =
            format!("{SAMPLE}\n[tables.ZARCH]\nconnection = \"archiv\"\ntarget = \"arch\"\n");
        let config = Config::from_toml(&text, &dir).expect("parses");
        let names: Vec<String> = config
            .tables_of("default")
            .into_iter()
            .map(|t| t.ddic)
            .collect();
        assert_eq!(names, vec!["ZFLUG".to_string()]);
    }

    #[test]
    fn postgres_connection_is_readable_and_has_its_kind() {
        let dir = unique_dir("postgres");
        let config = Config::from_toml(SAMPLE, &dir).expect("parses");
        let archive = config.connection("ARCHIV").expect("connection");
        assert_eq!(archive.kind, AdapterKind::Postgres);
        assert_eq!(archive.kind.as_str(), "postgres");
    }

    #[test]
    fn syntax_error_is_reported_with_prefix() {
        let dir = unique_dir("syntax");
        let err = Config::from_toml("[connections.DEFAULT\nadapter = ", &dir).unwrap_err();
        assert!(err.starts_with("invalid database configuration"), "{err}");
    }

    #[test]
    fn unknown_adapter_name_is_an_error() {
        let dir = unique_dir("unknown-adapter");
        let err = Config::from_toml("[connections.X]\nadapter = \"mysql\"\n", &dir).unwrap_err();
        assert!(err.contains("unknown adapter 'mysql'"), "{err}");
    }

    #[test]
    fn sqlite_connection_without_path_is_an_error() {
        let dir = unique_dir("no-path");
        let err = Config::from_toml("[connections.X]\nadapter = \"sqlite\"\n", &dir).unwrap_err();
        assert!(err.contains("needs a path"), "{err}");
    }

    #[test]
    fn target_name_with_quotes_is_rejected() {
        let dir = unique_dir("quote");
        let text = "[tables.ZFLUG]\nconnection = \"DEFAULT\"\ntarget = \"flug\\\"; DROP\"\n";
        let err = Config::from_toml(text, &dir).unwrap_err();
        assert!(err.contains("invalid target table name"), "{err}");
    }

    #[test]
    fn target_column_with_space_is_rejected() {
        let dir = unique_dir("space");
        let text = "[tables.ZFLUG]\nconnection = \"DEFAULT\"\ntarget = \"flug\"\ncolumns = { CARRID = \"car id\" }\n";
        let err = Config::from_toml(text, &dir).unwrap_err();
        assert!(err.contains("invalid target column name"), "{err}");
    }

    #[test]
    fn identifier_rule_accepts_plain_names_only() {
        assert!(is_identifier("flug"));
        assert!(is_identifier("_x1"));
        assert!(!is_identifier(""));
        assert!(!is_identifier("1abc"));
        assert!(!is_identifier("a\"b"));
        assert!(!is_identifier("a b"));
        assert!(!is_identifier("a-b"));
    }

    #[test]
    fn file_connection_serving_two_tables_is_a_configuration_error() {
        let dir = unique_dir("file-two");
        let text = "[connections.F]\nadapter = \"file\"\npath = \"zflug.txt\"\n\
                    [tables.ZFLUG]\nconnection = \"F\"\n\
                    [tables.ZKUNDE]\nconnection = \"f\"\n";
        let err = Config::from_toml(text, &dir).unwrap_err();
        assert!(err.contains("serves more than one table"), "{err}");
        assert!(err.contains("ZFLUG, ZKUNDE"), "{err}");
    }

    #[test]
    fn file_connection_with_one_table_is_accepted_and_target_defaults_to_ddic_name() {
        let dir = unique_dir("file-one");
        let text = "[connections.F]\nadapter = \"file\"\npath = \"zflug.txt\"\n\
                    [tables.ZFLUG]\nconnection = \"F\"\n";
        let config = Config::from_toml(text, &dir).expect("parses");
        let table = config.table("ZFLUG").expect("table");
        assert_eq!(table.target, "zflug");
        assert_eq!(config.connection("F").unwrap().kind, AdapterKind::File);
    }

    #[test]
    fn file_connection_path_is_resolved_against_configuration_directory() {
        let dir = unique_dir("file-path");
        let text = "[connections.F]\nadapter = \"file\"\npath = \"daten/zflug.txt\"\n";
        let config = Config::from_toml(text, &dir).expect("parses");
        assert_eq!(
            config.connection("F").unwrap().path,
            Some(dir.join("daten/zflug.txt"))
        );
    }

    #[test]
    fn file_connection_without_path_is_an_error() {
        let dir = unique_dir("file-no-path");
        let err = Config::from_toml("[connections.F]\nadapter = \"file\"\n", &dir).unwrap_err();
        assert!(err.contains("needs a path for adapter file"), "{err}");
    }

    #[test]
    fn file_max_bytes_defaults_to_sixteen_mebibytes() {
        let dir = unique_dir("file-max-default");
        let config = Config::from_toml(
            "[connections.F]\nadapter = \"file\"\npath = \"a.txt\"\n",
            &dir,
        )
        .expect("parses");
        assert_eq!(config.connection("F").unwrap().max_bytes, 16_777_216);
    }

    #[test]
    fn file_max_bytes_can_be_overridden() {
        let dir = unique_dir("file-max-set");
        let text = "[connections.F]\nadapter = \"file\"\npath = \"a.txt\"\nmax_bytes = 4096\n";
        let config = Config::from_toml(text, &dir).expect("parses");
        assert_eq!(config.connection("F").unwrap().max_bytes, 4096);
    }

    #[test]
    fn file_max_bytes_of_zero_is_rejected() {
        let dir = unique_dir("file-max-zero");
        let text = "[connections.F]\nadapter = \"file\"\npath = \"a.txt\"\nmax_bytes = 0\n";
        let err = Config::from_toml(text, &dir).unwrap_err();
        assert!(err.contains("must be at least 1"), "{err}");
    }

    #[test]
    fn max_bytes_on_other_adapters_is_rejected() {
        let dir = unique_dir("max-other");
        let text =
            "[connections.DEFAULT]\nadapter = \"sqlite\"\npath = \"a.sqlite\"\nmax_bytes = 10\n";
        let err = Config::from_toml(text, &dir).unwrap_err();
        assert!(err.contains("only supported by adapter file"), "{err}");
    }

    #[test]
    fn ddic_section_is_optional() {
        let dir = unique_dir("ddic-absent");
        let config = Config::from_toml(SAMPLE, &dir).expect("parses");
        assert_eq!(config.ddic_dir(), None);
    }

    #[test]
    fn ddic_dir_is_resolved_against_the_configuration_directory() {
        let dir = unique_dir("ddic-relative");
        let config = Config::from_toml("[ddic]\ndir = \"ddic\"\n", &dir).expect("parses");
        assert_eq!(config.ddic_dir(), Some(dir.join("ddic").as_path()));
    }

    #[test]
    fn ddic_section_without_dir_is_an_error() {
        let dir = unique_dir("ddic-no-dir");
        let err = Config::from_toml("[ddic]\n", &dir).unwrap_err();
        assert!(err.contains("[ddic] needs a dir"), "{err}");
        let err = Config::from_toml("[ddic]\ndir = \"  \"\n", &dir).unwrap_err();
        assert!(err.contains("[ddic] needs a dir"), "{err}");
    }

    #[test]
    fn unknown_and_new_sections_do_not_break_the_sql_configuration() {
        let dir = unique_dir("ddic-unknown");
        let text = format!(
            "{SAMPLE}\n[ddic]\ndir = \"ddic\"\n\n[zukunft.abschnitt]\nwert = 1\n\n[connections.NEU]\nadapter = \"sqlite\"\npath = \"neu.sqlite\"\n"
        );
        let config = Config::from_toml(&text, &dir).expect("parses");
        assert_eq!(
            config.connection("DEFAULT").unwrap().path,
            Some(dir.join("data/flug.sqlite"))
        );
        assert!(config.table("ZFLUG").is_some());
        assert_eq!(config.ddic_dir(), Some(dir.join("ddic").as_path()));
    }

    #[test]
    fn ddic_dir_from_a_file_without_the_section_is_none_and_no_error() {
        let dir = unique_dir("ddic-lookup-none");
        std::fs::write(dir.join("flug.toml"), SAMPLE).unwrap();
        let found = load_ddic_dir_with(None, Some(&dir.join("flug.exe")), Some(&dir)).unwrap();
        assert_eq!(found, None);
    }

    #[test]
    fn ddic_dir_from_no_file_is_none_and_no_error() {
        let dir = unique_dir("ddic-lookup-nothing");
        let found = load_ddic_dir_with(None, Some(&dir.join("flug.exe")), Some(&dir)).unwrap();
        assert_eq!(found, None);
    }

    #[test]
    fn ddic_dir_is_found_next_to_the_program_and_resolved_there() {
        let dir = unique_dir("ddic-lookup-exe");
        std::fs::write(dir.join("flug.toml"), "[ddic]\ndir = \"ddic\"\n").unwrap();
        let found = load_ddic_dir_with(None, Some(&dir.join("flug.exe")), None).unwrap();
        assert_eq!(found, Some(dir.join("ddic")));
    }

    #[test]
    fn ddic_dir_from_the_environment_variable_file_is_resolved_against_its_directory() {
        let cfg_dir = unique_dir("ddic-lookup-env");
        let other = unique_dir("ddic-lookup-env-other");
        std::fs::write(cfg_dir.join("db.toml"), "[ddic]\ndir = \"ddic\"\n").unwrap();
        let env_file = cfg_dir.join("db.toml");
        let found = load_ddic_dir_with(
            Some(env_file.to_str().unwrap()),
            Some(&other.join("flug.exe")),
            Some(&other),
        )
        .unwrap();
        assert_eq!(found, Some(cfg_dir.join("ddic")));
    }

    #[test]
    fn ddic_dir_lookup_reports_a_missing_environment_file_and_an_invalid_file() {
        let dir = unique_dir("ddic-lookup-errors");
        let missing = dir.join("gibt-es-nicht.toml");
        let err = load_ddic_dir_with(Some(missing.to_str().unwrap()), None, None).unwrap_err();
        assert!(err.contains("not found"), "{err}");
        std::fs::write(dir.join("flug.toml"), "[connections.X\n").unwrap();
        let err = load_ddic_dir_with(None, Some(&dir.join("flug.exe")), None).unwrap_err();
        assert!(err.starts_with("invalid database configuration"), "{err}");
    }

    #[test]
    fn sqlite_table_without_target_is_still_an_error() {
        let dir = unique_dir("sqlite-no-target");
        let text = "[connections.DEFAULT]\nadapter = \"sqlite\"\npath = \"a.sqlite\"\n\
                    [tables.ZFLUG]\nconnection = \"DEFAULT\"\n";
        let err = Config::from_toml(text, &dir).unwrap_err();
        assert!(err.contains("needs a target"), "{err}");
    }
}
