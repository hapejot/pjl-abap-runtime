//! Prüfung der Datenbankanweisungen gegen die Konfiguration zur Übersetzungszeit (`abapc --db-config <datei>`).
//! Spezifikation: `doc/sql-spezifikation.md`, Abschnitte 8 und 9.
//!
//! Jede Anfrage des Programms wird der Tabelle und ihrer Verbindung zugeordnet. Fehlt die Tabelle in der
//! Konfiguration, fehlt eine Fähigkeit des Adapters oder ist der Adapter in dieser Version nicht
//! umgesetzt, ist das ein Übersetzungsfehler mit der Zeile der Anweisung. Eine Verbindung vom Typ `file`
//! braucht außerdem das Satzlayout aus der DDIC (`doc/sql-spezifikation.md`, Abschnitt 7.4). Eine Verbindung vom Typ
//! `extern` wird nicht geprüft: ihre Fähigkeiten kommen aus dem Adapterprozess und werden zur Laufzeit geprüft.

use crate::ast::CompileError;
use abap_rt::sql::adapter::{missing_capabilities, table_of, Capabilities};
use abap_rt::sql::config::{AdapterKind, Config};
use abap_sql_ir::SqlRequest;

/// Fähigkeiten je Adapterart für die Prüfung zur Übersetzungszeit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterCapabilities {
    /// Fähigkeiten des SQLite-Adapters (Verbindungen vom Typ `sqlite`)
    pub sqlite: Capabilities,
    /// Fähigkeiten des Datei-Adapters (Verbindungen vom Typ `file`)
    pub file: Capabilities,
}

impl AdapterCapabilities {
    /// Die Fähigkeiten, die die Laufzeit in dieser Version mitbringt.
    pub fn builtin() -> AdapterCapabilities {
        AdapterCapabilities {
            sqlite: Capabilities::sqlite(),
            file: Capabilities::file(),
        }
    }
}

/// Prüft alle Anfragen gegen die Konfiguration. `caps` sind die Fähigkeiten je Adapterart. Liefert alle Fehler
/// in der Reihenfolge der Anfragen.
pub fn check_requests(
    config: &Config,
    requests: &[SqlRequest],
    caps: &AdapterCapabilities,
) -> Vec<CompileError> {
    requests
        .iter()
        .filter_map(|request| check_request(config, request, caps).err())
        .collect()
}

/// Prüft eine Anfrage. COMMIT und ROLLBACK haben keine Tabelle und sind immer in Ordnung.
fn check_request(
    config: &Config,
    request: &SqlRequest,
    caps: &AdapterCapabilities,
) -> Result<(), CompileError> {
    let Some(table) = table_of(request) else {
        return Ok(());
    };
    let line = request.line as usize;
    let Some(table_config) = config.table(table) else {
        return Err(CompileError {
            line,
            message: format!("table {table} is not configured"),
        });
    };
    let connection = table_config.connection.as_str();
    let Some(connection_config) = config.connection(connection) else {
        return Err(CompileError {
            line,
            message: format!("connection {connection} is not configured"),
        });
    };
    match connection_config.kind {
        AdapterKind::Sqlite => check_capabilities(&caps.sqlite, request, connection, table),
        AdapterKind::File => {
            check_capabilities(&caps.file, request, connection, table)?;
            if request.layout.is_none() {
                return Err(CompileError {
                    line,
                    message: format!(
                        "file adapter: table {table} has no DDIC layout (only DDIC tables whose fields are of type C, N, D or T have one)"
                    ),
                });
            }
            Ok(())
        }
        AdapterKind::External => Ok(()),
        kind @ (AdapterKind::Postgres | AdapterKind::Odata) => Err(CompileError {
            line,
            message: format!(
                "adapter {} is not implemented in this version",
                kind.as_str()
            ),
        }),
    }
}

