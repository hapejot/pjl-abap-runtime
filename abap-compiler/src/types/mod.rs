//! Zentrales Typ-Modul des Compilers (FR-031, Stufe 1). Das Modul ist noch nicht an Übersetzung, RFC oder Laufzeit
//! angeschlossen; in diesem Schritt ändert sich kein bestehendes Verhalten.
//!
//! Aufbau:
//! - `source`: Lader-Trait `TypeSource` (Rohbeschreibung je Name) und `DirSource` für das DDIC-Verzeichnis des Projekts.
//!   Der Lader ist die einzige Stelle, an der die Herkunft der Daten vorkommt (Datei, System, Cache).
//! - `catalog`: `TypeCatalog` löst Namen über eine Quelle auf, cached Ergebnisse und erkennt Zyklen.
//! - `abap_type`: `AbapType` mit den Kategorien, Längen, Initialwert und Einpassen eines Textes.
//! - `layout`: `Layout` einer flachen Struktur (Versätze in Zeichen).
//! - `error`: `TypeError` mit englischen Meldungen.
//!
//! Offene Punkte (Versätze für Datei und RFC, Domänen, Feldlängen) stehen in FR-031 (O2, O3, O8).

pub mod abap_type;
pub mod catalog;
pub mod error;
pub mod layout;
pub mod source;

pub use abap_type::{AbapType, Value};
pub use catalog::TypeCatalog;
pub use error::TypeError;
pub use layout::{Layout, LayoutField};
pub use source::{DirSource, RawType, TypeSource};
