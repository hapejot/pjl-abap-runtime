//! Dynamisch angelegte Daten: `CREATE DATA dref TYPE (name)` (FR-032, Stufe 1).
//!
//! Die Laufzeit baut aus der Typinformation (`typeinfo::describe`, eingebettete Tabelle und DDIC-Ordner) eine
//! Laufzeitbeschreibung (`RtDesc`) und legt den Speicher an. Die Speicheranordnung ist dieselbe wie im Codegen:
//!
//! - Zeichenfelder (`c`, `n`, `d`, `t`): 2 Bytes je Zeichen (UTF-16),
//! - `i`: 4 Bytes,
//! - `p`: `Stellen / 2 + 1` Bytes (gepackt, Vorzeichen im letzten Halbbyte),
//! - `string`: ein Handle (Zeiger auf `RtStr`),
//! - Strukturen: gepackt, die Komponenten liegen ohne Lücke hintereinander,
//! - interne Tabellen: ein Handle (Zeiger auf `RtTable`), Zeilen in der Größe des Zeilentyps (Stufe 2).
//!
//! Damit kann übersetzter Code denselben Speicher lesen und schreiben, wenn der Typ gleich aufgebaut ist
//! (`abap_rt_dyn_matches`). Ohne gleichen Typ gelten die Umwandlungsregeln aus `dyn_convert` (Stufe 2).
//!
//! Die Beschreibung ist das Typ-Tag des Feldsymbols. Das erste Feld ist die Art (ab `KIND_BASE`). Die Tags des Codegens
//! beginnen ebenfalls mit einer Art, aber unter `KIND_BASE`. So unterscheidet die Laufzeit beide.

use std::collections::HashMap;
use std::io::Write;
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::decimal::Dec;
use crate::dyn_convert;
use crate::typeinfo::{self, TypeDesc};
use crate::{RtStr, BLANK};

/// Erste Art eines Laufzeit-Tags. Die Tags des Codegens haben kleinere Arten (1 bis 4).
pub const KIND_BASE: i32 = 100;
pub const KIND_CHAR: i32 = 101;
pub const KIND_NUM: i32 = 102;
pub const KIND_DATE: i32 = 103;
pub const KIND_TIME: i32 = 104;
pub const KIND_INT: i32 = 105;
pub const KIND_DEC: i32 = 106;
pub const KIND_STRING: i32 = 107;
pub const KIND_STRUCT: i32 = 108;
pub const KIND_TABLE: i32 = 109;
pub const KIND_REF: i32 = 110;

/// Rückgabe von `abap_rt_dyn_component`: Komponente gefunden.
pub const COMPONENT_FOUND: i32 = 0;
/// Rückgabe von `abap_rt_dyn_component`: keine Komponente mit diesem Namen oder dieser Position.
pub const COMPONENT_NOT_FOUND: i32 = 4;
/// Rückgabe von `abap_rt_dyn_component`: das Tag ist keine Laufzeit-Struktur.
pub const COMPONENT_NO_STRUCTURE: i32 = 8;

const ZERO: u16 = b'0' as u16;

/// Laufzeitbeschreibung eines Typs. Das erste Feld ist die Art (C-Layout), der Codegen liest es nicht selbst, sondern
/// über `abap_rt_dyn_kind`.
#[repr(C)]
#[derive(Debug)]
pub struct RtDesc {
    kind: i32,
    desc: TypeDesc,
    size: usize,
    components: Vec<RtComponent>,
    /// Zeilentyp einer internen Tabelle
    row: Option<&'static RtDesc>,
}

#[derive(Debug)]
struct RtComponent {
    /// Name in Kleinbuchstaben
    name: String,
    /// Versatz in Bytes ab Beginn der Struktur
    offset: usize,
    desc: &'static RtDesc,
}

impl RtDesc {
    pub fn kind(&self) -> i32 {
        self.kind
    }

    /// Größe in Bytes.
    pub fn size(&self) -> usize {
        self.size
    }

    pub fn desc(&self) -> &TypeDesc {
        &self.desc
    }

    /// Kurzer Text für Meldungen, zum Beispiel `CHAR 37` oder `DEC 15,2`.
    pub fn label(&self) -> String {
        match &self.desc {
            TypeDesc::Char { len } => format!("CHAR {len}"),
            TypeDesc::Num { len } => format!("NUMC {len}"),
            TypeDesc::Date => "DATS".into(),
            TypeDesc::Time => "TIMS".into(),
            TypeDesc::Int4 => "INT4".into(),
            TypeDesc::Dec { digits, scale } => format!("DEC {digits},{scale}"),
            TypeDesc::Str => "STRING".into(),
            TypeDesc::Struct { .. } => "structure".into(),
            TypeDesc::Table { .. } => "table".into(),
            TypeDesc::Ref { target } => format!("REF TO {}", target.to_uppercase()),
        }
    }
}

/// Datenobjekt, auf das eine Referenz `TYPE REF TO data` zeigt.
#[repr(C)]
#[derive(Debug)]
pub struct DataObject {
    pub data: *mut u8,
    pub tag: *const RtDesc,
}

/// Bytezahl einer gepackten Zahl mit `digits` Stellen (wie `packed_bytes` im Compiler).
fn packed_bytes(digits: usize) -> usize {
    digits / 2 + 1
}

