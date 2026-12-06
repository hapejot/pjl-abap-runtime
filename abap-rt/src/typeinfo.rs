//! Typinformation zur Laufzeit (FR-030, Stufe 3a). Die Laufzeit beschreibt einen Typ nach Name: Art, Länge in Zeichen
//! bzw. Stellen, Nachkommastellen, bei Strukturen die Komponenten mit Versatz in Zeichen, bei Tabellen den Zeilentyp.
//!
//! Die Typquelle liegt hinter der Schnittstelle `TypeSource`. Die erste Quelle ist die eingebettete Typtabelle: Der
//! Compiler schreibt alle DDIC-Typen des Projekts als JSON in das Programm, und der Prolog ruft
//! `abap_rt_type_register` auf. Die Beschreibungen sind dort schon aufgelöst; die Laufzeit löst nichts neu auf.
//!
//! Die Ordner-Quelle (`FolderSource`, Stufe 3b) implementiert denselben Trait und liest abapGit-XML aus dem DDIC-Ordner,
//! den die Konfigurationsdatei im Abschnitt `[ddic]` nennt (`sql::config`). Sie wird nach der eingebetteten Tabelle
//! abgefragt und liefert nur Namen, die dort fehlen. Eine ABAP-Anweisung, die diese Beschreibung nutzt, gibt es noch nicht.
//!
//! Längen sind Zeichen (`char`, `num`, `date`, `time`) bzw. Stellen (`dec`, `int4`). Bytelängen gibt es nicht (FR-031).
//!
//! Diagnose: Ist die Umgebungsvariable `ABAPRT_TYPE_INFO=<name>` gesetzt, schreibt das Programm nach der Registrierung die
//! Beschreibung des Typs auf stderr. Ohne die Variable gibt es kein Verhalten.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::ddic;
use crate::sql::config;
use crate::types::{AbapType, DirSource, TypeCatalog, TypeError};

/// Version des Tabellenformats. Der Compiler schreibt sie, die Laufzeit prüft sie.
pub const TABLE_VERSION: u32 = 1;

/// Rückgabecode: erfolgreich.
pub const TYPE_OK: i32 = 0;
/// Rückgabecode: Name ist in keiner Quelle bekannt.
pub const TYPE_NOT_FOUND: i32 = 1;
/// Rückgabecode: Typtabelle ist ungültig (Format, Version, doppelter Name).
pub const TYPE_INVALID_TABLE: i32 = 2;
/// Rückgabecode: Argument ist ungültig (Nullzeiger bei Länge größer 0, Name nicht in UTF-16).
pub const TYPE_INVALID_ARGUMENT: i32 = 3;
/// Rückgabecode: Ausgabepuffer ist zu klein. Die benötigte Länge steht in `out_len`.
pub const TYPE_BUFFER_TOO_SMALL: i32 = 4;
/// Rückgabecode: Eine Quelle ist fehlgeschlagen.
pub const TYPE_SOURCE_ERROR: i32 = 5;

/// Name der Umgebungsvariable für die Diagnose beim Start.
const DIAGNOSE_VAR: &str = "ABAPRT_TYPE_INFO";

/// Länge eines Feldes vom Typ INT4 in Stellen (feste Eigenschaft des eingebauten Typs, wie im Compiler).
const INT4_DIGITS: usize = 10;

/// Beschreibung eines Typs. Die Art steht im Feld `kind` (Kleinbuchstaben im JSON).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum TypeDesc {
    /// Zeichenfeld fester Länge in Zeichen
    Char { len: usize },
    /// Ziffernfeld fester Länge in Stellen
    Num { len: usize },
    /// Datum, 8 Zeichen
    Date,
    /// Uhrzeit, 6 Zeichen
    Time,
    /// Ganzzahl, 10 Stellen
    Int4,
    /// Gepackte Dezimalzahl: Stellen einschließlich Nachkommastellen und Nachkommastellen
    Dec { digits: usize, scale: usize },
    /// Zeichenkette variabler Länge (ohne feste Länge)
    Str,
    /// Flache Struktur: Breite in Zeichen und die Komponenten in Reihenfolge
    Struct {
        width: usize,
        components: Vec<Component>,
    },
    /// Standardtabelle mit ihrem Zeilentyp
    Table { row: Box<TypeDesc> },
    /// Referenz (`TYPE REF TO`): `data` oder der Name einer Klasse oder eines Interfaces in Kleinbuchstaben. Nur für
    /// Typen des Programms (FR-032, Stufe 2); das DDIC liefert keine Referenzen.
    Ref { target: String },
}

