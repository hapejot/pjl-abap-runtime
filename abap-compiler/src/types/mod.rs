//! Zentrales Typ-Modul des Compilers (FR-031). Die Schnittstellen der Remote-Bausteine aus dem DDIC-Ordner lösen ihre
//! Typen über den Katalog auf (FR-031, Stufe 2, `rfc.rs`). Übersetzung der Anweisungen und Laufzeit nutzen das Modul noch nicht.
//!
//! Aufbau:
//! - `source`: Lader-Trait `TypeSource` (Rohbeschreibung je Name) und `DirSource` für das DDIC-Verzeichnis des Projekts.
//!   Der Lader ist die einzige Stelle, an der die Herkunft der Daten vorkommt (Datei, System, Cache).
//! - `catalog`: `TypeCatalog` löst Namen über eine Quelle auf, cached Ergebnisse und erkennt Zyklen.
//! - `abap_type`: `AbapType` mit den Kategorien, Längen in Zeichen, Initialwert und Einpassen eines Textes.
//! - `layout`: `Layout` einer flachen Struktur (Felder mit Versätzen in Zeichen).
//! - `error`: `TypeError` mit englischen Meldungen.
//! - `embed`: Typtabelle des Projekt-DDIC als JSON für die Laufzeit (FR-030, Stufe 3a). Schreibt das Format aus
//!   `abap_rt::typeinfo`, ohne eigene Definition.
//!
//! Öffentliche Schnittstelle (Übersicht):
//! - Auflösen: `TypeCatalog::new(source)`, `resolve(name)` liefert `AbapType`.
//! - Struktur: `TypeCatalog::layout_of(name)` liefert `Layout`. `Layout::field(name)` findet ein Feld über den Namen
//!   (ohne Beachtung der Groß- und Kleinschreibung), `Layout::fields()`, `Layout::width()`.
//! - Zeile und Tabelle: `TypeCatalog::row_type(name)` liefert bei einer Tabelle den Zeilentyp, bei einer Struktur die
//!   Struktur selbst.
//! - Am Typ: `AbapType::initial()` (Initialwert als `Value`), `AbapType::fit(text)` (Einpassen eines Textes),
//!   `AbapType::char_len()` (Länge in Zeichen, `None` ohne feste Länge), `AbapType::describe()` (Name für Meldungen).
//! - Fehler: `TypeError` mit den Arten `UnknownType`, `Cycle`, `Unsupported`, `NotFlat`, `WrongKind`, `Overflow`,
//!   `NotDigits`, `SplitSurrogate` und `Source` (für den späteren Systemzugriff).
//! - Quellen: `TypeSource` (Trait), `RawType`, `DirSource::open(dir)` für das DDIC-Verzeichnis.
//! - Ohne Layout (für Schnittstellen): `TypeCatalog::kind_of(name)` (`NameKind`), `element_type(name)`,
//!   `components(name)` (Komponenten als Typen, auch ohne Länge in Zeichen) und `table_row(name)` (Zeilentyp-Name).
//!
//! Bytelängen gibt es nicht (FR-031, Festlegung vom 2026-12-03): Die Übergabe an den RFC-Wrapper erfolgt als Text.
//! Offene Punkte (Versätze für Datei und RFC, Domänen, Feldlängen) stehen in FR-031 (O2, O3, O8).

pub mod abap_type;
pub mod catalog;
pub mod embed;
pub mod error;
pub mod layout;
pub mod source;

#[cfg(test)]
mod usage_tests;

pub use abap_type::{AbapType, Value};
pub use catalog::{NameKind, TypeCatalog};
pub use error::TypeError;
pub use layout::{Layout, LayoutField};
pub use source::{DirSource, RawType, TypeSource};