/// Baut die Laufzeitbeschreibung. Die Beschreibung bleibt bis zum Programmende bestehen (kein GC, wie bei Strings).
fn build(desc: &TypeDesc) -> Result<&'static RtDesc, String> {
    let mut row = None;
    let (kind, size, components) = match desc {
        TypeDesc::Char { len } => (KIND_CHAR, 2 * len, Vec::new()),
        TypeDesc::Num { len } => (KIND_NUM, 2 * len, Vec::new()),
        TypeDesc::Date => (KIND_DATE, 16, Vec::new()),
        TypeDesc::Time => (KIND_TIME, 12, Vec::new()),
        TypeDesc::Int4 => (KIND_INT, 4, Vec::new()),
        TypeDesc::Dec { digits, .. } => (KIND_DEC, packed_bytes(*digits), Vec::new()),
        TypeDesc::Str => (KIND_STRING, std::mem::size_of::<*mut RtStr>(), Vec::new()),
        TypeDesc::Struct { components, .. } => {
            let mut offset = 0;
            let mut out = Vec::with_capacity(components.len());
            for component in components {
                let inner = build(&component.ty)?;
                out.push(RtComponent {
                    name: component.name.to_lowercase(),
                    offset,
                    desc: inner,
                });
                offset += inner.size;
            }
            (KIND_STRUCT, offset, out)
        }
        TypeDesc::Ref { .. } => (KIND_REF, std::mem::size_of::<*mut u8>(), Vec::new()),
        TypeDesc::Table { row: line } => {
            row = Some(build(line)?);
            (
                KIND_TABLE,
                std::mem::size_of::<*mut crate::RtTable>(),
                Vec::new(),
            )
        }
    };
    Ok(Box::leak(Box::new(RtDesc {
        kind,
        desc: desc.clone(),
        size,
        components,
        row,
    })))
}

/// Schreibt den Initialwert. `data` zeigt auf `desc.size` Bytes; der Speicher muss nicht ausgerichtet sein.
///
/// # Safety
/// `data` muss auf `desc.size()` schreibbare Bytes zeigen.
unsafe fn init(data: *mut u8, desc: &RtDesc) {
    match &desc.desc {
        TypeDesc::Char { len } => fill_units(data, *len, BLANK),
        TypeDesc::Num { len } => fill_units(data, *len, ZERO),
        TypeDesc::Date => fill_units(data, 8, ZERO),
        TypeDesc::Time => fill_units(data, 6, ZERO),
        TypeDesc::Int4 => std::ptr::write_unaligned(data as *mut i32, 0),
        TypeDesc::Dec { .. } => {
            std::ptr::write_bytes(data, 0, desc.size);
            if desc.size > 0 {
                *data.add(desc.size - 1) = 0x0C;
            }
        }
        TypeDesc::Str => {
            let empty = Box::into_raw(Box::new(RtStr { data: Vec::new() }));
            std::ptr::write_unaligned(data as *mut *mut RtStr, empty);
        }
        TypeDesc::Struct { .. } => {
            for component in &desc.components {
                init(data.add(component.offset), component.desc);
            }
        }
        // Initiale Referenz: null
        TypeDesc::Ref { .. } => {
            std::ptr::write_unaligned(data as *mut *mut u8, std::ptr::null_mut())
        }
        TypeDesc::Table { .. } => {
            let row_size = desc.row.map_or(1, |r| r.size) as u64;
            let table = crate::abap_rt_table_new(row_size);
            std::ptr::write_unaligned(data as *mut *mut crate::RtTable, table);
        }
    }
}

unsafe fn fill_units(data: *mut u8, count: usize, unit: u16) {
    let target = data as *mut u16;
    for i in 0..count {
        std::ptr::write_unaligned(target.add(i), unit);
    }
}

/// Liest `count` Zeichen ab `data` (nicht ausgerichtet).
unsafe fn read_units(data: *const u8, count: usize) -> Vec<u16> {
    let source = data as *const u16;
    (0..count)
        .map(|i| std::ptr::read_unaligned(source.add(i)))
        .collect()
}

/// Eingebaute Typen ohne `LENGTH`: `c` und `n` mit Länge 1, `p` mit 8 Bytes (15 Stellen), ohne Nachkommastellen.
fn builtin(name: &str) -> Option<TypeDesc> {
    Some(match name {
        "c" => TypeDesc::Char { len: 1 },
        "n" => TypeDesc::Num { len: 1 },
        "d" => TypeDesc::Date,
        "t" => TypeDesc::Time,
        "i" => TypeDesc::Int4,
        "p" => TypeDesc::Dec {
            digits: 15,
            scale: 0,
        },
        "string" => TypeDesc::Str,
        _ => return None,
    })
}

/// Name für die Suche: nachgestellte Leerzeichen entfallen, Kleinbuchstaben (Annahme A1 in FR-032).
fn normalize(name: &str) -> String {
    name.trim_end_matches(' ').to_lowercase()
}

fn cache() -> MutexGuard<'static, HashMap<String, &'static RtDesc>> {
    static CACHE: OnceLock<Mutex<HashMap<String, &'static RtDesc>>> = OnceLock::new();
    CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Laufzeitbeschreibung zu einem Typnamen. `Ok(None)`: Name unbekannt. `Err`: Die Quelle ist fehlgeschlagen oder der
/// Typ ist (noch) nicht anlegbar. Bekannte Namen werden gespeichert.
pub fn lookup(name: &str) -> Result<Option<&'static RtDesc>, String> {
    let key = normalize(name);
    if key.is_empty() {
        return Ok(None);
    }
    if let Some(found) = cache().get(&key) {
        return Ok(Some(found));
    }
    let desc = match builtin(&key) {
        Some(desc) => desc,
        None => match typeinfo::describe(&key).map_err(|e| e.to_string())? {
            Some(desc) => desc,
            None => return Ok(None),
        },
    };
    let built = build(&desc)?;
    cache().insert(key, built);
    Ok(Some(built))
}

/// Legt das Datenobjekt zu einer Beschreibung an, mit Initialwert. Der Speicher ist auf 8 Bytes ausgerichtet.
pub fn allocate(desc: &'static RtDesc) -> *mut DataObject {
    let words = desc.size.div_ceil(8).max(1);
    let data = Box::leak(vec![0u64; words].into_boxed_slice()).as_mut_ptr() as *mut u8;
    // SAFETY: `data` zeigt auf mindestens `desc.size` Bytes.
    unsafe { init(data, desc) };
    Box::into_raw(Box::new(DataObject { data, tag: desc }))
}