/// Prüft die Fähigkeiten eines Adapters für die Anfrage. Fehlt eine, ist das ein Übersetzungsfehler mit
/// Verbindung, Tabelle und Zeile.
fn check_capabilities(
    caps: &Capabilities,
    request: &SqlRequest,
    connection: &str,
    table: &str,
) -> Result<(), CompileError> {
    let missing = missing_capabilities(caps, request);
    if missing.is_empty() {
        Ok(())
    } else {
        Err(CompileError {
            line: request.line as usize,
            message: format!(
                "capability missing (connection {connection}, table {table}): {}",
                missing.join(", ")
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lower::parse_source;
    use std::path::Path;

    /// Konfiguration: ZFLUG über SQLite, ZPG über PostgreSQL, ZEXT über einen Adapterprozess, ZODATA über OData.
    const CONFIG: &str = "[connections.DEFAULT]\n\
        adapter = \"sqlite\"\n\
        path = \"flug.sqlite\"\n\
        [connections.PG]\n\
        adapter = \"postgres\"\n\
        [connections.EXT]\n\
        adapter = \"extern\"\n\
        command = \"adapter.exe\"\n\
        [connections.WEB]\n\
        adapter = \"odata\"\n\
        [tables.ZFLUG]\n\
        connection = \"DEFAULT\"\n\
        target = \"flug\"\n\
        [tables.ZPG]\n\
        connection = \"PG\"\n\
        target = \"pg\"\n\
        [tables.ZEXT]\n\
        connection = \"EXT\"\n\
        target = \"ext\"\n\
        [tables.ZODATA]\n\
        connection = \"WEB\"\n\
        target = \"odata\"\n";

    fn config() -> Config {
        Config::from_toml(CONFIG, Path::new(".")).expect("configuration parses")
    }

    /// Anfragen eines Programms mit den Tabellen ZFLUG, ZPG, ZEXT und ZODATA (gleiche Spalten).
    fn requests(body: &str) -> Vec<SqlRequest> {
        let table = |name: &str| {
            format!(
                "TYPES: BEGIN OF {name},\n  carrid TYPE c LENGTH 3,\n  connid TYPE n LENGTH 4,\n  seatsmax TYPE i,\nEND OF {name}.\n\
                 DATA ls_{name} TYPE {name}.\n"
            )
        };
        let src = format!(
            "{}{}{}{}START-OF-SELECTION.\n{body}\n",
            table("zflug"),
            table("zpg"),
            table("zext"),
            table("zodata")
        );
        parse_source(&src)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .sql_requests
    }

    fn messages(errors: &[CompileError]) -> Vec<String> {
        errors.iter().map(|e| e.to_string()).collect()
    }

    fn sqlite() -> AdapterCapabilities {
        AdapterCapabilities::builtin()
    }

    /// Eingebaute Fähigkeiten, nur die SQLite-Fähigkeiten durch `sqlite` ersetzt.
    fn with_sqlite(sqlite: Capabilities) -> AdapterCapabilities {
        AdapterCapabilities {
            sqlite,
            ..AdapterCapabilities::builtin()
        }
    }

    #[test]
    fn sqlite_statements_with_all_capabilities_pass() {
        let errors = check_requests(
            &config(),
            &requests(
                "SELECT * FROM zflug INTO TABLE @DATA(lt) WHERE carrid = 'LH'.\n\
                 INSERT INTO zflug VALUES ls_zflug.\n\
                 DELETE FROM zflug WHERE connid = '0400'.\n\
                 COMMIT WORK.",
            ),
            &sqlite(),
        );
        assert!(errors.is_empty(), "{:?}", messages(&errors));
    }

    #[test]
    fn missing_sqlite_capability_is_reported_with_connection_table_and_line() {
        let caps = Capabilities {
            update_by_set: false,
            ..Capabilities::sqlite()
        };
        let errors = check_requests(
            &config(),
            &requests("UPDATE zflug SET seatsmax = 3 WHERE carrid = 'LH'."),
            &with_sqlite(caps),
        );
        assert_eq!(
            messages(&errors),
            vec!["Line 26: capability missing (connection DEFAULT, table ZFLUG): update_by_set"]
        );
    }

    #[test]
    fn table_missing_from_configuration_is_reported_with_line() {
        // Die Tabelle ist im Programm bekannt (DDIC), fehlt aber in der Konfiguration.
        let src = "TYPES: BEGIN OF zfehlt,\n  carrid TYPE c LENGTH 3,\nEND OF zfehlt.\n\
                   DATA ls_zfehlt TYPE zfehlt.\n\
                   START-OF-SELECTION.\n\
                   SELECT SINGLE * FROM zfehlt INTO ls_zfehlt.\n";
        let program = parse_source(src).unwrap_or_else(|e| panic!("{e:?}"));
        let errors = check_requests(&config(), &program.sql_requests, &sqlite());
        assert_eq!(
            messages(&errors),
            vec!["Line 6: table ZFEHLT is not configured"]
        );
    }

    #[test]
    fn postgres_connection_is_not_implemented_in_this_version() {
        let errors = check_requests(
            &config(),
            &requests("SELECT SINGLE * FROM zpg INTO ls_zpg."),
            &sqlite(),
        );
        assert_eq!(
            messages(&errors),
            vec!["Line 26: adapter postgres is not implemented in this version"]
        );
    }

    #[test]
    fn odata_connection_is_not_implemented_in_this_version() {
        let errors = check_requests(
            &config(),
            &requests("DELETE FROM zodata WHERE connid = '0400'."),
            &sqlite(),
        );
        assert_eq!(
            messages(&errors),
            vec!["Line 26: adapter odata is not implemented in this version"]
        );
    }

    #[test]
    fn external_adapter_is_not_checked_at_translation_time() {
        let caps = Capabilities::default();
        let errors = check_requests(
            &config(),
            &requests("UPDATE zext SET seatsmax = 3 WHERE carrid = 'LH'."),
            &with_sqlite(caps),
        );
        assert!(errors.is_empty(), "{:?}", messages(&errors));
    }

    #[test]
    fn errors_of_several_statements_are_all_returned_in_request_order() {
        let caps = Capabilities {
            delete_by_set: false,
            ..Capabilities::sqlite()
        };
        let errors = check_requests(
            &config(),
            &requests(
                "DELETE FROM zflug WHERE connid = '0400'.\n\
                 DELETE FROM zpg WHERE connid = '0400'.",
            ),
            &with_sqlite(caps),
        );
        assert_eq!(
            messages(&errors),
            vec![
                "Line 26: capability missing (connection DEFAULT, table ZFLUG): delete_by_set",
                "Line 27: adapter postgres is not implemented in this version",
            ]
        );
    }

    /// Konfiguration mit einer Datei-Verbindung für die DDIC-Tabelle ZFILE.
    fn file_config() -> Config {
        Config::from_toml(
            "[connections.F]\nadapter = \"file\"\npath = \"zfile.txt\"\n[tables.ZFILE]\nconnection = \"F\"\n",
            Path::new("."),
        )
        .expect("configuration parses")
    }

    /// DDIC-Tabelle ZFILE mit C, N und D; Schlüssel CARRID und CONNID.
    fn file_ddic() -> crate::ddic::Ddic {
        use crate::ddic::DdicType;
        crate::ddic::Ddic {
            structs: vec![(
                "zfile".into(),
                vec![
                    ("carrid".into(), DdicType::Char(3)),
                    ("connid".into(), DdicType::Numc(4)),
                    ("fldate".into(), DdicType::Date),
                ],
            )],
            keys: vec![("zfile".into(), vec!["carrid".into(), "connid".into()])],
            elements: vec![],
            conversions: vec![],
            table_types: vec![],
            skipped: vec![],
            functions: vec![],
        }
    }

    /// Anfragen auf ZFILE. Die Tabelle kommt aus der DDIC (`file_ddic`), damit das Layout entsteht.
    fn file_requests(body: &str) -> Vec<SqlRequest> {
        let src = format!("DATA ls_zfile TYPE zfile.\nSTART-OF-SELECTION.\n{body}\n");
        crate::lower::parse_source_with(&src, &file_ddic())
            .unwrap_or_else(|e| panic!("{e:?}"))
            .sql_requests
    }

    #[test]
    fn file_statements_with_ddic_layout_and_allowed_operations_pass() {
        let errors = check_requests(
            &file_config(),
            &file_requests(
                "SELECT SINGLE * FROM zfile INTO ls_zfile WHERE carrid = 'LH'.\n\
                 INSERT INTO zfile VALUES ls_zfile.\n\
                 COMMIT WORK.",
            ),
            &sqlite(),
        );
        assert!(errors.is_empty(), "{:?}", messages(&errors));
    }

    #[test]
    fn file_table_update_is_a_capability_error_with_line() {
        let errors = check_requests(
            &file_config(),
            &file_requests("UPDATE zfile SET fldate = '20261201' WHERE carrid = 'LH'."),
            &sqlite(),
        );
        assert_eq!(
            messages(&errors),
            vec!["Line 3: capability missing (connection F, table ZFILE): update_by_set"]
        );
    }

    #[test]
    fn file_table_delete_by_key_is_a_capability_error() {
        let errors = check_requests(
            &file_config(),
            &file_requests("DELETE FROM zfile WHERE carrid = 'LH'."),
            &sqlite(),
        );
        assert_eq!(
            messages(&errors),
            vec!["Line 3: capability missing (connection F, table ZFILE): delete_by_set"]
        );
    }

    #[test]
    fn file_table_like_is_a_capability_error() {
        let errors = check_requests(
            &file_config(),
            &file_requests("SELECT * FROM zfile INTO TABLE @DATA(lt) WHERE carrid LIKE 'L%'."),
            &sqlite(),
        );
        assert_eq!(
            messages(&errors),
            vec!["Line 3: capability missing (connection F, table ZFILE): like"]
        );
    }

    #[test]
    fn file_table_without_ddic_layout_is_reported_with_line() {
        // Die Tabelle steht nur per TYPES im Programm, also ohne DDIC-Layout.
        let src = "TYPES: BEGIN OF zfile,\n  carrid TYPE c LENGTH 3,\nEND OF zfile.\n\
                   DATA ls_zfile TYPE zfile.\nSTART-OF-SELECTION.\n\
                   SELECT SINGLE * FROM zfile INTO ls_zfile WHERE carrid = 'LH'.\n";
        let program = parse_source(src).unwrap_or_else(|e| panic!("{e:?}"));
        let errors = check_requests(&file_config(), &program.sql_requests, &sqlite());
        assert_eq!(
            messages(&errors),
            vec!["Line 6: file adapter: table ZFILE has no DDIC layout (only DDIC tables whose fields are of type C, N, D or T have one)"]
        );
    }

    #[test]
    fn file_table_with_int_field_has_no_layout_and_is_reported() {
        // INT4 ist bekannt (kein Lowering-Fehler), aber Datei-Adapter unterstützen nur C, N, D, T in Stufe 1.
        use crate::ddic::DdicType;
        let mut ddic = file_ddic();
        ddic.structs[0].1.push(("seatsmax".into(), DdicType::Int));
        let src = "DATA ls_zfile TYPE zfile.\nSTART-OF-SELECTION.\n\
                   SELECT SINGLE * FROM zfile INTO ls_zfile WHERE carrid = 'LH'.\n";
        let program =
            crate::lower::parse_source_with(src, &ddic).unwrap_or_else(|e| panic!("{e:?}"));
        let errors = check_requests(&file_config(), &program.sql_requests, &sqlite());
        assert_eq!(
            messages(&errors),
            vec!["Line 3: file adapter: table ZFILE has no DDIC layout (only DDIC tables whose fields are of type C, N, D or T have one)"]
        );
    }

    #[test]
    fn file_table_with_packed_field_has_no_layout_and_is_reported() {
        // DEC hat im Katalog eine Breite in Stellen, der Datei-Adapter nimmt ihn aber nicht (nur C, N, D, T).
        use crate::ddic::DdicType;
        let mut ddic = file_ddic();
        ddic.structs[0].1.push((
            "preis".into(),
            DdicType::Packed {
                bytes: 6,
                digits: 11,
                scale: 2,
            },
        ));
        let src = "DATA ls_zfile TYPE zfile.\nSTART-OF-SELECTION.\n\
                   SELECT SINGLE * FROM zfile INTO ls_zfile WHERE carrid = 'LH'.\n";
        let program =
            crate::lower::parse_source_with(src, &ddic).unwrap_or_else(|e| panic!("{e:?}"));
        let errors = check_requests(&file_config(), &program.sql_requests, &sqlite());
        assert_eq!(
            messages(&errors),
            vec!["Line 3: file adapter: table ZFILE has no DDIC layout (only DDIC tables whose fields are of type C, N, D or T have one)"]
        );
    }
}
