//! `abapc ddic-fetch` (FR-030, Stufe 2): holt DDIC-Definitionen und Funktionsschnittstellen aus einem Zielsystem und
//! schreibt abapGit-XML in einen DDIC-Ordner des Projekts. Der Zugriff ist nur lesend. Die Ausgabe ist dieselbe, die
//! `ddic.rs` (TABL, DTEL, DOMA, TTYP) und `fugr_xml.rs` (FUNCTIONS) lesen.
//!
//! Aufbau:
//! - `Metadaten` ist der Lader-Trait. `sap` (Feature `rfc`) liest das System über den Wrapper. Die Tests nutzen eine
//!   Attrappe, damit die Logik ohne System geprüft wird.
//! - `sammeln` holt die Namen mit allen Abhängigkeiten (Datenelemente, Domänen, Zeilentypen, Strukturen) und baut die
//!   Dateien. Jeder Name wird einmal geholt; ein Zyklus endet, weil ein Name vor seinen Abhängigkeiten als erledigt
//!   gilt.
//! - `schreiben` schreibt die Dateien. Ohne `--force` wird vorab geprüft, ob eine Datei schon existiert, dann wird
//!   nichts geschrieben.
//!
//! Festlegungen (siehe FR-030, Stufe 2): Die Quelle der Metadaten ist im Abschnitt `sap` beschrieben. Der Herkunfts-
//! kommentar nennt den Destination-Namen, nicht den Host. Eine Gruppe wird je Datei vollständig geschrieben.

#[cfg(feature = "rfc")]
pub mod sap;

pub mod aufruf;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::Args;
use ddicgen::roh::{doma_xml, dtel_xml, mit_herkunft, tabl_xml, ttyp_xml, FeldRoh, TablRoh};
use ddicgen::Datei;
use fugrgen::{Baustein, Gruppe, Parameter, Richtung};

use crate::ddic;
use crate::fugr_xml::{ParamKind, XmlFunction, XmlParam};
use crate::rfc;
use crate::types::{DirSource, TypeCatalog};

/// Werkzeug-Name im Herkunftskommentar.
pub const WERKZEUG: &str = "abapc ddic-fetch";

/// Höchstlänge eines DDIC-Namens (Tabelle, Feld, Element, Domäne, Typ, Baustein, Parameter).
const MAX_NAME: usize = 30;

/// Optionen von `abapc ddic-fetch`.
#[derive(Debug, Args)]
pub struct Options {
    /// DDIC-Namen: Strukturen und Tabellen (TABL), Datenelemente (DTEL), Tabellentypen (TTYP). Domänen (DOMA) kommen
    /// über die Datenelemente mit.
    #[arg(
        help = "DDIC names: structures and tables (TABL), data elements (DTEL), table types (TTYP). Domains (DOMA) come with the data elements"
    )]
    pub names: Vec<String>,
    /// Funktionsbaustein, dessen Schnittstelle geholt wird. Wiederholbar. Die Datei heißt nach der Funktionsgruppe.
    #[arg(
        long = "function",
        value_name = "NAME",
        help = "Function module whose interface is fetched (repeatable). The file is named after its function group"
    )]
    pub functions: Vec<String>,
    /// DDIC-Ordner des Projekts, in den geschrieben wird. Kein neuer Ordner.
    #[arg(
        long,
        value_name = "DIR",
        help = "Existing DDIC folder of the project to write into. The tool does not create folders"
    )]
    pub out: PathBuf,
    /// Vorhandene Dateien überschreiben. Ohne diese Option bricht das Werkzeug ab, bevor es etwas schreibt.
    #[arg(
        long,
        help = "Overwrite existing files. Without this option the tool stops before it writes anything"
    )]
    pub force: bool,
    /// Destination aus `sapnwrfc.ini` (Standard: Umgebungsvariable ABAPC_RFC_DESTINATION).
    #[arg(
        long,
        value_name = "DEST",
        help = "Destination from sapnwrfc.ini (default: environment variable ABAPC_RFC_DESTINATION)"
    )]
    pub dest: Option<String>,
}

/// Eine Struktur oder Tabelle aus dem System. `tabclass` ist die Objektklasse (TRANSP, INTTAB, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TablQuelle {
    pub tabclass: String,
    pub felder: Vec<FeldRoh>,
}

/// Datenelement (DD04L). `domname` ist leer, wenn das Element einen Datentyp direkt hat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DtelQuelle {
    pub domname: String,
    pub datatype: String,
    pub leng: u32,
    pub decimals: u32,
}

/// Domäne (DD01L).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomaQuelle {
    pub datatype: String,
    pub leng: u32,
    pub decimals: u32,
    pub convexit: String,
}

/// Tabellentyp (DD40L).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TtypQuelle {
    pub rowtype: String,
    pub rowkind: String,
    pub accessmode: String,
}

/// Parameter einer Funktionsschnittstelle. `typ` ist der DDIC-Name (Datenelement, Struktur oder Tabellentyp). `None`,
/// wenn das System keinen DDIC-Namen liefert (zum Beispiel ein eingebauter Typ).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamQuelle {
    pub name: String,
    pub richtung: Richtung,
    pub typ: Option<String>,
    pub optional: bool,
}

/// Schnittstelle eines Funktionsbausteins. `gruppe` ist `None`, wenn das System keine Funktionsgruppe nennt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunktionQuelle {
    pub name: String,
    pub gruppe: Option<String>,
    pub parameter: Vec<ParamQuelle>,
    pub ausnahmen: Vec<String>,
}

/// Lesende Quelle der Metadaten. `Ok(None)`, wenn das System das Objekt nicht kennt. `Err` ist ein Fehler des Zugriffs.
pub trait Metadaten {
    /// Struktur oder Tabelle (DDIF_FIELDINFO_GET).
    fn tabl(&self, name: &str) -> Result<Option<TablQuelle>, String>;
    /// Datenelement (DD04L).
    fn dtel(&self, name: &str) -> Result<Option<DtelQuelle>, String>;
    /// Domäne (DD01L).
    fn doma(&self, name: &str) -> Result<Option<DomaQuelle>, String>;
    /// Tabellentyp (DD40L).
    fn ttyp(&self, name: &str) -> Result<Option<TtypQuelle>, String>;
    /// Schnittstelle eines Funktionsbausteins. Ein unbekannter Baustein ist ein Fehler.
    fn funktion(&self, name: &str) -> Result<FunktionQuelle, String>;
}

/// Ergebnis eines Laufs: die Dateien mit Herkunftskommentar und die Warnungen für die Ausgabe.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Ergebnis {
    pub dateien: Vec<Datei>,
    pub warnungen: Vec<String>,
}

/// Art eines DDIC-Namens. `Fehlt` heißt: das System kennt den Namen als keine dieser Arten (zum Beispiel ein Typ aus
/// einer Typgruppe). Die Referenz bleibt dann in der Datei; der Leser meldet sie erst bei Verwendung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Art {
    Tabl,
    Dtel,
    Ttyp,
    Fehlt,
}