/// Laufzeit-Tag hinter einem Tag-Zeiger, sonst `None` (Tag des Codegens oder null).
///
/// # Safety
/// `tag` ist null, ein Tag des Codegens (beginnt mit einem `i32`) oder ein `RtDesc` aus diesem Modul.
pub unsafe fn runtime_tag<'a>(tag: *const u8) -> Option<&'a RtDesc> {
    if tag.is_null() {
        return None;
    }
    let kind = std::ptr::read_unaligned(tag as *const i32);
    if kind > KIND_BASE {
        Some(&*(tag as *const RtDesc))
    } else {
        None
    }
}

/// Gleicher Aufbau: gleiche Art, Länge, Stellen und Nachkommastellen; bei Strukturen dieselben Komponenten in derselben
/// Reihenfolge, Namen ohne Rücksicht auf Groß- und Kleinschreibung. Versätze und Breiten zählen nicht, sie folgen aus den
/// Typen.
pub fn same_shape(a: &TypeDesc, b: &TypeDesc) -> bool {
    match (a, b) {
        (TypeDesc::Char { len: x }, TypeDesc::Char { len: y })
        | (TypeDesc::Num { len: x }, TypeDesc::Num { len: y }) => x == y,
        (TypeDesc::Date, TypeDesc::Date)
        | (TypeDesc::Time, TypeDesc::Time)
        | (TypeDesc::Int4, TypeDesc::Int4)
        | (TypeDesc::Str, TypeDesc::Str) => true,
        (
            TypeDesc::Dec {
                digits: d1,
                scale: s1,
            },
            TypeDesc::Dec {
                digits: d2,
                scale: s2,
            },
        ) => d1 == d2 && s1 == s2,
        (TypeDesc::Struct { components: c1, .. }, TypeDesc::Struct { components: c2, .. }) => {
            c1.len() == c2.len()
                && c1
                    .iter()
                    .zip(c2)
                    .all(|(x, y)| x.name.eq_ignore_ascii_case(&y.name) && same_shape(&x.ty, &y.ty))
        }
        (TypeDesc::Table { row: r1 }, TypeDesc::Table { row: r2 }) => same_shape(r1, r2),
        (TypeDesc::Ref { target: t1 }, TypeDesc::Ref { target: t2 }) => t1.eq_ignore_ascii_case(t2),
        _ => false,
    }
}

/// Beschreibungen des Codegens (JSON), gespeichert nach der Adresse der Konstante im Programm.
fn shapes() -> MutexGuard<'static, HashMap<usize, Option<TypeDesc>>> {
    static SHAPES: OnceLock<Mutex<HashMap<usize, Option<TypeDesc>>>> = OnceLock::new();
    SHAPES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn fail(message: &str) -> ! {
    let _ = std::io::stdout().flush();
    eprintln!("Runtime error: {message}");
    std::process::exit(1)
}

/// `CREATE DATA ... TYPE (name)`: legt das Datenobjekt an. Null, wenn der Name unbekannt ist; der Aufrufer löst dann
/// `CX_SY_CREATE_DATA_ERROR` aus. Ein Fehler der Typquelle oder ein Typ, der (noch) nicht anlegbar ist, ist ein
/// Laufzeitfehler.
///
/// # Safety
/// `name` zeigt auf `len` UTF-16-Einheiten oder ist null.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_data_create(name: *const u16, len: u64) -> *mut DataObject {
    let text = String::from_utf16_lossy(crate::units(name, len));
    match lookup(&text) {
        Ok(Some(desc)) => allocate(desc),
        Ok(None) => std::ptr::null_mut(),
        Err(reason) => fail(&format!(
            "CREATE DATA for type '{}' failed: {reason}",
            text.trim_end_matches(' ').to_uppercase()
        )),
    }
}

/// Wie `abap_rt_data_create`, der Name steht in einem String.
///
/// # Safety
/// `name` ist ein String-Handle aus diesem Crate oder null.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_data_create_str(name: *const RtStr) -> *mut DataObject {
    match name.as_ref() {
        Some(s) => abap_rt_data_create(s.data.as_ptr(), s.data.len() as u64),
        None => std::ptr::null_mut(),
    }
}

/// Beschreibungen aus `abap_rt_data_create_shape`, gespeichert nach der Adresse der Konstante im Programm.
fn built_shapes() -> MutexGuard<'static, HashMap<usize, &'static RtDesc>> {
    static BUILT: OnceLock<Mutex<HashMap<usize, &'static RtDesc>>> = OnceLock::new();
    BUILT
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// `CREATE DATA` mit einem Typ, den der Compiler kennt (Programmtyp, `LIKE`, `LENGTH`, `TYPE REF TO`, FR-032 Stufe 2):
/// `json` ist seine Beschreibung (`TypeDesc`). Eine ungültige Beschreibung ist ein Laufzeitfehler.
///
/// # Safety
/// `json` zeigt auf `len` Bytes UTF-8, die bis Programmende bestehen (Konstante im Programm).
#[no_mangle]
pub unsafe extern "C" fn abap_rt_data_create_shape(json: *const u8, len: u64) -> *mut DataObject {
    allocate(shape_desc(json, len, "CREATE DATA"))
}

/// Laufzeit-Tag (`RtDesc`) zu einem statisch bekannten Typ. Ein Feldsymbol ohne festen Typ, dem ein statischer Wert
/// zugewiesen wird, bekommt damit dieselben Metadaten wie ein Datenobjekt aus `CREATE DATA`.
///
/// # Safety
/// `json` zeigt auf `len` Bytes UTF-8, die bis Programmende bestehen (Konstante im Programm).
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_tag(json: *const u8, len: u64) -> *const u8 {
    shape_desc(json, len, "ASSIGN") as *const RtDesc as *const u8
}

/// Laufzeit-Tag zur Beschreibung `json` des Codegens, einmal je Konstante gebaut. Eine ungültige Beschreibung ist ein
/// Laufzeitfehler mit `what` im Text.
///
/// # Safety
/// Wie `abap_rt_data_create_shape`.
unsafe fn shape_desc(json: *const u8, len: u64, what: &str) -> &'static RtDesc {
    if let Some(found) = built_shapes().get(&(json as usize)).copied() {
        return found;
    }
    let bytes = std::slice::from_raw_parts(json, len as usize);
    let desc = serde_json::from_slice::<TypeDesc>(bytes)
        .map_err(|e| e.to_string())
        .and_then(|desc| build(&desc))
        .unwrap_or_else(|reason| fail(&format!("{what} failed: {reason}")));
    built_shapes().insert(json as usize, desc);
    desc
}