impl TypeDesc {
    /// Länge in Zeichen (bei DEC und INT4 in Stellen). `None` für Typen ohne feste Länge (Str, Table).
    pub fn char_len(&self) -> Option<usize> {
        match self {
            TypeDesc::Char { len } | TypeDesc::Num { len } => Some(*len),
            TypeDesc::Date => Some(8),
            TypeDesc::Time => Some(6),
            TypeDesc::Int4 => Some(INT4_DIGITS),
            TypeDesc::Dec { digits, .. } => Some(*digits),
            TypeDesc::Struct { width, .. } => Some(*width),
            TypeDesc::Str | TypeDesc::Table { .. } | TypeDesc::Ref { .. } => None,
        }
    }

    /// Beschreibung eines aufgelösten Typs. `None` für Typen ohne Beschreibung (INT1, INT2, INT8, RAW) und für Strukturen oder
    /// Tabellen, die einen solchen Typ enthalten. Die Abbildung ist Serialisierung, keine Auflösung. Der Compiler
    /// (eingebettete Tabelle) und die Ordner-Quelle nutzen dieselbe Abbildung.
    pub fn from_abap(ty: &AbapType) -> Option<TypeDesc> {
        Some(match ty {
            AbapType::Char(len) => TypeDesc::Char { len: *len },
            AbapType::Num(len) => TypeDesc::Num { len: *len },
            AbapType::Date => TypeDesc::Date,
            AbapType::Time => TypeDesc::Time,
            AbapType::Int4 => TypeDesc::Int4,
            AbapType::Dec { digits, scale } => TypeDesc::Dec {
                digits: *digits,
                scale: *scale,
            },
            AbapType::Str => TypeDesc::Str,
            AbapType::Struct(layout) => {
                let mut components = Vec::with_capacity(layout.fields().len());
                for field in layout.fields() {
                    components.push(Component {
                        name: field.name.clone(),
                        offset: field.offset,
                        ty: TypeDesc::from_abap(&field.ty)?,
                    });
                }
                TypeDesc::Struct {
                    width: layout.width(),
                    components,
                }
            }
            AbapType::Table(row) => TypeDesc::Table {
                row: Box::new(TypeDesc::from_abap(row)?),
            },
            // RAW hat noch keine Beschreibung für dynamische Zugriffe (wie INT1, INT2, INT8).
            AbapType::Int1 | AbapType::Int2 | AbapType::Int8 | AbapType::Raw(_) => return None,
        })
    }
}

/// Komponente einer Struktur. `offset` ist der Versatz in Zeichen ab Beginn der Struktur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
    pub name: String,
    pub offset: usize,
    #[serde(rename = "type")]
    pub ty: TypeDesc,
}

/// Eingebettete Typtabelle des Programms. `types` ist eine Abbildung von Namen in Kleinbuchstaben auf die Beschreibung.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeTable {
    pub version: u32,
    pub types: BTreeMap<String, TypeDesc>,
}

/// Fehler der Typinformation. Die Meldungen sind feste englische Texte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeInfoError {
    /// Die Typtabelle ist kein gültiges JSON oder nicht im erwarteten Format. Der Text ist der Grund.
    InvalidTable(String),
    /// Die Version der Typtabelle ist nicht die erwartete.
    UnsupportedVersion(u32),
    /// Eine Quelle konnte den Namen nicht lesen. Der Text ist der Grund.
    Source(String),
}

impl fmt::Display for TypeInfoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TypeInfoError::InvalidTable(reason) => write!(f, "invalid type table: {reason}"),
            TypeInfoError::UnsupportedVersion(version) => write!(
                f,
                "unsupported type table version {version} (expected {TABLE_VERSION})"
            ),
            TypeInfoError::Source(reason) => write!(f, "type source failed: {reason}"),
        }
    }
}

impl std::error::Error for TypeInfoError {}

/// Quelle für Typbeschreibungen. Der Name ist in Kleinbuchstaben. `Ok(None)`, wenn die Quelle den Namen nicht kennt.
/// Die Quelle weiß nicht, woher die Daten kommen (eingebettet, Ordner).
pub trait TypeSource: Send {
    fn describe(&self, name: &str) -> Result<Option<TypeDesc>, TypeInfoError>;
}

/// Eingebettete Quelle: die Typtabelle, die der Compiler ins Programm geschrieben hat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbeddedSource {
    types: BTreeMap<String, TypeDesc>,
}

impl EmbeddedSource {
    /// Liest die Typtabelle aus ihrem JSON-Text. Prüft die Version und lehnt doppelte Namen ab (auch wenn sie sich nur
    /// in der Groß- und Kleinschreibung unterscheiden).
    pub fn from_json(text: &str) -> Result<EmbeddedSource, TypeInfoError> {
        let table: TypeTable =
            serde_json::from_str(text).map_err(|e| TypeInfoError::InvalidTable(e.to_string()))?;
        EmbeddedSource::from_table(table)
    }