/// Zustand eines Laufs: die Namen, die schon geholt sind, und die Dateien, die entstehen.
#[derive(Default)]
struct Sammlung {
    /// Art der Namen (Kleinbuchstaben), die als Typ eines Parameters oder Zeilentyps aufgelöst wurden.
    arten: BTreeMap<String, Art>,
    tabl_fertig: BTreeSet<String>,
    dtel_fertig: BTreeSet<String>,
    doma_fertig: BTreeSet<String>,
    ttyp_fertig: BTreeSet<String>,
    funktion_fertig: BTreeSet<String>,
    /// Dateiname (klein) zu Inhalt, ohne Herkunftskommentar.
    dateien: BTreeMap<String, String>,
    /// Bausteine in Holreihenfolge: Dateiname der Gruppe (klein), Gruppenname und der Baustein. Die Gruppen entstehen
    /// erst am Ende, weil nicht abbildbare Parameter erst dann bekannt sind (siehe `nicht_abbildbar`).
    bausteine: Vec<(String, String, Baustein)>,
    warnungen: Vec<String>,
}

/// Prüft einen DDIC-Namen (Buchstabe am Anfang, dann Buchstaben, Ziffern und `_`) und liefert ihn groß.
pub fn name_pruefen(roh: &str) -> Result<String, String> {
    let name = roh.trim().to_ascii_uppercase();
    let beginnt_mit_buchstabe = name.chars().next().is_some_and(|c| c.is_ascii_uppercase());
    let erlaubt = name
        .chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    if !beginnt_mit_buchstabe || !erlaubt || name.len() > MAX_NAME {
        return Err(format!(
            "invalid DDIC name '{roh}': use letters, digits and '_', starting with a letter, at most {MAX_NAME} characters"
        ));
    }
    Ok(name)
}

/// Längste Zeile der Bedingung (`OPTIONS-TEXT` von `RFC_READ_TABLE`, 72 Zeichen). Längere Bedingungen lehnt das System
/// mit einem Parserfehler ab.
pub const OPTIONS_ZEILE: usize = 72;

/// Zerlegt eine Bedingung für `RFC_READ_TABLE` in Zeilen von höchstens `OPTIONS_ZEILE` Zeichen. Umbruch nur nach einem
/// Leerzeichen, das am Ende der vorigen Zeile bleibt. So ergibt das Zusammenfügen der Zeilen wieder den Originaltext,
/// egal ob das System die Zeilen mit oder ohne Trennzeichen verbindet.
pub fn bedingung_zeilen(text: &str) -> Result<Vec<String>, String> {
    let mut zeilen: Vec<String> = Vec::new();
    let mut aktuell = String::new();
    for stueck in text.split_inclusive(' ') {
        if aktuell.len() + stueck.len() > OPTIONS_ZEILE && !aktuell.is_empty() {
            zeilen.push(std::mem::take(&mut aktuell));
        }
        if stueck.len() > OPTIONS_ZEILE {
            return Err(format!(
                "condition part is longer than {OPTIONS_ZEILE} characters: {stueck}"
            ));
        }
        aktuell.push_str(stueck);
    }
    if !aktuell.is_empty() {
        zeilen.push(aktuell);
    }
    Ok(zeilen)
}

#[cfg(test)]
mod bedingung_tests {
    use super::*;

    #[test]
    fn kurze_bedingung_bleibt_eine_zeile() {
        let text = "ROLLNAME = 'ZKUNDE' AND AS4LOCAL = 'A' AND AS4VERS = '0000'";
        assert_eq!(bedingung_zeilen(text).unwrap(), vec![text.to_string()]);
    }

    #[test]
    fn lange_bedingung_wird_nach_leerzeichen_geteilt_und_ergibt_zusammen_den_text() {
        // Der Name aus dem Fehlerfall: 73 Zeichen, zu lang für eine OPTIONS-Zeile
        let text = "ROLLNAME = 'BAPI_USER_GET_DETAIL' AND AS4LOCAL = 'A' AND AS4VERS = '0000'";
        let zeilen = bedingung_zeilen(text).unwrap();
        assert!(zeilen.len() >= 2, "{zeilen:?}");
        assert!(
            zeilen.iter().all(|z| z.len() <= OPTIONS_ZEILE),
            "{zeilen:?}"
        );
        assert_eq!(zeilen.concat(), text);
        // Der Umbruch liegt nach einem Leerzeichen, kein Wort wird zerteilt
        assert!(zeilen[..zeilen.len() - 1].iter().all(|z| z.ends_with(' ')));
    }

    #[test]
    fn ein_einzelnes_zu_langes_wort_ist_ein_fehler() {
        let text = format!("ROLLNAME = '{}'", "X".repeat(80));
        assert!(bedingung_zeilen(&text).is_err());
    }
}

/// Prüft den Destination-Namen. Er steht im Herkunftskommentar, deshalb keine Zeichen, die XML nicht erlaubt.
pub fn destination_pruefen(dest: &str) -> Result<(), String> {
    let gueltig = !dest.is_empty()
        && dest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
        && !dest.contains("--")
        && !dest.ends_with('-');
    if gueltig {
        Ok(())
    } else {
        Err(format!(
            "invalid destination name '{dest}': use letters, digits, '_', '.' and single '-'"
        ))
    }
}

/// Herkunftskommentar aller erzeugten Dateien: Werkzeug, Destination (nicht der Host) und Datum.
pub fn herkunft(dest: &str, datum: &str) -> String {
    format!("generated by {WERKZEUG} from destination {dest} on {datum}")
}

/// Datum (UTC) als `JJJJ-MM-TT` aus der Anzahl Tage seit 1970-01-01 (Umrechnung nach Howard Hinnant).
pub fn datum_aus_tagen(tage: i64) -> String {
    let z = tage + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let jahr = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let tag = doy - (153 * mp + 2) / 5 + 1;
    let monat = if mp < 10 { mp + 3 } else { mp - 9 };
    let jahr = if monat <= 2 { jahr + 1 } else { jahr };
    format!("{jahr:04}-{monat:02}-{tag:02}")
}

/// Heutiges Datum (UTC) im Format `JJJJ-MM-TT`.
pub fn heute() -> String {
    let sekunden = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    datum_aus_tagen((sekunden / 86_400) as i64)
}