/// `GET REFERENCE OF dobj` und `REF #( dobj )` (FR-032 Stufe 2, Teil 4): Datenobjekt, das auf vorhandenen Speicher
/// zeigt. `json` beschreibt den Typ des Datenobjekts wie bei `abap_rt_data_create_shape`.
///
/// # Safety
/// `data` zeigt auf ein Datenobjekt dieses Typs. `json` wie bei `abap_rt_data_create_shape`.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_data_wrap(
    data: *mut u8,
    json: *const u8,
    len: u64,
) -> *mut DataObject {
    let tag = shape_desc(json, len, "GET REFERENCE");
    Box::into_raw(Box::new(DataObject { data, tag }))
}

/// Wie `abap_rt_data_wrap` für ein Feldsymbol ohne festen Typ: `tag` ist sein Tag (Laufzeit oder Codegen).
///
/// # Safety
/// `data` zeigt auf ein Datenobjekt, das `tag` beschreibt.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_data_wrap_tag(data: *mut u8, tag: *const u8) -> *mut DataObject {
    Box::into_raw(Box::new(DataObject {
        data,
        tag: tag as *const RtDesc,
    }))
}

/// Laufzeitfehler beim Zugriff über eine Datenreferenz oder ein Feldsymbol ohne festen Typ (Teil 4): 0 = initiale
/// Datenreferenz (`DATREF_NOT_ASSIGNED`), 1 = Komponente fehlt.
#[no_mangle]
pub extern "C" fn abap_rt_dyn_access_error(kind: i32) -> ! {
    match kind {
        0 => fail("data reference is not set (DATREF_NOT_ASSIGNED)"),
        _ => fail("component does not exist in the referenced data object"),
    }
}

/// Größte Länge eines Feldes vom Typ `c` oder `n` (wie in ABAP).
const MAX_CHAR_LENGTH: i64 = 262_143;
/// Größte Länge eines Feldes vom Typ `p` in Bytes.
const MAX_PACKED_LENGTH: i64 = 16;

/// Beschreibung eines eingebauten generischen Typs mit `LENGTH` und `DECIMALS` (-1: nicht angegeben). `None` bei
/// einem anderen Typ oder einer ungültigen Angabe.
fn sized(name: &str, length: i64, decimals: i64) -> Option<TypeDesc> {
    let key = normalize(name);
    if decimals >= 0 && key != "p" {
        return None;
    }
    match key.as_str() {
        "c" | "n" => {
            let len = if length < 0 { 1 } else { length };
            if !(1..=MAX_CHAR_LENGTH).contains(&len) {
                return None;
            }
            Some(if key == "c" {
                TypeDesc::Char { len: len as usize }
            } else {
                TypeDesc::Num { len: len as usize }
            })
        }
        "p" => {
            let bytes = if length < 0 { 8 } else { length };
            if !(1..=MAX_PACKED_LENGTH).contains(&bytes) {
                return None;
            }
            let digits = 2 * bytes - 1;
            let scale = decimals.max(0);
            if scale > digits {
                return None;
            }
            Some(TypeDesc::Dec {
                digits: digits as usize,
                scale: scale as usize,
            })
        }
        _ => None,
    }
}

/// `CREATE DATA dref TYPE c|n|p LENGTH len [DECIMALS dec]` mit Länge oder Typ zur Laufzeit. `length` und `decimals`
/// sind -1, wenn nicht angegeben. Null bei einem Typ ohne Länge oder einer ungültigen Angabe; der Aufrufer löst dann
/// `CX_SY_CREATE_DATA_ERROR` aus.
///
/// # Safety
/// `name` zeigt auf `len` UTF-16-Einheiten oder ist null.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_data_create_sized(
    name: *const u16,
    len: u64,
    length: i64,
    decimals: i64,
) -> *mut DataObject {
    let text = String::from_utf16_lossy(crate::units(name, len));
    let Some(desc) = sized(&text, length, decimals) else {
        return std::ptr::null_mut();
    };
    let key = format!("{} length {length} decimals {decimals}", normalize(&text));
    if let Some(found) = cache().get(&key).copied() {
        return allocate(found);
    }
    let built = build(&desc).unwrap_or_else(|reason| fail(&reason));
    cache().insert(key, built);
    allocate(built)
}

/// Art eines Laufzeit-Tags (`KIND_*`), -1 für ein Tag des Codegens oder null.
///
/// # Safety
/// Siehe `runtime_tag`.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_kind(tag: *const u8) -> i32 {
    runtime_tag(tag).map(|d| d.kind).unwrap_or(-1)
}

/// 1, wenn das Laufzeit-Tag denselben Aufbau hat wie der Typ in `json` (Beschreibung des Codegens), sonst 0.
///
/// # Safety
/// Siehe `runtime_tag`. `json` zeigt auf `len` Bytes UTF-8, die bis Programmende bestehen (Konstante im Programm).
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_matches(tag: *const u8, json: *const u8, len: u64) -> i32 {
    let Some(desc) = runtime_tag(tag) else {
        return 0;
    };
    let mut known = shapes();
    let shape = known.entry(json as usize).or_insert_with(|| {
        let bytes = std::slice::from_raw_parts(json, len as usize);
        serde_json::from_slice::<TypeDesc>(bytes).ok()
    });
    match shape {
        Some(shape) => same_shape(&desc.desc, shape) as i32,
        None => 0,
    }
}

