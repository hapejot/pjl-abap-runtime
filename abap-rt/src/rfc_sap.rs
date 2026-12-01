//! Entfernter Funktionsaufruf über den SAP-NW-RFC-Wrapper (FR-023, Stufe 1). Nur mit Feature `rfc`.
//!
//! `abap_rt_rfc_call` verbindet sich je Destination einmal (Verbindungen liegen je Thread im Cache), setzt die
//! Parameter, ruft den Baustein auf und liest die Rückgabeparameter in den ABAP-Speicher zurück. Fehler gehen über
//! `outcome` aus `rfc.rs` auf SY-SUBRC oder auf einen Laufzeitfehler (Exit-Code 1).

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{self, Write};

use librfc_rust::{Connection, Function, RfcError, Value};

use crate::function::DynException;
use crate::rfc::{
    outcome, read_chars, trace_line, write_chars, Failure, Outcome, RemoteArg, DIR_CHANGING,
    DIR_FROM_FUNCTION, DIR_TO_FUNCTION, KIND_CHAR, KIND_DATE, KIND_INT, KIND_NUM, KIND_STRUCT,
    KIND_TIME,
};

thread_local! {
    /// Verbindungen je Destination. Ein Programm läuft in einem Thread, daher genügt der Cache je Thread.
    static CONNECTIONS: RefCell<HashMap<String, Connection>> = RefCell::new(HashMap::new());
}

/// Beendet das Programm mit einem Laufzeitfehler (Exit-Code 1), wie `function.rs`.
fn fail(message: &str) -> ! {
    let _ = io::stdout().flush();
    eprintln!("{message}");
    std::process::exit(1)
}

/// Text aus Zeiger und Länge (UTF-16), Nullzeiger oder 0 ergeben die leere Zeichenkette.
unsafe fn text(ptr: *const u16, len: u64) -> String {
    if ptr.is_null() || len == 0 {
        return String::new();
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len as usize))
}

/// Feld aus Zeiger und Anzahl; Nullzeiger oder 0 ergeben einen leeren Ausschnitt.
unsafe fn items<'a, T>(ptr: *const T, count: u64) -> &'a [T] {
    if ptr.is_null() || count == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(ptr, count as usize)
    }
}

fn from_rfc(error: RfcError) -> Failure {
    match error {
        RfcError::Sdk(sdk) => Failure::Sdk {
            code: sdk.code,
            group: sdk.group,
            key: sdk.key.clone(),
            message: sdk.message.clone(),
            abap: sdk
                .abap
                .as_ref()
                .map(|a| {
                    format!(
                        "{} {} {} ({}, {}, {}, {})",
                        a.class, a.msg_type, a.number, a.v1, a.v2, a.v3, a.v4
                    )
                })
                .unwrap_or_default(),
        },
        other => Failure::Other(other.to_string()),
    }
}

/// Parameter lesen, die der Aufrufer übergibt (EXPORTING, CHANGING) bzw. zurückbekommt (IMPORTING, CHANGING).
unsafe fn set_inputs(function: &Function, arg: &RemoteArg, name: &str) -> Result<(), Failure> {
    let data = arg.data as *const u8;
    let n = arg.len as usize;
    match arg.kind {
        KIND_CHAR | KIND_NUM | KIND_DATE | KIND_TIME => {
            let value = read_chars(data, n);
            function.set(name, value.as_str()).map_err(from_rfc)
        }
        KIND_STRUCT => {
            let mut obj = serde_json::Map::new();
            for field in items(arg.fields, arg.nfields) {
                let fname = text(field.name, field.name_len).to_uppercase();
                let value = read_chars(data.add(field.offset as usize), field.len as usize);
                obj.insert(fname, serde_json::Value::String(value));
            }
            let mut top = serde_json::Map::new();
            top.insert(name.to_string(), serde_json::Value::Object(obj));
            function
                .set_parameters(&serde_json::Value::Object(top))
                .map_err(from_rfc)
        }
        _ => Err(Failure::Other(format!(
            "CALL FUNCTION ... DESTINATION: parameter {name} of this type cannot be passed (FR-023, Stufe 1)"
        ))),
    }
}