    /// Quelle aus einer bereits gelesenen Tabelle. Gleiche Prüfungen wie bei `from_json`.
    pub fn from_table(table: TypeTable) -> Result<EmbeddedSource, TypeInfoError> {
        if table.version != TABLE_VERSION {
            return Err(TypeInfoError::UnsupportedVersion(table.version));
        }
        let mut types = BTreeMap::new();
        for (name, desc) in table.types {
            let key = name.to_lowercase();
            if types.insert(key.clone(), desc).is_some() {
                return Err(TypeInfoError::InvalidTable(format!(
                    "type '{key}' is defined twice"
                )));
            }
        }
        Ok(EmbeddedSource { types })
    }
}

impl TypeSource for EmbeddedSource {
    fn describe(&self, name: &str) -> Result<Option<TypeDesc>, TypeInfoError> {
        Ok(self.types.get(&name.to_lowercase()).cloned())
    }
}

/// Ordner-Quelle (Stufe 3b): liest abapGit-XML (TABL, DTEL, DOMA, TTYP) aus einem DDIC-Ordner über `ddic::dir_files` und
/// `ddic::from_files`. Auflösung und Cache leistet der Katalog (`types::TypeCatalog`), die Abbildung `TypeDesc::from_abap`.
///
/// Der Ordner wird beim ersten Zugriff gelesen, nicht bei der Erzeugung. Ein fehlender oder kaputter Ordner wirkt damit
/// nur auf Abfragen, die die eingebettete Tabelle nicht beantwortet. Das Ergebnis des Lesens, auch ein Fehler, bleibt
/// gespeichert. Eine Änderung der Dateien wirkt erst in einem neuen Lauf.
pub struct FolderSource {
    dir: PathBuf,
    catalog: OnceCell<Result<TypeCatalog, String>>,
}

impl FolderSource {
    /// Quelle für einen Ordner. Der Ordner wird hier nicht gelesen.
    pub fn new(dir: PathBuf) -> FolderSource {
        FolderSource {
            dir,
            catalog: OnceCell::new(),
        }
    }

    /// Liest den Ordner wie `ddic::load_dir`, prüft aber jede Datei vorab (siehe `check_file`). Fehler nennen den Pfad.
    fn load(dir: &Path) -> Result<TypeCatalog, String> {
        let files = ddic::dir_files(dir)?;
        for (path, text) in &files {
            check_file(path, text)?;
        }
        let loaded = ddic::from_files(&files);
        Ok(TypeCatalog::new(Box::new(DirSource::new(
            dir.to_path_buf(),
            loaded,
        ))))
    }
}

/// Mindestprüfung einer DDIC-Datei des Ordners: Der Kopfblock der Art mit dem Namen muss vorhanden sein. Das fängt
/// abgeschnittene und fremde Dateien ab, die `ddic::from_files` sonst still überliest. Eine vollständige XML-Prüfung gibt
/// es nicht, weil das Projekt keinen XML-Parser hat.
fn check_file(path: &str, text: &str) -> Result<(), String> {
    let (tag, field) = if path.ends_with(".tabl.xml") {
        ("DD02V", "TABNAME")
    } else if path.ends_with(".dtel.xml") {
        ("DD04V", "ROLLNAME")
    } else if path.ends_with(".doma.xml") {
        ("DD01V", "DOMNAME")
    } else if path.ends_with(".ttyp.xml") {
        ("DD40V", "TYPENAME")
    } else {
        // `ddic::dir_files` gibt nur DDIC-Dateien weiter.
        return Ok(());
    };
    let named = ddic::xml_blocks(text, tag)
        .first()
        .and_then(|block| ddic::xml_value(block, field));
    match named {
        Some(_) => Ok(()),
        None => Err(format!(
            "{path}: invalid DDIC file, no {tag} block with {field}"
        )),
    }
}

fn source_error(e: TypeError) -> TypeInfoError {
    TypeInfoError::Source(e.to_string())
}

impl TypeSource for FolderSource {
    fn describe(&self, name: &str) -> Result<Option<TypeDesc>, TypeInfoError> {
        let loaded = self.catalog.get_or_init(|| FolderSource::load(&self.dir));
        let catalog = loaded
            .as_ref()
            .map_err(|reason| TypeInfoError::Source(reason.clone()))?;
        let key = name.to_lowercase();
        if catalog.kind_of(&key).map_err(source_error)?.is_none() {
            return Ok(None);
        }
        // Der Name ist im Ordner, also darf er nicht als „not found“ enden: Ein nicht abbildbarer Typ ist ein Fehler.
        let ty = catalog.resolve(&key).map_err(source_error)?;
        TypeDesc::from_abap(&ty).map(Some).ok_or_else(|| {
            TypeInfoError::Source(format!(
                "type '{key}' has no description in the runtime format"
            ))
        })
    }
}

/// Geordnete Liste von Quellen. Die erste Quelle, die den Namen kennt, gewinnt. Ein Fehler einer Quelle wird
/// weitergereicht und beendet die Suche.
#[derive(Default)]
pub struct Registry {
    sources: Vec<Box<dyn TypeSource>>,
}