/// `ASSIGN COMPONENT` auf einer Laufzeit-Struktur. `index >= 0`: Position (1 ist die erste Komponente, 0 die ganze
/// Struktur, Annahme A3 in FR-032); `index < 0`: Name aus `name`/`len`.
///
/// # Safety
/// `data` zeigt auf das Datenobjekt zum Tag, `out_data` und `out_tag` sind schreibbar.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_component(
    data: *mut u8,
    tag: *const u8,
    name: *const u16,
    len: u64,
    index: i64,
    out_data: *mut *mut u8,
    out_tag: *mut *const u8,
) -> i32 {
    let Some(desc) = runtime_tag(tag).filter(|d| d.kind == KIND_STRUCT) else {
        return COMPONENT_NO_STRUCTURE;
    };
    let (target, target_desc) = if index == 0 {
        (data, desc)
    } else {
        let found = if index > 0 {
            desc.components.get(index as usize - 1)
        } else {
            let key = normalize(&String::from_utf16_lossy(crate::units(name, len)));
            desc.components.iter().find(|c| c.name == key)
        };
        let Some(component) = found else {
            return COMPONENT_NOT_FOUND;
        };
        (data.add(component.offset), component.desc)
    };
    *out_data = target;
    *out_tag = target_desc as *const RtDesc as *const u8;
    COMPONENT_FOUND
}

/// Vergleich eines Komponentennamens aus dem Programm (`name`) mit dem Namen einer Komponente (`component`): ohne
/// Rücksicht auf Groß- und Kleinschreibung, nachgestellte Leerzeichen zählen nicht (wie bei Laufzeit-Strukturen).
/// 1 bei Gleichheit, sonst 0.
///
/// # Safety
/// Die Zeiger zeigen auf die angegebene Zahl UTF-16-Einheiten oder sind null.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_name_eq(
    name: *const u16,
    len: u64,
    component: *const u16,
    component_len: u64,
) -> i32 {
    let name = normalize(&String::from_utf16_lossy(crate::units(name, len)));
    let component = normalize(&String::from_utf16_lossy(crate::units(
        component,
        component_len,
    )));
    (name == component) as i32
}

/// Zeichen eines Strings: Zeiger auf die UTF-16-Einheiten, die Länge in `out_len`. Der Zeiger gilt, solange der String
/// nicht geändert wird.
///
/// # Safety
/// `h` ist ein String-Handle aus diesem Crate oder null, `out_len` ist schreibbar.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_str_units(h: *const RtStr, out_len: *mut u64) -> *const u16 {
    match h.as_ref() {
        Some(s) => {
            *out_len = s.data.len() as u64;
            s.data.as_ptr()
        }
        None => {
            *out_len = 0;
            std::ptr::null()
        }
    }
}

/// `WRITE <fs>` für ein Laufzeit-Tag: dieselbe Ausgabe wie der Codegen für den gleichen Typ.
///
/// # Safety
/// `data` zeigt auf das Datenobjekt zum Tag.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_write(data: *const u8, tag: *const u8) {
    let Some(desc) = runtime_tag(tag) else {
        crate::abap_rt_type_mismatch();
    };
    // Die Texte kommen aus `output`, wie beim Codegen (gleiche Festlegungen für alle Ausgabepfade).
    match &desc.desc {
        TypeDesc::Char { len } | TypeDesc::Num { len } => {
            let units = read_units(data, *len);
            crate::out(crate::output::chars_text(&units, None).as_bytes());
        }
        TypeDesc::Time => {
            let units = read_units(data, 6);
            crate::out(crate::output::chars_text(&units, None).as_bytes());
        }
        TypeDesc::Date => {
            let units = read_units(data, 8);
            let conversion = Some(crate::output::Conversion::Datum);
            crate::out(crate::output::chars_text(&units, conversion).as_bytes());
        }
        TypeDesc::Int4 => {
            let value = i64::from(std::ptr::read_unaligned(data as *const i32));
            crate::out(crate::output::int_text(value).as_bytes());
        }
        TypeDesc::Dec { scale, .. } => {
            let bytes = std::slice::from_raw_parts(data, desc.size);
            match Dec::unpack(bytes, *scale) {
                Ok(value) => crate::out(crate::output::dec_text(&value).as_bytes()),
                Err(_) => fail("invalid packed number"),
            }
        }
        TypeDesc::Str => {
            let handle = std::ptr::read_unaligned(data as *const *const RtStr);
            crate::abap_rt_write_str(handle);
        }
        TypeDesc::Struct { .. } => {
            fail("WRITE of a structure created by CREATE DATA is not supported")
        }
        TypeDesc::Table { .. } => fail("WRITE of an internal table is not supported"),
        TypeDesc::Ref { .. } => fail("WRITE of a reference is not supported"),
    }
}

/// `CLEAR <fs>` für ein Laufzeit-Tag: Initialwert des Typs, bei Strukturen für jede Komponente.
///
/// # Safety
/// `data` zeigt auf das Datenobjekt zum Tag.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_clear(data: *mut u8, tag: *const u8) {
    match runtime_tag(tag) {
        // Tabelle: Zeilen entfernen, das Handle bleibt (übersetzter Code kann es halten)
        Some(desc) if desc.kind == KIND_TABLE => {
            crate::abap_rt_table_clear(std::ptr::read_unaligned(
                data as *const *mut crate::RtTable,
            ));
        }
        Some(desc) => init(data, desc),
        None => crate::abap_rt_type_mismatch(),
    }
}