impl Sammlung {
    /// Holt eine Struktur mit allen Datenelementen ihrer Felder. Liefert `false`, wenn das System sie nicht kennt.
    fn tabl_holen(&mut self, quelle: &dyn Metadaten, name: &str) -> Result<bool, String> {
        let key = name.to_lowercase();
        if self.tabl_fertig.contains(&key) {
            return Ok(true);
        }
        let Some(tabl) = quelle.tabl(name)? else {
            return Ok(false);
        };
        self.tabl_fertig.insert(key.clone());
        for feld in &tabl.felder {
            if feld.name.starts_with('.') {
                return Err(format!(
                    "structure {name} has an INCLUDE ({}), which ddic-fetch does not fetch yet",
                    feld.name
                ));
            }
            if !feld.rollname.is_empty() && !self.dtel_holen(quelle, &feld.rollname)? {
                self.warnen(format!(
                    "{name}-{}: data element {} is not readable in the system; the reference stays in the file",
                    feld.name, feld.rollname
                ));
            }
        }
        let xml = tabl_xml(&TablRoh {
            name: name.to_string(),
            tabclass: tabl.tabclass,
            felder: tabl.felder,
        });
        self.dateien.insert(format!("{key}.tabl.xml"), xml);
        Ok(true)
    }

    /// Holt ein Datenelement und seine Domäne. Liefert `false`, wenn das System das Element nicht kennt.
    fn dtel_holen(&mut self, quelle: &dyn Metadaten, name: &str) -> Result<bool, String> {
        let key = name.to_lowercase();
        if self.dtel_fertig.contains(&key) {
            return Ok(true);
        }
        let Some(dtel) = quelle.dtel(name)? else {
            return Ok(false);
        };
        self.dtel_fertig.insert(key.clone());
        if !dtel.domname.is_empty() {
            self.doma_holen(quelle, &dtel.domname)?;
        }
        let xml = dtel_xml(
            name,
            &dtel.domname,
            &dtel.datatype,
            dtel.leng,
            dtel.decimals,
        );
        self.dateien.insert(format!("{key}.dtel.xml"), xml);
        Ok(true)
    }

    /// Holt eine Domäne. Fehlt sie im System, gibt es eine Warnung; die Referenz im Datenelement bleibt.
    fn doma_holen(&mut self, quelle: &dyn Metadaten, name: &str) -> Result<(), String> {
        let key = name.to_lowercase();
        if self.doma_fertig.contains(&key) {
            return Ok(());
        }
        self.doma_fertig.insert(key.clone());
        let Some(doma) = quelle.doma(name)? else {
            self.warnen(format!(
                "domain {name} is not readable in the system; the reference stays in the file"
            ));
            return Ok(());
        };
        let xml = doma_xml(
            name,
            &doma.datatype,
            doma.leng,
            doma.decimals,
            &doma.convexit,
        );
        self.dateien.insert(format!("{key}.doma.xml"), xml);
        Ok(())
    }

    /// Holt einen Tabellentyp und seinen Zeilentyp. Liefert `false`, wenn das System den Typ nicht kennt.
    fn ttyp_holen(&mut self, quelle: &dyn Metadaten, name: &str) -> Result<bool, String> {
        let key = name.to_lowercase();
        if self.ttyp_fertig.contains(&key) {
            return Ok(true);
        }
        let Some(ttyp) = quelle.ttyp(name)? else {
            return Ok(false);
        };
        self.ttyp_fertig.insert(key.clone());
        if !ttyp.rowtype.is_empty() {
            self.typ(quelle, &ttyp.rowtype)?;
        }
        let xml = ttyp_xml(name, &ttyp.rowtype, &ttyp.rowkind, &ttyp.accessmode);
        self.dateien.insert(format!("{key}.ttyp.xml"), xml);
        Ok(true)
    }

    /// Holt einen DDIC-Namen als Struktur, Datenelement oder Tabellentyp (in dieser Reihenfolge) und liefert seine Art.
    fn typ(&mut self, quelle: &dyn Metadaten, name: &str) -> Result<Art, String> {
        let key = name.to_lowercase();
        if let Some(art) = self.arten.get(&key) {
            return Ok(*art);
        }
        let art = if self.tabl_holen(quelle, name)? {
            Art::Tabl
        } else if self.dtel_holen(quelle, name)? {
            Art::Dtel
        } else if self.ttyp_holen(quelle, name)? {
            Art::Ttyp
        } else {
            self.warnen(format!(
                "{name} is not a structure, data element or table type in the system; the reference stays in the file"
            ));
            Art::Fehlt
        };
        self.arten.insert(key, art);
        Ok(art)
    }

    /// Nimmt eine Warnung auf, wenn sie nicht schon da ist (ein fehlender Name steht sonst mehrfach in der Liste).
    fn warnen(&mut self, text: String) {
        if !self.warnungen.contains(&text) {
            self.warnungen.push(text);
        }
    }

    /// Holt eine Funktionsschnittstelle und trägt den Baustein in seine Gruppe ein.
    fn funktion_holen(&mut self, quelle: &dyn Metadaten, name: &str) -> Result<(), String> {
        let name = name.to_ascii_uppercase();
        if !self.funktion_fertig.insert(name.clone()) {
            return Ok(());
        }
        let funktion = quelle.funktion(&name)?;
        let gruppe_name = match funktion.gruppe.as_deref().filter(|g| !g.is_empty()) {
            Some(g) => g.to_ascii_uppercase(),
            None => {
                self.warnungen.push(format!(
                    "{name}: function group is not readable; the file is named after the function"
                ));
                name.clone()
            }
        };
        let mut parameter = Vec::new();
        for p in &funktion.parameter {
            let Some(typ) = &p.typ else {
                self.warnungen.push(format!(
                    "{name}: parameter {} has no DDIC type name in the system; not written",
                    p.name
                ));
                continue;
            };
            let typ = typ.to_ascii_uppercase();
            let art = self.typ(quelle, &typ)?;
            let struktur = p.richtung == Richtung::Tabellen && art == Art::Tabl;
            // OPTIONAL gilt für IMPORTING und TABLES; bei EXPORTING und CHANGING ist es ohne Wirkung (FR-027).
            let optional = p.optional && p.richtung != Richtung::Exporting;
            parameter.push(Parameter {
                name: p.name.to_ascii_uppercase(),
                richtung: p.richtung,
                typ,
                referenz: false,
                wert: false,
                optional,
                struktur,
                zeile: 0,
            });
        }
        let baustein = Baustein {
            name: name.clone(),
            parameter,
            ausnahmen: funktion
                .ausnahmen
                .iter()
                .map(|a| a.to_ascii_uppercase())
                .collect(),
            zeile: 0,
        };
        let key = format!("{}.fugr.xml", gruppe_name.to_lowercase());
        self.bausteine.push((key, gruppe_name, baustein));
        Ok(())
    }
}

/// Wandelt einen Parameter der Ausgabe in den Parameter der Gruppen-XML des Lesers (`fugr_xml`).
fn xml_parameter(p: &Parameter) -> XmlParam {
    let kind = match p.richtung {
        Richtung::Importing => ParamKind::Importing,
        Richtung::Exporting => ParamKind::Exporting,
        Richtung::Changing => ParamKind::Changing,
        Richtung::Tabellen => ParamKind::Tables,
    };
    let (typ, dbstruct) = if p.struktur {
        (String::new(), p.typ.clone())
    } else {
        (p.typ.clone(), String::new())
    };
    XmlParam {
        kind,
        name: p.name.clone(),
        typ,
        optional: p.optional,
        default: String::new(),
        dbstruct,
        line: 0,
    }
}