impl Registry {
    /// Leere Registry ohne Quellen.
    pub fn new() -> Registry {
        Registry::default()
    }

    /// Hängt eine Quelle hinten an.
    pub fn add(&mut self, source: Box<dyn TypeSource>) {
        self.sources.push(source);
    }

    /// Beschreibung eines Namens. Groß- und Kleinschreibung spielt keine Rolle. `Ok(None)`, wenn keine Quelle ihn kennt.
    pub fn describe(&self, name: &str) -> Result<Option<TypeDesc>, TypeInfoError> {
        let key = name.to_lowercase();
        for source in &self.sources {
            if let Some(desc) = source.describe(&key)? {
                return Ok(Some(desc));
            }
        }
        Ok(None)
    }
}

/// Globale Registry der Laufzeit. Der Prolog des Programms füllt sie über `abap_rt_type_register`.
static REGISTRY: Mutex<Registry> = Mutex::new(Registry {
    sources: Vec::new(),
});

fn registry() -> MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

/// Hängt die eingebettete Typtabelle (JSON-Text) an die globale Registry.
pub fn register_embedded(text: &str) -> Result<(), TypeInfoError> {
    let source = EmbeddedSource::from_json(text)?;
    registry().add(Box::new(source));
    Ok(())
}

/// Zustand der Ordner-Quelle in der globalen Abfrage. `Unread` bis zur ersten Abfrage, die die Konfiguration liest.
enum FolderSlot {
    Unread,
    /// Kein `[ddic]` in der Konfiguration (oder keine Konfigurationsdatei): keine Ordner-Quelle, kein Fehler.
    Off,
    On(Box<FolderSource>),
    /// Die Konfigurationsdatei kann nicht gelesen oder geprüft werden. Der Text ist der Grund.
    Failed(String),
}

static FOLDER: Mutex<FolderSlot> = Mutex::new(FolderSlot::Unread);

fn folder() -> MutexGuard<'static, FolderSlot> {
    FOLDER.lock().unwrap_or_else(|e| e.into_inner())
}

/// Beschreibung eines Namens aus der globalen Abfrage: zuerst die eingebettete Tabelle, dann der Ordner aus dem Abschnitt
/// `[ddic]` der Konfiguration. Die Konfiguration wird bei der ersten Abfrage gelesen, nicht beim Start. So gilt die
/// Ordner-Quelle auch für Programme ohne eingebettete Tabelle. Ein Fehler des Ordners oder der Konfiguration erreicht nur
/// Namen, die die Tabelle nicht kennt.
pub fn describe(name: &str) -> Result<Option<TypeDesc>, TypeInfoError> {
    let embedded = registry().describe(name)?;
    if embedded.is_some() {
        return Ok(embedded);
    }
    let mut slot = folder();
    if matches!(*slot, FolderSlot::Unread) {
        *slot = match config::load_ddic_dir() {
            Ok(Some(dir)) => FolderSlot::On(Box::new(FolderSource::new(dir))),
            Ok(None) => FolderSlot::Off,
            Err(reason) => FolderSlot::Failed(reason),
        };
    }
    match &*slot {
        FolderSlot::On(source) => source.describe(name),
        FolderSlot::Failed(reason) => Err(TypeInfoError::Source(reason.clone())),
        FolderSlot::Unread | FolderSlot::Off => Ok(None),
    }
}

/// JSON-Text einer Beschreibung. Die Serialisierung eines `TypeDesc` schlägt nicht fehl; der Rückfall ist leer.
fn to_json(desc: &TypeDesc) -> String {
    serde_json::to_string(desc).unwrap_or_default()
}

/// Diagnose nach der Registrierung (Umgebungsvariable `ABAPRT_TYPE_INFO`). Ohne Variable geschieht nichts.
fn diagnose() {
    let Some(name) = std::env::var_os(DIAGNOSE_VAR) else {
        return;
    };
    let name = name.to_string_lossy().into_owned();
    match describe(&name) {
        Ok(Some(desc)) => eprintln!("type info '{name}': {}", to_json(&desc)),
        Ok(None) => eprintln!("type info '{name}': not found"),
        Err(e) => eprintln!("type info '{name}': {e}"),
    }
}

/// Registriert die eingebettete Typtabelle des Programms (Prolog von `main`). Der Text ist UTF-8-JSON.
///
/// Rückgabe: `TYPE_OK`, `TYPE_INVALID_TABLE` (Fehler wird auf stderr gemeldet) oder `TYPE_INVALID_ARGUMENT`.
///
/// # Safety
/// `table` zeigt auf `len` Bytes. Bei `len` 0 darf `table` null sein.
#[no_mangle]
pub unsafe extern "C" fn abap_rt_type_register(table: *const u8, len: u64) -> i32 {
    if table.is_null() && len > 0 {
        return TYPE_INVALID_ARGUMENT;
    }
    let bytes: &[u8] = if table.is_null() || len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(table, len as usize)
    };
    let Ok(text) = std::str::from_utf8(bytes) else {
        eprintln!("Runtime error: invalid type table: not UTF-8");
        return TYPE_INVALID_TABLE;
    };
    match register_embedded(text) {
        Ok(()) => {
            diagnose();
            TYPE_OK
        }
        Err(e) => {
            eprintln!("Runtime error: {e}");
            TYPE_INVALID_TABLE
        }
    }
}