/// `CREATE DATA dref TYPE [STANDARD] TABLE OF (name)`: Tabelle mit dem Zeilentyp `name`. Null, wenn der Name unbekannt
/// ist. Fehler der Typquelle: Laufzeitfehler.
///
/// # Safety
/// `name` zeigt auf `len` UTF-16-Einheiten oder ist null.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_data_create_table(name: *const u16, len: u64) -> *mut DataObject {
    let text = String::from_utf16_lossy(crate::units(name, len));
    let key = format!("table of {}", normalize(&text));
    if let Some(found) = cache().get(&key).copied() {
        return allocate(found);
    }
    let failed = |reason: String| -> ! {
        fail(&format!(
            "CREATE DATA for TABLE OF '{}' failed: {reason}",
            text.trim_end_matches(' ').to_uppercase()
        ))
    };
    let row = match lookup(&text) {
        Ok(Some(row)) => row,
        Ok(None) => return std::ptr::null_mut(),
        Err(reason) => failed(reason),
    };
    let table = TypeDesc::Table {
        row: Box::new(row.desc.clone()),
    };
    let built = build(&table).unwrap_or_else(|reason| failed(reason));
    cache().insert(key, built);
    allocate(built)
}

/// Wie `abap_rt_data_create_table`, der Name steht in einem String.
///
/// # Safety
/// `name` ist ein String-Handle aus diesem Crate oder null.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_data_create_table_str(name: *const RtStr) -> *mut DataObject {
    match name.as_ref() {
        Some(s) => abap_rt_data_create_table(s.data.as_ptr(), s.data.len() as u64),
        None => std::ptr::null_mut(),
    }
}

/// Tag des Zeilentyps einer Laufzeit-Tabelle, sonst null.
///
/// # Safety
/// Siehe `runtime_tag`.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_row_tag(tag: *const u8) -> *const u8 {
    match runtime_tag(tag).and_then(|d| d.row) {
        Some(row) => row as *const RtDesc as *const u8,
        None => std::ptr::null(),
    }
}

/// Hängt an eine Laufzeit-Tabelle eine Zeile mit dem Initialwert des Zeilentyps an und liefert ihren Speicher.
///
/// # Safety
/// `data` zeigt auf das Datenobjekt zum Tag, das Tag ist eine Laufzeit-Tabelle.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_table_append_initial(
    data: *mut u8,
    tag: *const u8,
) -> *mut u8 {
    let Some(row) = runtime_tag(tag).and_then(|d| d.row) else {
        crate::abap_rt_type_mismatch();
    };
    let table = std::ptr::read_unaligned(data as *const *mut crate::RtTable);
    crate::abap_rt_table_append(table, std::ptr::null(), 0);
    let count = crate::abap_rt_table_count(table);
    let line = crate::abap_rt_table_row(table, count - 1);
    init(line, row);
    line
}

/// Anweisung, die für ein Laufzeit-Tag ohne gleichen Typ im Programm nicht übersetzt ist (FR-032, Stufe 2 offen). Ein
/// Tag des Codegens ergibt den bisherigen Fehler für Feldsymbole mit falschem Typ.
///
/// # Safety
/// Siehe `runtime_tag`.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_unsupported(tag: *const u8) -> ! {
    match runtime_tag(tag) {
        Some(desc) => fail(&format!(
            "statement not supported for data of type {} created by CREATE DATA (no type of the same shape in the program)",
            desc.label()
        )),
        None => crate::abap_rt_type_mismatch(),
    }
}

/// Wert eines Laufzeit-Datenobjekts für die Umwandlungsregeln (`dyn_convert`). Ein Tag des Codegens ist ein
/// Typkonflikt.
unsafe fn source(data: *const u8, tag: *const u8) -> dyn_convert::Value {
    let Some(desc) = runtime_tag(tag) else {
        crate::abap_rt_type_mismatch();
    };
    dyn_convert::read(data, &desc.desc).unwrap_or_else(|reason| fail(&reason))
}

/// Schreibt `value` nach den Umwandlungsregeln in das Laufzeit-Datenobjekt.
unsafe fn store(data: *mut u8, tag: *const u8, value: &dyn_convert::Value) {
    let Some(desc) = runtime_tag(tag) else {
        crate::abap_rt_type_mismatch();
    };
    if let Err(reason) = dyn_convert::write(data, &desc.desc, value) {
        fail(&reason)
    }
}

/// Lesen als String nach der Regel für das Ziel `string` (Feld `c` ohne nachgestellte Leerzeichen).
///
/// # Safety
/// `data` zeigt auf das Datenobjekt zum Tag (siehe `runtime_tag`).
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_to_str(data: *const u8, tag: *const u8) -> *mut RtStr {
    let units = dyn_convert::to_str(&source(data, tag));
    Box::into_raw(Box::new(RtStr { data: units }))
}

/// Lesen als Dezimalzahl (Handle, freigegeben mit der Marke der Anweisung). Text muss eine Zahl sein, sonst
/// Laufzeitfehler.
///
/// # Safety
/// `data` zeigt auf das Datenobjekt zum Tag (siehe `runtime_tag`).
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_to_dec(data: *const u8, tag: *const u8) -> *mut Dec {
    match dyn_convert::number(&source(data, tag)) {
        Ok(value) => crate::decimal::handle(value),
        Err(reason) => fail(&reason),
    }
}

/// Zuweisung einer ganzen Zahl an ein Laufzeit-Datenobjekt.
///
/// # Safety
/// `data` zeigt auf das Datenobjekt zum Tag (siehe `runtime_tag`).
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_store_int(data: *mut u8, tag: *const u8, value: i64) {
    store(data, tag, &dyn_convert::Value::Int(value));
}

/// Zuweisung einer Dezimalzahl (Handle) an ein Laufzeit-Datenobjekt.
///
/// # Safety
/// `data` zeigt auf das Datenobjekt zum Tag, `value` ist ein Handle aus `decimal`.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_store_dec(data: *mut u8, tag: *const u8, value: *const Dec) {
    store(data, tag, &dyn_convert::Value::Dec((*value).clone()));
}