/// Entfernt die Parameter, die der Leser nicht abbildet, und nimmt jeweils seine Meldung in die Warnungen auf.
/// Der Leser lehnt eine Schnittstelle ganz ab, wenn ein Parameter nicht passt (FR-031, Verdrahtung RFC). Deshalb
/// wird jeder Parameter einzeln mit demselben Leser geprüft, den `abapc` beim Übersetzen nutzt. So gibt es keine
/// zweite Liste der abbildbaren Typen.
fn ohne_unbrauchbare_parameter(
    baustein: &mut Baustein,
    katalog: &TypeCatalog,
    warnungen: &mut Vec<String>,
) {
    let alle = std::mem::take(&mut baustein.parameter);
    for p in alle {
        let einzeln = XmlFunction {
            name: baustein.name.clone(),
            line: 0,
            params: vec![xml_parameter(&p)],
            exceptions: Vec::new(),
        };
        match rfc::interface_from_catalog(&einzeln, katalog) {
            Ok(_) => baustein.parameter.push(p),
            Err(grund) => warnungen.push(format!(
                "parameter {} is not written, the translator cannot use it: {grund}",
                p.name
            )),
        }
    }
}

/// Holt die Namen mit allen Abhängigkeiten und liefert die Dateien mit Herkunftskommentar.
/// Namen und Funktionen werden vorab geprüft. Ein Name ohne Definition im System ist ein Fehler.
pub fn sammeln(
    quelle: &dyn Metadaten,
    namen: &[String],
    funktionen: &[String],
    herkunft: &str,
) -> Result<Ergebnis, String> {
    let mut samm = Sammlung::default();
    for roh in namen {
        let name = name_pruefen(roh)?;
        // Ein Name, den der Nutzer verlangt, muss im System existieren. Sonst wäre die Datei leer.
        if samm.typ(quelle, &name)? == Art::Fehlt {
            return Err(format!(
                "{name} is not a structure, data element or table type in the system"
            ));
        }
    }
    for roh in funktionen {
        let name = name_pruefen(roh)?;
        samm.funktion_holen(quelle, &name)?;
    }
    let Sammlung {
        dateien: ddic_dateien,
        bausteine,
        mut warnungen,
        ..
    } = samm;
    // Katalog aus den DDIC-Dateien, so wie der Übersetzer sie später liest (ohne Herkunftskommentar, den liest er nicht)
    let vorlage: Vec<(String, String)> = ddic_dateien
        .iter()
        .map(|(name, inhalt)| (name.clone(), inhalt.clone()))
        .collect();
    let katalog = TypeCatalog::new(Box::new(DirSource::new(
        PathBuf::new(),
        ddic::from_files(&vorlage),
    )));
    let mut gruppen: BTreeMap<String, Gruppe> = BTreeMap::new();
    for (key, gruppe_name, mut baustein) in bausteine {
        ohne_unbrauchbare_parameter(&mut baustein, &katalog, &mut warnungen);
        gruppen
            .entry(key)
            .or_insert_with(|| Gruppe {
                name: gruppe_name,
                text: None,
                top: None,
                bausteine: Vec::new(),
                zeile: 0,
            })
            .bausteine
            .push(baustein);
    }
    let mut dateien: Vec<Datei> = ddic_dateien
        .into_iter()
        .map(|(name, inhalt)| Datei {
            name,
            inhalt: mit_herkunft(&inhalt, herkunft),
        })
        .collect();
    for (name, gruppe) in &gruppen {
        dateien.push(Datei {
            name: name.clone(),
            inhalt: mit_herkunft(&fugrgen::fugr_xml(gruppe), herkunft),
        });
    }
    Ok(Ergebnis { dateien, warnungen })
}

/// Schreibt die Dateien in den DDIC-Ordner. Ohne `force` wird vorab geprüft, ob eine Datei schon existiert. Dann
/// wird nichts geschrieben. Liefert die geschriebenen Pfade.
pub fn schreiben(ziel: &Path, dateien: &[Datei], force: bool) -> Result<Vec<PathBuf>, String> {
    if !force {
        for datei in dateien {
            let pfad = ziel.join(&datei.name);
            if pfad.exists() {
                return Err(format!(
                    "{} already exists, use --force to overwrite",
                    pfad.display()
                ));
            }
        }
    }
    // Festlegung des Nutzers (FR-030): in den bestehenden DDIC-Ordner, kein neues Verzeichnis
    if !ziel.is_dir() {
        return Err(format!(
            "DDIC folder {} does not exist; ddic-fetch writes into an existing DDIC folder and creates none",
            ziel.display()
        ));
    }
    let mut geschrieben = Vec::new();
    for datei in dateien {
        let pfad = ziel.join(&datei.name);
        fs::write(&pfad, &datei.inhalt)
            .map_err(|e| format!("cannot write {}: {e}", pfad.display()))?;
        geschrieben.push(pfad);
    }
    Ok(geschrieben)
}

/// Destination aus der Option oder der Umgebungsvariable `ABAPC_RFC_DESTINATION`.
#[cfg(feature = "rfc")]
fn destination_waehlen(option: Option<&str>) -> Result<String, String> {
    let wert = match option {
        Some(d) => Some(d.to_string()),
        None => std::env::var("ABAPC_RFC_DESTINATION").ok(),
    };
    wert.map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty())
        .ok_or_else(|| "no destination: set ABAPC_RFC_DESTINATION or give --dest".to_string())
}

/// Ablauf des Unterbefehls mit einer Quelle. Warnungen gehen nach stderr, die geschriebenen Pfade nach stderr.
#[cfg(feature = "rfc")]
pub fn run(opts: Options) -> Result<(), String> {
    if opts.names.is_empty() && opts.functions.is_empty() {
        return Err("nothing to fetch: give DDIC names or --function <NAME>".to_string());
    }
    let dest = destination_waehlen(opts.dest.as_deref())?;
    destination_pruefen(&dest)?;
    let quelle = sap::SapSource::verbinden(&dest)?;
    let ergebnis = sammeln(
        &quelle,
        &opts.names,
        &opts.functions,
        &herkunft(&dest, &heute()),
    )?;
    for warnung in &ergebnis.warnungen {
        eprintln!("warning: {warnung}");
    }
    for pfad in schreiben(&opts.out, &ergebnis.dateien, opts.force)? {
        eprintln!("wrote {}", pfad.display());
    }
    Ok(())
}