/// Liest einen Rückgabeparameter in den ABAP-Speicher des Aufrufers.
unsafe fn read_outputs(function: &Function, arg: &RemoteArg, name: &str) -> Result<(), Failure> {
    let data = arg.data;
    let n = arg.len as usize;
    let value = function.get(name).map_err(from_rfc)?;
    match arg.kind {
        KIND_CHAR | KIND_NUM | KIND_DATE | KIND_TIME => {
            write_chars(data, n, &value.to_string());
            Ok(())
        }
        KIND_INT => match value {
            Value::Int(i) => {
                std::ptr::write_unaligned(data as *mut i32, i as i32);
                Ok(())
            }
            other => Err(Failure::Other(format!(
                "parameter {name} returned {other} instead of an integer"
            ))),
        },
        KIND_STRUCT => {
            let json = serde_json::to_value(&value).map_err(|e| Failure::Other(e.to_string()))?;
            for field in items(arg.fields, arg.nfields) {
                let fname = text(field.name, field.name_len).to_uppercase();
                let part = match json.get(&fname) {
                    Some(serde_json::Value::String(s)) => s.clone(),
                    Some(other) => other.to_string(),
                    None => continue,
                };
                write_chars(
                    data.add(field.offset as usize),
                    field.len as usize,
                    &part,
                );
            }
            Ok(())
        }
        _ => Err(Failure::Other(format!(
            "CALL FUNCTION ... DESTINATION: parameter {name} of this type cannot be read (FR-023, Stufe 1)"
        ))),
    }
}

/// Schritt eines Aufrufs, in dem ein Fehler entstanden ist (für die Diagnose `ABAPC_RFC_TRACE`).
type Stage = &'static str;

/// Führt den Aufruf aus. Verbindung und Baustein sind hier; Fehler kommen als `Failure` mit dem Schritt.
unsafe fn call(
    dest: &str,
    function_name: &str,
    args: &[RemoteArg],
) -> Result<(), (Stage, Failure)> {
    CONNECTIONS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if !cache.contains_key(dest) {
            let connection = Connection::new()
                .destination(dest)
                .connect()
                .map_err(|e| ("connect", from_rfc(e)))?;
            cache.insert(dest.to_string(), connection);
        }
        let Some(connection) = cache.get(dest) else {
            return Err((
                "connect",
                Failure::Other("connection cache is empty".to_string()),
            ));
        };
        let function = connection
            .function(function_name)
            .map_err(|e| ("function", from_rfc(e)))?;
        for arg in args {
            let name = text(arg.name, arg.name_len).to_uppercase();
            if arg.dir == DIR_TO_FUNCTION || arg.dir == DIR_CHANGING {
                set_inputs(&function, arg, &name).map_err(|f| ("set input", f))?;
            }
        }
        function.execute().map_err(|e| ("execute", from_rfc(e)))?;
        for arg in args {
            let name = text(arg.name, arg.name_len).to_uppercase();
            if arg.dir == DIR_FROM_FUNCTION || arg.dir == DIR_CHANGING {
                read_outputs(&function, arg, &name).map_err(|f| ("get output", f))?;
            }
        }
        Ok(())
    })
}

/// Diagnose aktiv, wenn die Umgebungsvariable `ABAPC_RFC_TRACE` gesetzt ist (Wert ohne Bedeutung).
fn trace_enabled() -> bool {
    std::env::var_os("ABAPC_RFC_TRACE").is_some()
}

/// Ruft einen Baustein in einer Destination auf (`CALL FUNCTION 'name' DESTINATION 'dest'`). Liefert SY-SUBRC.
///
/// # Safety
/// `dest` zeigt auf `dest_len` UTF-16-Einheiten, `name` auf `name_len`. `args` zeigt auf `nargs` Einträge, deren
/// `data` auf den ABAP-Speicher der Variablen zeigt. `fields` zeigt bei Strukturen auf `nfields` Komponenten.
/// `exceptions` zeigt auf `nexceptions` Einträge.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_rfc_call(
    dest: *const u16,
    dest_len: u64,
    name: *const u16,
    name_len: u64,
    args: *const RemoteArg,
    nargs: u64,
    exceptions: *const DynException,
    nexceptions: u64,
) -> i32 {
    let dest = text(dest, dest_len).trim().to_string();
    let function_name = text(name, name_len).trim().to_uppercase();
    let args = items(args, nargs);
    let caller: Vec<(String, i32)> = items(exceptions, nexceptions)
        .iter()
        .map(|e| (text(e.name, e.name_len), e.number))
        .collect();
    match call(&dest, &function_name, args) {
        Ok(()) => 0,
        Err((stage, failure)) => {
            if let Failure::Sdk { code, .. } = &failure {
                // Nach einem Verbindungsfehler wird die Verbindung beim nächsten Aufruf neu aufgebaut.
                if matches!(*code, 1 | 2 | 6 | 8) {
                    CONNECTIONS.with(|cache| cache.borrow_mut().remove(&dest));
                }
            }
            let result = outcome(&failure, &caller);
            if trace_enabled() {
                eprintln!("{}", trace_line(&function_name, stage, &failure, &result));
            }
            match result {
                Outcome::Subrc(rc) => rc,
                Outcome::Runtime(message) => fail(&message),
            }
        }
    }
}