/// Beschreibt den Typ `name` (UTF-16) als UTF-8-JSON in den Puffer `buf` (Länge `buf_len`, in Bytes).
///
/// Die Länge des JSON-Textes in Bytes steht in `out_len` (wenn nicht null), auch wenn der Puffer zu klein ist. Dann
/// wird nichts geschrieben und `TYPE_BUFFER_TOO_SMALL` geliefert.
///
/// Rückgabe: `TYPE_OK`, `TYPE_NOT_FOUND`, `TYPE_INVALID_ARGUMENT`, `TYPE_BUFFER_TOO_SMALL` oder `TYPE_SOURCE_ERROR`.
///
/// # Safety
/// `name` zeigt auf `name_len` UTF-16-Einheiten, `buf` auf `buf_len` Bytes, `out_len` auf einen `u64` (oder ist null).
#[no_mangle]
pub unsafe extern "C" fn abap_rt_type_describe(
    name: *const u16,
    name_len: u64,
    buf: *mut u8,
    buf_len: u64,
    out_len: *mut u64,
) -> i32 {
    if name.is_null() && name_len > 0 {
        return TYPE_INVALID_ARGUMENT;
    }
    let units = crate::units(name, name_len);
    let Ok(name) = String::from_utf16(units) else {
        return TYPE_INVALID_ARGUMENT;
    };
    let desc = match describe(&name) {
        Ok(Some(desc)) => desc,
        Ok(None) => return TYPE_NOT_FOUND,
        Err(_) => return TYPE_SOURCE_ERROR,
    };
    let json = to_json(&desc);
    if !out_len.is_null() {
        *out_len = json.len() as u64;
    }
    if (json.len() as u64) > buf_len || (buf.is_null() && !json.is_empty()) {
        return TYPE_BUFFER_TOO_SMALL;
    }
    std::ptr::copy_nonoverlapping(json.as_ptr(), buf, json.len());
    TYPE_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Struktur mit einer Zeichen-, einer Dezimal- und einer Ganzzahlkomponente (Breite 4 + 15 + 10).
    fn sample_struct() -> TypeDesc {
        TypeDesc::Struct {
            width: 29,
            components: vec![
                Component {
                    name: "nr".into(),
                    offset: 0,
                    ty: TypeDesc::Num { len: 4 },
                },
                Component {
                    name: "betrag".into(),
                    offset: 4,
                    ty: TypeDesc::Dec {
                        digits: 15,
                        scale: 2,
                    },
                },
                Component {
                    name: "zaehler".into(),
                    offset: 19,
                    ty: TypeDesc::Int4,
                },
            ],
        }
    }

    /// Tabelle mit den Namen in gemischter Schreibweise, wie sie die Quelle liefern könnte.
    fn sample_table_json() -> String {
        let mut types = BTreeMap::new();
        types.insert("zt_head".to_string(), sample_struct());
        types.insert(
            "zt_items".to_string(),
            TypeDesc::Table {
                row: Box::new(sample_struct()),
            },
        );
        types.insert("zt_name".to_string(), TypeDesc::Char { len: 20 });
        serde_json::to_string(&TypeTable {
            version: TABLE_VERSION,
            types,
        })
        .unwrap()
    }

    #[test]
    fn table_json_uses_kind_tags_and_type_field_for_components() {
        let json = serde_json::to_string(&sample_struct()).unwrap();
        assert_eq!(
            json,
            r#"{"kind":"struct","width":29,"components":[{"name":"nr","offset":0,"type":{"kind":"num","len":4}},{"name":"betrag","offset":4,"type":{"kind":"dec","digits":15,"scale":2}},{"name":"zaehler","offset":19,"type":{"kind":"int4"}}]}"#
        );
    }

    #[test]
    fn embedded_table_round_trips_through_json() {
        let text = sample_table_json();
        let source = EmbeddedSource::from_json(&text).unwrap();
        assert_eq!(source.describe("zt_head").unwrap(), Some(sample_struct()));
        assert_eq!(
            source.describe("zt_items").unwrap(),
            Some(TypeDesc::Table {
                row: Box::new(sample_struct())
            })
        );
        assert_eq!(
            source.describe("zt_name").unwrap(),
            Some(TypeDesc::Char { len: 20 })
        );
    }

    #[test]
    fn table_json_starts_with_version_and_sorted_names() {
        let text = sample_table_json();
        assert!(text.starts_with(r#"{"version":1,"types":{"zt_head":{"kind":"struct""#));
    }

    #[test]
    fn lookup_ignores_case_of_the_name() {
        let source = EmbeddedSource::from_json(&sample_table_json()).unwrap();
        assert_eq!(source.describe("ZT_HEAD").unwrap(), Some(sample_struct()));
        assert_eq!(source.describe("Zt_Head").unwrap(), Some(sample_struct()));
    }

    #[test]
    fn unknown_name_is_none_and_not_an_error() {
        let source = EmbeddedSource::from_json(&sample_table_json()).unwrap();
        assert_eq!(source.describe("zt_missing").unwrap(), None);
    }

    #[test]
    fn table_is_rejected_when_its_version_is_not_the_expected_one() {
        let text = r#"{"version":2,"types":{}}"#;
        assert_eq!(
            EmbeddedSource::from_json(text),
            Err(TypeInfoError::UnsupportedVersion(2))
        );
    }

    #[test]
    fn text_that_is_not_a_table_is_rejected_as_invalid() {
        let err = EmbeddedSource::from_json("[1,2,3]").unwrap_err();
        assert!(matches!(err, TypeInfoError::InvalidTable(_)));
        assert!(err.to_string().starts_with("invalid type table: "));
    }

    #[test]
    fn two_names_that_differ_only_in_case_are_rejected() {
        let text = r#"{"version":1,"types":{"zt":{"kind":"date"},"ZT":{"kind":"time"}}}"#;
        assert_eq!(
            EmbeddedSource::from_json(text),
            Err(TypeInfoError::InvalidTable(
                "type 'zt' is defined twice".into()
            ))
        );
    }

    /// Quelle für die Reihenfolge-Prüfung: liefert immer dieselbe Breite, mit einer Kennung.
    struct Fixed(u64);

    impl TypeSource for Fixed {
        fn describe(&self, name: &str) -> Result<Option<TypeDesc>, TypeInfoError> {
            if name == "zt_x" {
                Ok(Some(TypeDesc::Char {
                    len: self.0 as usize,
                }))
            } else {
                Ok(None)
            }
        }
    }

    /// Quelle, die immer fehlschlägt.
    struct Broken;

    impl TypeSource for Broken {
        fn describe(&self, _name: &str) -> Result<Option<TypeDesc>, TypeInfoError> {
            Err(TypeInfoError::Source("disk gone".into()))
        }
    }

    #[test]
    fn first_source_that_knows_the_name_wins() {
        let mut registry = Registry::new();
        registry.add(Box::new(Fixed(3)));
        registry.add(Box::new(Fixed(7)));
        assert_eq!(
            registry.describe("ZT_X").unwrap(),
            Some(TypeDesc::Char { len: 3 })
        );
    }

    #[test]
    fn later_source_answers_when_the_first_does_not_know_the_name() {
        let mut registry = Registry::new();
        registry.add(Box::new(
            EmbeddedSource::from_json(&sample_table_json()).unwrap(),
        ));
        registry.add(Box::new(Fixed(9)));
        assert_eq!(
            registry.describe("zt_x").unwrap(),
            Some(TypeDesc::Char { len: 9 })
        );
        assert_eq!(registry.describe("zt_none").unwrap(), None);
    }

    #[test]
    fn source_error_stops_the_search_and_is_returned() {
        let mut registry = Registry::new();
        registry.add(Box::new(Broken));
        registry.add(Box::new(Fixed(3)));
        assert_eq!(
            registry.describe("zt_x"),
            Err(TypeInfoError::Source("disk gone".into()))
        );
    }

    #[test]
    fn empty_registry_knows_no_type() {
        assert_eq!(Registry::new().describe("zt_head").unwrap(), None);
    }

    #[test]
    fn char_length_counts_characters_and_digits() {
        assert_eq!(TypeDesc::Char { len: 20 }.char_len(), Some(20));
        assert_eq!(TypeDesc::Num { len: 4 }.char_len(), Some(4));
        assert_eq!(TypeDesc::Date.char_len(), Some(8));
        assert_eq!(TypeDesc::Time.char_len(), Some(6));
        assert_eq!(TypeDesc::Int4.char_len(), Some(10));
        assert_eq!(
            TypeDesc::Dec {
                digits: 15,
                scale: 2
            }
            .char_len(),
            Some(15)
        );
        assert_eq!(sample_struct().char_len(), Some(29));
        assert_eq!(TypeDesc::Str.char_len(), None);
        assert_eq!(
            TypeDesc::Table {
                row: Box::new(sample_struct())
            }
            .char_len(),
            None
        );
    }

    #[test]
    fn c_interface_registers_a_table_and_describes_a_name_into_a_buffer() {
        let text = r#"{"version":1,"types":{"zt_abi_name":{"kind":"char","len":5}}}"#;
        let status = unsafe { abap_rt_type_register(text.as_ptr(), text.len() as u64) };
        assert_eq!(status, TYPE_OK);

        let name: Vec<u16> = "ZT_ABI_NAME".encode_utf16().collect();
        let expected = r#"{"kind":"char","len":5}"#;
        let mut buf = vec![0u8; expected.len()];
        let mut out_len: u64 = 0;
        let status = unsafe {
            abap_rt_type_describe(
                name.as_ptr(),
                name.len() as u64,
                buf.as_mut_ptr(),
                buf.len() as u64,
                &mut out_len,
            )
        };
        assert_eq!(status, TYPE_OK);
        assert_eq!(out_len, expected.len() as u64);
        assert_eq!(&buf, expected.as_bytes());
    }

    #[test]
    fn c_interface_reports_the_needed_size_when_the_buffer_is_too_small() {
        let text = r#"{"version":1,"types":{"zt_abi_small":{"kind":"date"}}}"#;
        assert_eq!(
            unsafe { abap_rt_type_register(text.as_ptr(), text.len() as u64) },
            TYPE_OK
        );
        let name: Vec<u16> = "zt_abi_small".encode_utf16().collect();
        let mut buf = [0u8; 4];
        let mut out_len: u64 = 0;
        let status = unsafe {
            abap_rt_type_describe(
                name.as_ptr(),
                name.len() as u64,
                buf.as_mut_ptr(),
                buf.len() as u64,
                &mut out_len,
            )
        };
        assert_eq!(status, TYPE_BUFFER_TOO_SMALL);
        assert_eq!(out_len, r#"{"kind":"date"}"#.len() as u64);
        assert_eq!(buf, [0u8; 4]);
    }

    #[test]
    fn c_interface_returns_not_found_for_an_unknown_name() {
        let name: Vec<u16> = "zt_abi_nothing_here".encode_utf16().collect();
        let mut buf = [0u8; 8];
        let status = unsafe {
            abap_rt_type_describe(
                name.as_ptr(),
                name.len() as u64,
                buf.as_mut_ptr(),
                buf.len() as u64,
                std::ptr::null_mut(),
            )
        };
        assert_eq!(status, TYPE_NOT_FOUND);
    }

    /// Leerer Ordner im Temp-Verzeichnis, eigen für jeden Test.
    fn fresh_dir(test: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("abap_rt_typeinfo_{}_{test}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("test directory");
        dir
    }

    fn write_file(dir: &Path, file: &str, text: &str) {
        std::fs::write(dir.join(file), text).expect("test file");
    }

    /// Ordner mit der Struktur ZT_HEAD (NR NUMC 4, NAME CHAR 20), dem Datenelement ZT_NR (NUMC 4), dem Tabellentyp
    /// ZT_LINES (Zeilentyp ZT_HEAD) und dem Datenelement ZT_SMALL mit INT2 (nicht abbildbar).
    fn sample_folder(test: &str) -> PathBuf {
        let dir = fresh_dir(test);
        write_file(
            &dir,
            "zt_head.tabl.xml",
            "<DD02V><TABNAME>ZT_HEAD</TABNAME></DD02V><DD03P_TABLE>\
<DD03P><FIELDNAME>NR</FIELDNAME><DATATYPE>NUMC</DATATYPE><LENG>000004</LENG></DD03P>\
<DD03P><FIELDNAME>NAME</FIELDNAME><DATATYPE>CHAR</DATATYPE><LENG>000020</LENG></DD03P>\
</DD03P_TABLE>",
        );
        write_file(
            &dir,
            "zt_nr.dtel.xml",
            "<DD04V><ROLLNAME>ZT_NR</ROLLNAME><DATATYPE>NUMC</DATATYPE><LENG>000004</LENG></DD04V>",
        );
        write_file(
            &dir,
            "zt_lines.ttyp.xml",
            "<DD40V><TYPENAME>ZT_LINES</TYPENAME><ROWTYPE>ZT_HEAD</ROWTYPE><ROWKIND>S</ROWKIND>\
<ACCESSMODE>T</ACCESSMODE></DD40V>",
        );
        write_file(
            &dir,
            "zt_small.dtel.xml",
            "<DD04V><ROLLNAME>ZT_SMALL</ROLLNAME><DATATYPE>INT2</DATATYPE><LENG>000005</LENG></DD04V>",
        );
        dir
    }

    /// Beschreibung von ZT_HEAD aus `sample_folder`: Breite 24, NR bei 0, NAME bei 4.
    fn head_struct() -> TypeDesc {
        TypeDesc::Struct {
            width: 24,
            components: vec![
                Component {
                    name: "nr".into(),
                    offset: 0,
                    ty: TypeDesc::Num { len: 4 },
                },
                Component {
                    name: "name".into(),
                    offset: 4,
                    ty: TypeDesc::Char { len: 20 },
                },
            ],
        }
    }

    /// Eingebettete Quelle mit einem Namen, der dieselbe Form wie der Ordner haben könnte.
    fn embedded_char3() -> EmbeddedSource {
        EmbeddedSource::from_json(r#"{"version":1,"types":{"zt_head":{"kind":"char","len":3}}}"#)
            .unwrap()
    }

    #[test]
    fn folder_source_describes_structure_element_and_table_type_from_the_directory() {
        let source = FolderSource::new(sample_folder("describes"));
        assert_eq!(source.describe("zt_head").unwrap(), Some(head_struct()));
        assert_eq!(
            source.describe("zt_nr").unwrap(),
            Some(TypeDesc::Num { len: 4 })
        );
        assert_eq!(
            source.describe("zt_lines").unwrap(),
            Some(TypeDesc::Table {
                row: Box::new(head_struct())
            })
        );
    }

    #[test]
    fn folder_source_ignores_case_of_the_name() {
        let source = FolderSource::new(sample_folder("case"));
        assert_eq!(source.describe("ZT_HEAD").unwrap(), Some(head_struct()));
    }

    #[test]
    fn folder_source_knows_no_name_that_is_not_in_the_directory() {
        let source = FolderSource::new(sample_folder("unknown"));
        assert_eq!(source.describe("zt_missing").unwrap(), None);
    }

    #[test]
    fn missing_folder_is_an_error_at_the_first_lookup_and_names_the_path() {
        let dir =
            std::env::temp_dir().join(format!("abap_rt_typeinfo_absent_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let source = FolderSource::new(dir.clone());
        let first = source.describe("zt_head").unwrap_err();
        assert!(
            first.to_string().contains(&dir.display().to_string()),
            "{first}"
        );
        // Der Fehler bleibt gespeichert, auch bei der nächsten Abfrage.
        assert_eq!(source.describe("zt_head"), Err(first));
    }

    #[test]
    fn truncated_file_is_an_error_that_names_the_file_for_every_lookup() {
        let dir = sample_folder("truncated");
        write_file(&dir, "zt_bad.tabl.xml", "<DD02V><TABNAME>ZT_BAD");
        let source = FolderSource::new(dir);
        let text = source.describe("zt_head").unwrap_err().to_string();
        assert!(text.contains("zt_bad.tabl.xml"), "{text}");
        assert!(text.contains("no DD02V block with TABNAME"), "{text}");
        assert!(source.describe("zt_nr").is_err());
    }

    #[test]
    fn element_the_runtime_format_cannot_describe_is_an_error_not_not_found() {
        let source = FolderSource::new(sample_folder("int2"));
        let text = source.describe("zt_small").unwrap_err().to_string();
        assert!(text.contains("zt_small"), "{text}");
    }

    #[test]
    fn embedded_source_wins_over_the_folder_with_the_same_name() {
        let mut registry = Registry::new();
        registry.add(Box::new(embedded_char3()));
        registry.add(Box::new(FolderSource::new(sample_folder("precedence"))));
        assert_eq!(
            registry.describe("ZT_HEAD").unwrap(),
            Some(TypeDesc::Char { len: 3 })
        );
    }

    #[test]
    fn folder_adds_the_names_the_embedded_table_lacks() {
        let embedded =
            EmbeddedSource::from_json(r#"{"version":1,"types":{"zt_other":{"kind":"date"}}}"#)
                .unwrap();
        let mut registry = Registry::new();
        registry.add(Box::new(embedded));
        registry.add(Box::new(FolderSource::new(sample_folder("adds"))));
        assert_eq!(
            registry.describe("zt_nr").unwrap(),
            Some(TypeDesc::Num { len: 4 })
        );
        assert_eq!(registry.describe("zt_other").unwrap(), Some(TypeDesc::Date));
    }

    #[test]
    fn broken_folder_is_not_asked_for_a_name_the_embedded_table_knows() {
        let dir = sample_folder("broken_behind_table");
        write_file(&dir, "zt_bad.tabl.xml", "<DD02V><TABNAME>ZT_BAD");
        let mut registry = Registry::new();
        registry.add(Box::new(embedded_char3()));
        registry.add(Box::new(FolderSource::new(dir)));
        assert_eq!(
            registry.describe("zt_head").unwrap(),
            Some(TypeDesc::Char { len: 3 })
        );
        assert!(registry.describe("zt_nr").is_err());
    }

    #[test]
    fn c_interface_rejects_a_null_table_with_a_length_and_invalid_text() {
        assert_eq!(
            unsafe { abap_rt_type_register(std::ptr::null(), 5) },
            TYPE_INVALID_ARGUMENT
        );
        let text = b"not json";
        assert_eq!(
            unsafe { abap_rt_type_register(text.as_ptr(), text.len() as u64) },
            TYPE_INVALID_TABLE
        );
    }
}