/// Zuweisung eines Zeichenfelds oder Literals (Typ `c`) an ein Laufzeit-Datenobjekt.
///
/// # Safety
/// `data` zeigt auf das Datenobjekt zum Tag, `ptr` auf `len` UTF-16-Einheiten oder ist null.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_store_chars(
    data: *mut u8,
    tag: *const u8,
    ptr: *const u16,
    len: u64,
) {
    let value = dyn_convert::Value::Text {
        units: crate::units(ptr, len).to_vec(),
        kind: dyn_convert::TextKind::Char,
    };
    store(data, tag, &value);
}

/// Zuweisung eines Strings an ein Laufzeit-Datenobjekt.
///
/// # Safety
/// `data` zeigt auf das Datenobjekt zum Tag, `h` ist ein String-Handle oder null.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_dyn_store_str(data: *mut u8, tag: *const u8, h: *const RtStr) {
    let value = dyn_convert::Value::Text {
        units: h.as_ref().map(|s| s.data.clone()).unwrap_or_default(),
        kind: dyn_convert::TextKind::Str,
    };
    store(data, tag, &value);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typeinfo::Component;

    fn component(name: &str, ty: TypeDesc) -> Component {
        Component {
            name: name.into(),
            offset: 0,
            ty,
        }
    }

    fn head() -> TypeDesc {
        TypeDesc::Struct {
            width: 0,
            components: vec![
                component("NR", TypeDesc::Num { len: 4 }),
                component(
                    "BETRAG",
                    TypeDesc::Dec {
                        digits: 15,
                        scale: 2,
                    },
                ),
                component("NAME", TypeDesc::Char { len: 3 }),
                component("MENGE", TypeDesc::Int4),
                component("TEXT", TypeDesc::Str),
            ],
        }
    }

    #[test]
    fn layout_is_packed_like_the_codegen() {
        let desc = build(&head()).unwrap();
        // NUMC 4 = 8, DEC 15 = 8, CHAR 3 = 6, INT4 = 4, STRING = Zeiger
        let offsets: Vec<usize> = desc.components.iter().map(|c| c.offset).collect();
        assert_eq!(offsets, vec![0, 8, 16, 22, 26]);
        assert_eq!(desc.size, 26 + std::mem::size_of::<usize>());
        assert_eq!(desc.kind, KIND_STRUCT);
    }

    #[test]
    fn initial_values_are_the_ones_of_the_codegen() {
        let desc = build(&head()).unwrap();
        let object = allocate(desc);
        unsafe {
            let data = (*object).data;
            assert_eq!(
                read_units(data, 4),
                "0000".encode_utf16().collect::<Vec<_>>()
            );
            let packed = std::slice::from_raw_parts(data.add(8), 8);
            assert_eq!(packed, &[0, 0, 0, 0, 0, 0, 0, 0x0C]);
            assert_eq!(read_units(data.add(16), 3), vec![BLANK; 3]);
            assert_eq!(std::ptr::read_unaligned(data.add(22) as *const i32), 0);
            let text = std::ptr::read_unaligned(data.add(26) as *const *const RtStr);
            assert!((*text).data.is_empty());
        }
    }

    #[test]
    fn builtin_names_ignore_case_and_trailing_blanks() {
        assert_eq!(lookup("I  ").unwrap().unwrap().kind(), KIND_INT);
        assert_eq!(lookup("String").unwrap().unwrap().kind(), KIND_STRING);
        let packed = lookup("p").unwrap().unwrap();
        assert_eq!(packed.size(), 8);
        assert_eq!(lookup("c").unwrap().unwrap().size(), 2);
    }

    #[test]
    fn unknown_and_empty_names_are_not_found() {
        assert!(lookup("zz_nowhere_032").unwrap().is_none());
        assert!(lookup("   ").unwrap().is_none());
    }

    #[test]
    fn table_rows_are_appended_with_the_initial_value() {
        let table = TypeDesc::Table {
            row: Box::new(head()),
        };
        let desc = build(&table).unwrap();
        assert_eq!(desc.kind(), KIND_TABLE);
        assert_eq!(desc.size(), 8);
        let object = allocate(desc);
        // SAFETY: Datenobjekt und Tag aus `allocate`.
        unsafe {
            let data = (*object).data;
            let tag = (*object).tag as *const u8;
            let row_tag = abap_rt_dyn_row_tag(tag);
            assert_eq!(abap_rt_dyn_kind(row_tag), KIND_STRUCT);
            let line = abap_rt_dyn_table_append_initial(data, tag);
            let handle = std::ptr::read_unaligned(data as *const *mut crate::RtTable);
            assert_eq!(crate::abap_rt_table_count(handle), 1);
            // NR ist NUMC 4: Initialwert '0000'
            assert_eq!(
                read_units(line, 4),
                "0000".encode_utf16().collect::<Vec<_>>()
            );
            abap_rt_dyn_clear(data, tag);
            assert_eq!(crate::abap_rt_table_count(handle), 0);
            assert!(abap_rt_dyn_row_tag(row_tag).is_null());
        }
    }

    #[test]
    fn sized_builtin_types() {
        assert_eq!(sized("C", 37, -1), Some(TypeDesc::Char { len: 37 }));
        assert_eq!(sized("n ", -1, -1), Some(TypeDesc::Num { len: 1 }));
        assert_eq!(
            sized("p", 5, 2),
            Some(TypeDesc::Dec {
                digits: 9,
                scale: 2
            })
        );
        assert_eq!(
            sized("p", -1, -1),
            Some(TypeDesc::Dec {
                digits: 15,
                scale: 0
            })
        );
        assert_eq!(sized("i", 4, -1), None);
        assert_eq!(sized("c", 0, -1), None);
        assert_eq!(sized("c", 3, 1), None);
        assert_eq!(sized("p", 17, -1), None);
        assert_eq!(sized("p", 1, 2), None);
    }

    #[test]
    fn shapes_from_the_codegen_create_references_and_structures() {
        let json = b"{\"kind\":\"ref\",\"target\":\"lcl_a\"}";
        // SAFETY: Konstante bis Programmende; Datenobjekt aus `allocate`.
        unsafe {
            let object = abap_rt_data_create_shape(json.as_ptr(), json.len() as u64);
            let tag = (*object).tag as *const u8;
            assert_eq!(abap_rt_dyn_kind(tag), KIND_REF);
            assert!(std::ptr::read_unaligned((*object).data as *const *mut u8).is_null());
            assert_eq!(runtime_tag(tag).unwrap().label(), "REF TO LCL_A");
        }
    }

    #[test]
    fn table_shapes_compare_their_rows() {
        let a = TypeDesc::Table {
            row: Box::new(TypeDesc::Char { len: 3 }),
        };
        let b = TypeDesc::Table {
            row: Box::new(TypeDesc::Char { len: 4 }),
        };
        assert!(same_shape(&a, &a.clone()));
        assert!(!same_shape(&a, &b));
    }

    #[test]
    fn component_by_name_position_and_zero() {
        let desc = build(&head()).unwrap();
        let object = allocate(desc);
        let tag = desc as *const RtDesc as *const u8;
        let name: Vec<u16> = "name ".encode_utf16().collect();
        let mut data = std::ptr::null_mut();
        let mut out = std::ptr::null();
        unsafe {
            let base = (*object).data;
            let rc = abap_rt_dyn_component(
                base,
                tag,
                name.as_ptr(),
                name.len() as u64,
                -1,
                &mut data,
                &mut out,
            );
            assert_eq!(rc, COMPONENT_FOUND);
            assert_eq!(data, base.add(16));
            assert_eq!(abap_rt_dyn_kind(out), KIND_CHAR);

            let rc = abap_rt_dyn_component(base, tag, std::ptr::null(), 0, 4, &mut data, &mut out);
            assert_eq!(rc, COMPONENT_FOUND);
            assert_eq!(abap_rt_dyn_kind(out), KIND_INT);

            let rc = abap_rt_dyn_component(base, tag, std::ptr::null(), 0, 0, &mut data, &mut out);
            assert_eq!(rc, COMPONENT_FOUND);
            assert_eq!(data, base);

            let rc = abap_rt_dyn_component(base, tag, std::ptr::null(), 0, 6, &mut data, &mut out);
            assert_eq!(rc, COMPONENT_NOT_FOUND);
            let missing: Vec<u16> = "nope".encode_utf16().collect();
            let rc = abap_rt_dyn_component(base, tag, missing.as_ptr(), 4, -1, &mut data, &mut out);
            assert_eq!(rc, COMPONENT_NOT_FOUND);
        }
    }

    #[test]
    fn component_of_an_elementary_or_codegen_tag_is_no_structure() {
        let int = lookup("i").unwrap().unwrap();
        let object = allocate(int);
        let codegen_tag: [i32; 2] = [4, 26];
        let mut data = std::ptr::null_mut();
        let mut out = std::ptr::null();
        unsafe {
            let rc = abap_rt_dyn_component(
                (*object).data,
                int as *const RtDesc as *const u8,
                std::ptr::null(),
                0,
                1,
                &mut data,
                &mut out,
            );
            assert_eq!(rc, COMPONENT_NO_STRUCTURE);
            let rc = abap_rt_dyn_component(
                (*object).data,
                codegen_tag.as_ptr() as *const u8,
                std::ptr::null(),
                0,
                1,
                &mut data,
                &mut out,
            );
            assert_eq!(rc, COMPONENT_NO_STRUCTURE);
        }
    }

    #[test]
    fn codegen_tags_are_not_runtime_tags() {
        let codegen_tag: [i32; 2] = [2, 10];
        unsafe {
            assert_eq!(abap_rt_dyn_kind(codegen_tag.as_ptr() as *const u8), -1);
            assert_eq!(abap_rt_dyn_kind(std::ptr::null()), -1);
        }
    }

    #[test]
    fn shape_matches_the_codegen_json_regardless_of_offsets_and_name_case() {
        let desc = build(&head()).unwrap();
        let tag = desc as *const RtDesc as *const u8;
        let same = r#"{"kind":"struct","width":99,"components":[
            {"name":"nr","offset":0,"type":{"kind":"num","len":4}},
            {"name":"betrag","offset":0,"type":{"kind":"dec","digits":15,"scale":2}},
            {"name":"name","offset":0,"type":{"kind":"char","len":3}},
            {"name":"menge","offset":0,"type":{"kind":"int4"}},
            {"name":"text","offset":0,"type":{"kind":"str"}}]}"#;
        let other = r#"{"kind":"char","len":4}"#;
        unsafe {
            assert_eq!(
                abap_rt_dyn_matches(tag, same.as_ptr(), same.len() as u64),
                1
            );
            assert_eq!(
                abap_rt_dyn_matches(tag, other.as_ptr(), other.len() as u64),
                0
            );
        }
    }

    #[test]
    fn char_and_numc_of_the_same_length_differ() {
        assert!(!same_shape(
            &TypeDesc::Char { len: 4 },
            &TypeDesc::Num { len: 4 }
        ));
        assert!(same_shape(
            &TypeDesc::Dec {
                digits: 5,
                scale: 2
            },
            &TypeDesc::Dec {
                digits: 5,
                scale: 2
            }
        ));
        assert!(!same_shape(
            &TypeDesc::Dec {
                digits: 5,
                scale: 2
            },
            &TypeDesc::Dec {
                digits: 5,
                scale: 1
            }
        ));
    }

    #[test]
    fn clear_restores_the_initial_value() {
        let num = build(&TypeDesc::Num { len: 3 }).unwrap();
        let object = allocate(num);
        unsafe {
            let data = (*object).data;
            fill_units(data, 3, b'7' as u16);
            abap_rt_dyn_clear(data, num as *const RtDesc as *const u8);
            assert_eq!(
                read_units(data, 3),
                "000".encode_utf16().collect::<Vec<_>>()
            );
        }
    }
}