/// Ohne Feature `rfc` ist kein Zugriff auf ein System gebaut.
#[cfg(not(feature = "rfc"))]
pub fn run(opts: Options) -> Result<(), String> {
    let _ = opts;
    Err("ddic-fetch needs abapc built with the rfc feature: cargo build -p abap-compiler --features rfc".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Attrappe der Metadatenquelle. Zählt die Aufrufe je Art.
    #[derive(Default)]
    struct Attrappe {
        tabl: BTreeMap<String, TablQuelle>,
        dtel: BTreeMap<String, DtelQuelle>,
        doma: BTreeMap<String, DomaQuelle>,
        ttyp: BTreeMap<String, TtypQuelle>,
        funktion: BTreeMap<String, FunktionQuelle>,
        dtel_aufrufe: Cell<usize>,
    }

    impl Metadaten for Attrappe {
        fn tabl(&self, name: &str) -> Result<Option<TablQuelle>, String> {
            Ok(self.tabl.get(name).cloned())
        }
        fn dtel(&self, name: &str) -> Result<Option<DtelQuelle>, String> {
            self.dtel_aufrufe.set(self.dtel_aufrufe.get() + 1);
            Ok(self.dtel.get(name).cloned())
        }
        fn doma(&self, name: &str) -> Result<Option<DomaQuelle>, String> {
            Ok(self.doma.get(name).cloned())
        }
        fn ttyp(&self, name: &str) -> Result<Option<TtypQuelle>, String> {
            Ok(self.ttyp.get(name).cloned())
        }
        fn funktion(&self, name: &str) -> Result<FunktionQuelle, String> {
            self.funktion
                .get(name)
                .cloned()
                .ok_or_else(|| format!("function module {name} is not readable"))
        }
    }

    const HERKUNFT: &str = "generated by abapc ddic-fetch from destination TESTDEST on 2026-12-03";

    /// Feld mit Datenelement (`rollname` gesetzt) oder mit direktem Typ.
    fn feld(
        name: &str,
        rollname: &str,
        datatype: &str,
        leng: u32,
        decimals: u32,
        key: bool,
    ) -> FeldRoh {
        FeldRoh {
            name: name.to_string(),
            schluessel: key,
            rollname: rollname.to_string(),
            datatype: datatype.to_string(),
            leng,
            decimals,
        }
    }

    fn dtel(domname: &str, datatype: &str, leng: u32, decimals: u32) -> DtelQuelle {
        DtelQuelle {
            domname: domname.to_string(),
            datatype: datatype.to_string(),
            leng,
            decimals,
        }
    }

    fn doma(datatype: &str, leng: u32, decimals: u32, convexit: &str) -> DomaQuelle {
        DomaQuelle {
            datatype: datatype.to_string(),
            leng,
            decimals,
            convexit: convexit.to_string(),
        }
    }

    /// Struktur ZKUNDE mit allen Typarten: Element über Domäne (NUMC, DEC), direkte Typen (CHAR, DATS, TIMS, INT4).
    fn zkunde_welt() -> Attrappe {
        let mut a = Attrappe::default();
        a.tabl.insert(
            "ZKUNDE".to_string(),
            TablQuelle {
                tabclass: "TRANSP".to_string(),
                felder: vec![
                    feld("KUNNR", "ZKUNNR", "", 0, 0, true),
                    feld("NAME", "", "CHAR", 30, 0, false),
                    feld("UMSATZ", "ZUMSATZ", "", 0, 0, false),
                    feld("BUCHDAT", "", "DATS", 8, 0, false),
                    feld("ZEIT", "", "TIMS", 6, 0, false),
                    feld("ANZAHL", "", "INT4", 10, 0, false),
                    feld("BETRAG", "", "DEC", 15, 2, false),
                ],
            },
        );
        a.dtel
            .insert("ZKUNNR".to_string(), dtel("ZDKUNNR", "", 0, 0));
        a.dtel
            .insert("ZUMSATZ".to_string(), dtel("ZDUMSATZ", "", 0, 0));
        a.doma
            .insert("ZDKUNNR".to_string(), doma("NUMC", 10, 0, "ALPHA"));
        a.doma
            .insert("ZDUMSATZ".to_string(), doma("DEC", 15, 2, ""));
        a
    }

    /// Schreibt die Ergebnisdateien in einen eigenen Ordner, damit der Leser sie wie einen DDIC-Ordner liest.
    fn als_ddic(ergebnis: &Ergebnis) -> Vec<(String, String)> {
        ergebnis
            .dateien
            .iter()
            .map(|d| (d.name.clone(), d.inhalt.clone()))
            .collect()
    }

    fn zkunde_ergebnis() -> Ergebnis {
        // Zuerst nur die Struktur, ihre Elemente kommen über die Abhängigkeiten
        let a = zkunde_welt();
        sammeln(&a, &["zkunde".to_string()], &[], HERKUNFT).unwrap()
    }

    #[test]
    fn rundlauf_erzeugte_xml_ergibt_die_erwarteten_typen() {
        let ergebnis = zkunde_ergebnis();
        let ddic = crate::ddic::from_files(&als_ddic(&ergebnis));
        let zkunde = ddic
            .structs
            .iter()
            .find(|(n, _)| n == "zkunde")
            .expect("zkunde muss gelesen werden");
        let typen: Vec<(String, crate::ddic::DdicType)> = zkunde.1.clone();
        use crate::ddic::DdicType;
        assert_eq!(typen[0], ("kunnr".to_string(), DdicType::Numc(10)));
        assert_eq!(typen[1], ("name".to_string(), DdicType::Char(30)));
        assert_eq!(
            typen[2],
            (
                "umsatz".to_string(),
                DdicType::Packed {
                    bytes: 8,
                    digits: 15,
                    scale: 2
                }
            )
        );
        assert_eq!(typen[3], ("buchdat".to_string(), DdicType::Date));
        assert_eq!(typen[4], ("zeit".to_string(), DdicType::Time));
        assert_eq!(typen[5], ("anzahl".to_string(), DdicType::Int));
        assert_eq!(
            typen[6],
            (
                "betrag".to_string(),
                DdicType::Packed {
                    bytes: 8,
                    digits: 15,
                    scale: 2
                }
            )
        );
    }

    #[test]
    fn rundlauf_compiler_katalog_liest_die_gleichen_typen() {
        use crate::types::{AbapType, DirSource, TypeCatalog};
        let ergebnis = zkunde_ergebnis();
        let ddic = crate::ddic::from_files(&als_ddic(&ergebnis));
        let katalog = TypeCatalog::new(Box::new(DirSource::new(PathBuf::new(), ddic)));
        let komponenten = katalog.components("zkunde").expect("zkunde im Katalog");
        assert_eq!(komponenten[0], ("kunnr".to_string(), AbapType::Num(10)));
        assert_eq!(komponenten[1], ("name".to_string(), AbapType::Char(30)));
        assert_eq!(
            komponenten[2],
            (
                "umsatz".to_string(),
                AbapType::Dec {
                    digits: 15,
                    scale: 2
                }
            )
        );
        assert_eq!(komponenten[3], ("buchdat".to_string(), AbapType::Date));
        assert_eq!(komponenten[4], ("zeit".to_string(), AbapType::Time));
        assert_eq!(komponenten[5], ("anzahl".to_string(), AbapType::Int4));
    }

    #[test]
    fn herkunftskommentar_steht_in_jeder_datei_und_der_leser_ignoriert_ihn() {
        let ergebnis = zkunde_ergebnis();
        assert!(!ergebnis.dateien.is_empty());
        for datei in &ergebnis.dateien {
            assert!(
                datei.inhalt.contains(&format!("<!-- {HERKUNFT} -->")),
                "{}: {}",
                datei.name,
                datei.inhalt
            );
        }
        // Die Leser nehmen den Kommentar nicht als Element oder Wert
        let ddic = crate::ddic::from_files(&als_ddic(&ergebnis));
        assert!(ddic.structs.iter().any(|(n, _)| n == "zkunde"));
        assert!(!ddic.structs.iter().any(|(n, _)| n.contains("generated")));
        let xml = ergebnis
            .dateien
            .iter()
            .find(|d| d.name == "zkunde.tabl.xml")
            .unwrap();
        let funktionen = crate::fugr_xml::read_functions("zkunde.tabl.xml", &xml.inhalt);
        assert!(funktionen.unwrap().is_empty());
    }

    #[test]
    fn dateien_fuer_struktur_element_und_domaene() {
        let ergebnis = zkunde_ergebnis();
        let namen: Vec<&str> = ergebnis.dateien.iter().map(|d| d.name.as_str()).collect();
        assert!(namen.contains(&"zkunde.tabl.xml"));
        assert!(namen.contains(&"zkunnr.dtel.xml"));
        assert!(namen.contains(&"zdkunnr.doma.xml"));
        assert!(namen.contains(&"zumsatz.dtel.xml"));
        assert!(namen.contains(&"zdumsatz.doma.xml"));
        assert_eq!(namen.len(), 5);
    }

    #[test]
    fn konvertierungsroutine_der_domaene_landet_im_xml() {
        let ergebnis = zkunde_ergebnis();
        let ddic = crate::ddic::from_files(&als_ddic(&ergebnis));
        assert!(ddic
            .conversions
            .iter()
            .any(|(elem, routine)| elem == "zkunnr" && routine == "ALPHA"));
    }

    #[test]
    fn element_wird_nur_einmal_geholt() {
        let mut a = Attrappe::default();
        for name in ["ZA", "ZB"] {
            a.tabl.insert(
                name.to_string(),
                TablQuelle {
                    tabclass: "TRANSP".to_string(),
                    felder: vec![feld("KEYF", "ZKUNNR", "", 0, 0, true)],
                },
            );
        }
        a.dtel
            .insert("ZKUNNR".to_string(), dtel("ZDKUNNR", "", 0, 0));
        a.doma
            .insert("ZDKUNNR".to_string(), doma("NUMC", 10, 0, ""));
        let ergebnis = sammeln(&a, &["ZA".to_string(), "ZB".to_string()], &[], HERKUNFT).unwrap();
        assert_eq!(
            a.dtel_aufrufe.get(),
            1,
            "das Element ZKUNNR nur einmal lesen"
        );
        assert_eq!(ergebnis.dateien.len(), 4);
    }

    #[test]
    fn unbekannter_name_ist_fehler_mit_dem_namen() {
        let a = Attrappe::default();
        let fehler = sammeln(&a, &["NOPE".to_string()], &[], HERKUNFT).unwrap_err();
        assert!(fehler.contains("NOPE"), "{fehler}");
        assert!(fehler.contains("not a structure"), "{fehler}");
    }

    #[test]
    fn ungueltiger_name_wird_vor_dem_zugriff_abgelehnt() {
        let a = Attrappe::default();
        let fehler = sammeln(&a, &["A'B".to_string()], &[], HERKUNFT).unwrap_err();
        assert!(fehler.contains("invalid DDIC name"), "{fehler}");
        let lang = "A".repeat(31);
        assert!(sammeln(&a, &[lang], &[], HERKUNFT).is_err());
    }

    #[test]
    fn domaene_fehlt_ist_warnung_und_der_leser_meldet_die_referenz_bei_verwendung() {
        let mut a = Attrappe::default();
        a.tabl.insert(
            "ZT".to_string(),
            TablQuelle {
                tabclass: "TRANSP".to_string(),
                felder: vec![feld("F", "ZE", "", 0, 0, true)],
            },
        );
        a.dtel.insert("ZE".to_string(), dtel("ZD_FEHLT", "", 0, 0));
        let ergebnis = sammeln(&a, &["ZT".to_string()], &[], HERKUNFT).unwrap();
        assert!(
            ergebnis.warnungen.iter().any(|w| w.contains("ZD_FEHLT")),
            "{:?}",
            ergebnis.dateien
        );
        assert!(!ergebnis
            .dateien
            .iter()
            .any(|d| d.name == "zd_fehlt.doma.xml"));
        let ddic = crate::ddic::from_files(&als_ddic(&ergebnis));
        let (_, ze) = ddic
            .elements
            .iter()
            .find(|(n, _)| n == "ze")
            .expect("das Datenelement bleibt in der Datei");
        assert!(
            matches!(ze, crate::ddic::DdicType::Unsupported(grund) if grund.contains("ZD_FEHLT")),
            "{ze:?}"
        );
    }

    #[test]
    fn zeilentyp_ohne_definition_bleibt_als_verweis_mit_warnung() {
        let mut a = Attrappe::default();
        a.ttyp.insert(
            "ZTT".to_string(),
            TtypQuelle {
                rowtype: "DDTYPEDESC".to_string(),
                rowkind: "S".to_string(),
                accessmode: "T".to_string(),
            },
        );
        let ergebnis = sammeln(&a, &["ZTT".to_string()], &[], HERKUNFT).unwrap();
        assert!(ergebnis.warnungen.iter().any(|w| w.contains("DDTYPEDESC")));
        let ddic = crate::ddic::from_files(&als_ddic(&ergebnis));
        assert_eq!(
            ddic.table_types[0].1,
            crate::ddic::TableType::Standard {
                row: "ddtypedesc".to_string()
            }
        );
    }

    #[test]
    fn parameter_mit_unbekanntem_typ_wird_weggelassen_und_gemeldet() {
        let mut a = funktions_welt();
        a.funktion
            .get_mut("DDIF_X")
            .unwrap()
            .parameter
            .push(ParamQuelle {
                name: "IV_X".to_string(),
                richtung: Richtung::Importing,
                typ: Some("ZUNBEKANNT".to_string()),
                optional: false,
            });
        let ergebnis = sammeln(&a, &[], &["DDIF_X".to_string()], HERKUNFT).unwrap();
        assert!(
            ergebnis.warnungen.iter().any(|w| w.contains("IV_X")),
            "{:?}",
            ergebnis.warnungen
        );
        let datei = ergebnis
            .dateien
            .iter()
            .find(|d| d.name == "sdif.fugr.xml")
            .unwrap();
        assert!(!datei.inhalt.contains("IV_X"));
        assert!(datei.inhalt.contains("<PARAMETER>TABNAME</PARAMETER>"));
    }

    #[test]
    fn parameter_mit_raw_typ_wird_weggelassen_und_der_rest_bleibt_nutzbar() {
        // UNICODELG ist FLTP: der Leser bildet FLTP nicht ab (FR-031). Der Parameter würde die ganze Schnittstelle
        // unbrauchbar machen, deshalb fehlt er in der Datei, mit Warnung und Meldung des Lesers.
        let mut a = funktions_welt();
        a.dtel
            .insert("UNICODELG".to_string(), dtel("UNICODELG", "FLTP", 16, 0));
        a.funktion
            .get_mut("DDIF_X")
            .unwrap()
            .parameter
            .push(ParamQuelle {
                name: "UCLEN".to_string(),
                richtung: Richtung::Importing,
                typ: Some("UNICODELG".to_string()),
                optional: true,
            });
        let ergebnis = sammeln(&a, &[], &["DDIF_X".to_string()], HERKUNFT).unwrap();
        let warnung = ergebnis
            .warnungen
            .iter()
            .find(|w| w.contains("UCLEN"))
            .expect("Warnung zu UCLEN");
        assert!(warnung.contains("FLTP"), "{warnung}");
        let datei = ergebnis
            .dateien
            .iter()
            .find(|d| d.name == "sdif.fugr.xml")
            .unwrap();
        assert!(!datei.inhalt.contains("UCLEN"));
        // Die übrige Schnittstelle liest der Leser ohne Fehler
        let funktionen = crate::fugr_xml::read_functions("sdif.fugr.xml", &datei.inhalt).unwrap();
        assert_eq!(funktionen[0].params.len(), 4, "{:?}", funktionen[0].params);
    }

    #[test]
    fn include_wird_abgelehnt_statt_stillschweigend_ausgelassen() {
        let mut a = Attrappe::default();
        a.tabl.insert(
            "ZT".to_string(),
            TablQuelle {
                tabclass: "TRANSP".to_string(),
                felder: vec![feld(".INCLUDE", "", "", 0, 0, true)],
            },
        );
        let fehler = sammeln(&a, &["ZT".to_string()], &[], HERKUNFT).unwrap_err();
        assert!(fehler.contains("INCLUDE"), "{fehler}");
    }

    #[test]
    fn tabellentyp_holt_zeilentyp_und_schreibt_ttyp() {
        let mut a = zkunde_welt();
        a.ttyp.insert(
            "ZTT_KUNDE".to_string(),
            TtypQuelle {
                rowtype: "ZKUNDE".to_string(),
                rowkind: "S".to_string(),
                accessmode: "T".to_string(),
            },
        );
        let ergebnis = sammeln(&a, &["ZTT_KUNDE".to_string()], &[], HERKUNFT).unwrap();
        let namen: Vec<&str> = ergebnis.dateien.iter().map(|d| d.name.as_str()).collect();
        assert!(namen.contains(&"ztt_kunde.ttyp.xml"), "{namen:?}");
        assert!(namen.contains(&"zkunde.tabl.xml"), "{namen:?}");
        let ddic = crate::ddic::from_files(&als_ddic(&ergebnis));
        assert_eq!(
            ddic.table_types[0],
            (
                "ztt_kunde".to_string(),
                crate::ddic::TableType::Standard {
                    row: "zkunde".to_string()
                }
            )
        );
    }

    #[test]
    fn tabellentyp_mit_eigenem_zeilentyp_endet_ohne_schleife() {
        let mut a = Attrappe::default();
        a.ttyp.insert(
            "ZTT".to_string(),
            TtypQuelle {
                rowtype: "ZTT".to_string(),
                rowkind: "S".to_string(),
                accessmode: "T".to_string(),
            },
        );
        let ergebnis = sammeln(&a, &["ZTT".to_string()], &[], HERKUNFT).unwrap();
        assert_eq!(ergebnis.dateien.len(), 1);
    }

    fn baustein_quelle() -> FunktionQuelle {
        FunktionQuelle {
            name: "DDIF_X".to_string(),
            gruppe: Some("SDIF".to_string()),
            parameter: vec![
                ParamQuelle {
                    name: "TABNAME".to_string(),
                    richtung: Richtung::Importing,
                    typ: Some("DDOBJNAME".to_string()),
                    optional: false,
                },
                ParamQuelle {
                    name: "DFIES_WA".to_string(),
                    richtung: Richtung::Exporting,
                    typ: Some("DFIES".to_string()),
                    optional: true,
                },
                ParamQuelle {
                    name: "DFIES_TAB".to_string(),
                    richtung: Richtung::Tabellen,
                    typ: Some("DFIES".to_string()),
                    optional: true,
                },
                ParamQuelle {
                    name: "IT_TT".to_string(),
                    richtung: Richtung::Tabellen,
                    typ: Some("ZTT".to_string()),
                    optional: false,
                },
            ],
            ausnahmen: vec!["INTERNAL_ERROR".to_string(), "NOT_FOUND".to_string()],
        }
    }

    fn funktions_welt() -> Attrappe {
        let mut a = zkunde_welt();
        a.dtel
            .insert("DDOBJNAME".to_string(), dtel("DDOBJNAME", "CHAR", 30, 0));
        a.doma
            .insert("DDOBJNAME".to_string(), doma("CHAR", 30, 0, ""));
        a.tabl.insert(
            "DFIES".to_string(),
            TablQuelle {
                tabclass: "INTTAB".to_string(),
                felder: vec![feld("TABNAME", "", "CHAR", 30, 0, true)],
            },
        );
        a.ttyp.insert(
            "ZTT".to_string(),
            TtypQuelle {
                rowtype: "DFIES".to_string(),
                rowkind: "S".to_string(),
                accessmode: "T".to_string(),
            },
        );
        a.funktion.insert("DDIF_X".to_string(), baustein_quelle());
        a
    }

    #[test]
    fn funktion_schreibt_gruppen_xml_mit_tabellenparameter_und_ausnahmen() {
        let a = funktions_welt();
        let ergebnis = sammeln(&a, &[], &["ddif_x".to_string()], HERKUNFT).unwrap();
        let datei = ergebnis
            .dateien
            .iter()
            .find(|d| d.name == "sdif.fugr.xml")
            .expect("Gruppendatei");
        let bausteine = crate::fugr_xml::read_functions(&datei.name, &datei.inhalt).unwrap();
        assert_eq!(bausteine.len(), 1);
        let f = &bausteine[0];
        assert_eq!(f.name, "DDIF_X");
        assert_eq!(f.exceptions, vec!["INTERNAL_ERROR", "NOT_FOUND"]);
        let tabelle = f
            .params
            .iter()
            .find(|p| p.name == "DFIES_TAB")
            .expect("DFIES_TAB");
        assert_eq!(tabelle.kind, crate::fugr_xml::ParamKind::Tables);
        assert_eq!(tabelle.dbstruct, "DFIES");
        assert!(tabelle.typ.is_empty());
        let it_tt = f.params.iter().find(|p| p.name == "IT_TT").expect("IT_TT");
        assert_eq!(it_tt.typ, "ZTT", "Tabellentyp wird als TYP geschrieben");
        assert!(it_tt.dbstruct.is_empty());
        let import = f
            .params
            .iter()
            .find(|p| p.name == "TABNAME")
            .expect("TABNAME");
        assert_eq!(import.kind, crate::fugr_xml::ParamKind::Importing);
        assert_eq!(import.typ, "DDOBJNAME");
    }

    #[test]
    fn funktion_ohne_ddic_namen_wird_gemeldet_und_die_uebrigen_parameter_bleiben() {
        let mut a = funktions_welt();
        let f = a.funktion.get_mut("DDIF_X").unwrap();
        f.parameter.push(ParamQuelle {
            name: "UCLEN".to_string(),
            richtung: Richtung::Importing,
            typ: None,
            optional: true,
        });
        let ergebnis = sammeln(&a, &[], &["DDIF_X".to_string()], HERKUNFT).unwrap();
        assert!(
            ergebnis.warnungen.iter().any(|w| w.contains("UCLEN")),
            "{:?}",
            ergebnis.warnungen
        );
        let datei = ergebnis
            .dateien
            .iter()
            .find(|d| d.name == "sdif.fugr.xml")
            .unwrap();
        assert!(datei.inhalt.contains("<PARAMETER>TABNAME</PARAMETER>"));
        assert!(!datei.inhalt.contains("UCLEN"));
    }

    #[test]
    fn gruppe_fehlt_nimmt_den_funktionsnamen() {
        let mut a = funktions_welt();
        a.funktion.get_mut("DDIF_X").unwrap().gruppe = None;
        let ergebnis = sammeln(&a, &[], &["DDIF_X".to_string()], HERKUNFT).unwrap();
        assert!(ergebnis.dateien.iter().any(|d| d.name == "ddif_x.fugr.xml"));
        assert!(ergebnis
            .warnungen
            .iter()
            .any(|w| w.contains("function group")));
    }

    #[test]
    fn bausteine_einer_gruppe_stehen_in_einer_datei() {
        let mut a = funktions_welt();
        let mut zweiter = baustein_quelle();
        zweiter.name = "DDIF_Y".to_string();
        zweiter.parameter.clear();
        a.funktion.insert("DDIF_Y".to_string(), zweiter);
        let ergebnis = sammeln(
            &a,
            &[],
            &["DDIF_X".to_string(), "DDIF_Y".to_string()],
            HERKUNFT,
        )
        .unwrap();
        let gruppen: Vec<&Datei> = ergebnis
            .dateien
            .iter()
            .filter(|d| d.name.ends_with(".fugr.xml"))
            .collect();
        assert_eq!(gruppen.len(), 1);
        let bausteine = crate::fugr_xml::read_functions("x", &gruppen[0].inhalt).unwrap();
        let namen: Vec<&str> = bausteine.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(namen, vec!["DDIF_X", "DDIF_Y"]);
    }

    #[test]
    fn schreiben_ohne_force_bricht_vor_dem_schreiben_ab() {
        let ordner = temp_ordner("ohne_force");
        fs::write(ordner.join("zkunde.tabl.xml"), "ALT").unwrap();
        let ergebnis = zkunde_ergebnis();
        let fehler = schreiben(&ordner, &ergebnis.dateien, false).unwrap_err();
        assert!(fehler.contains("already exists"), "{fehler}");
        assert!(!ordner.join("zkunnr.dtel.xml").exists());
        assert_eq!(
            fs::read_to_string(ordner.join("zkunde.tabl.xml")).unwrap(),
            "ALT"
        );
        let _ = fs::remove_dir_all(&ordner);
    }

    #[test]
    fn schreiben_mit_force_ueberschreibt_und_meldet_pfade() {
        let ordner = temp_ordner("mit_force");
        fs::write(ordner.join("zkunde.tabl.xml"), "ALT").unwrap();
        let ergebnis = zkunde_ergebnis();
        let geschrieben = schreiben(&ordner, &ergebnis.dateien, true).unwrap();
        assert_eq!(geschrieben.len(), ergebnis.dateien.len());
        assert_eq!(
            fs::read_to_string(ordner.join("zkunde.tabl.xml")).unwrap(),
            ergebnis
                .dateien
                .iter()
                .find(|d| d.name == "zkunde.tabl.xml")
                .unwrap()
                .inhalt
        );
        let _ = fs::remove_dir_all(&ordner);
    }

    #[test]
    fn schreiben_in_fehlenden_ordner_bricht_ab_und_legt_keinen_an() {
        let ordner = temp_ordner("fehlend");
        fs::remove_dir_all(&ordner).unwrap();
        let ergebnis = zkunde_ergebnis();
        let fehler = schreiben(&ordner, &ergebnis.dateien, false).unwrap_err();
        assert!(fehler.contains("does not exist"), "{fehler}");
        assert!(!ordner.exists(), "kein neuer Ordner");
    }

    fn temp_ordner(name: &str) -> PathBuf {
        let ordner =
            std::env::temp_dir().join(format!("abapc_ddicfetch_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&ordner);
        fs::create_dir_all(&ordner).unwrap();
        ordner
    }

    #[test]
    fn destination_mit_doppelstrich_und_leerzeichen_wird_abgelehnt() {
        assert!(destination_pruefen("h20").is_ok());
        assert!(destination_pruefen("ABAPC_DEV-1").is_ok());
        assert!(destination_pruefen("a--b").is_err());
        assert!(destination_pruefen("a b").is_err());
        assert!(destination_pruefen("a-").is_err());
        assert!(destination_pruefen("").is_err());
    }

    #[test]
    fn datum_aus_tagen_ist_gregorianisch() {
        assert_eq!(datum_aus_tagen(0), "1970-01-01");
        assert_eq!(datum_aus_tagen(11_017), "2000-03-01");
        assert_eq!(datum_aus_tagen(18_993), "2022-01-01");
    }

    #[test]
    fn name_pruefen_macht_gross_und_lehnt_sonderzeichen_ab() {
        assert_eq!(name_pruefen("zkunde").unwrap(), "ZKUNDE");
        assert_eq!(name_pruefen("A1_B").unwrap(), "A1_B");
        assert!(name_pruefen("1ABC").is_err());
        assert!(name_pruefen("A/B").is_err());
        assert!(name_pruefen("").is_err());
    }

    #[test]
    fn herkunft_nennt_werkzeug_destination_und_datum() {
        assert_eq!(
            herkunft("h20", "2026-12-03"),
            "generated by abapc ddic-fetch from destination h20 on 2026-12-03"
        );
    }
}
