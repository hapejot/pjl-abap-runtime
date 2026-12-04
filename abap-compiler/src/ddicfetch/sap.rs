//! Lesende Anbindung an das Zielsystem für `ddic-fetch` (FR-030, Stufe 2). Nur Lesezugriffe, keine Schreibaufrufe.
//!
//! Quellen je Art (Remote-Fähigkeit gemessen mit H20, siehe FR-030):
//! - Struktur und Tabelle: `DDIF_FIELDINFO_GET` über `Connection::dd_type` (remote-fähig: ja). Datenelemente und
//!   Tabellentypen liefert der Baustein nicht (Objektart leer).
//! - Datenelement (DD04L), Domäne (DD01L), Tabellentyp (DD40L): `RFC_READ_TABLE` (remote-fähig: ja). `DDIF_DTEL_GET`
//!   ist nicht remote-fähig (Meldung „cannot be called remotely“) und wird deshalb nicht genutzt.
//! - Funktionsschnittstelle: `Connection::interface` des Wrappers (Gruppe über RFC_FUNCTION_SEARCH, Parameter über
//!   RFC_GET_FUNCTION_INTERFACE).
//!
//! Die Remote-Fähigkeit eines Funktionsbausteins wird nicht vorab geprüft. Sie zeigt sich erst beim Aufruf.

use std::collections::BTreeMap;
use std::fmt::Display;

use ddicgen::roh::FeldRoh;
use fugrgen::Richtung;
use librfc_rust::{Connection, ParameterDeclaration, ParameterDirection, Value};

use super::{
    bedingung_zeilen, DomaQuelle, DtelQuelle, FunktionQuelle, Metadaten, ParamQuelle, TablQuelle,
    TtypQuelle,
};

/// Verbindung zur Destination. Alle Zugriffe sind lesend.
pub struct SapSource {
    dest: String,
    conn: Connection,
}

/// Text eines Feldes. Zahlen und andere Werte werden in ihrer Textform gelesen.
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => String::from(s),
        other => other.to_string(),
    }
}

/// Ganze Zahl aus einem Feldwert (NUMC oder INT4).
fn zahl(roh: &str, was: &str) -> Result<u32, String> {
    roh.trim()
        .parse::<u32>()
        .map_err(|_| format!("{was} is not a number: '{roh}'"))
}

/// Richtung eines Parameters aus Sicht des Bausteins (wie im Wrapper).
fn richtung(direction: ParameterDirection) -> Richtung {
    match direction {
        ParameterDirection::Import => Richtung::Importing,
        ParameterDirection::Export => Richtung::Exporting,
        ParameterDirection::Changing => Richtung::Changing,
        ParameterDirection::Table => Richtung::Tabellen,
    }
}

/// DDIC-Name eines Parameters: Datenelement, sonst Struktur oder Tabellentyp. Ein Parameter ohne DDIC-Namen (zum Beispiel
/// ein eingebauter Typ) hat keinen Namen. Ein Feld einer Struktur nennt den Namen des Feldes nicht; dann gilt der
/// Datenelement-Name des Feldes.
fn ddic_name(p: &ParameterDeclaration) -> Option<String> {
    if let Some(element) = p.data_element.as_ref().filter(|e| !e.is_empty()) {
        return Some(element.clone());
    }
    if let Some(name) = p
        .structure
        .as_ref()
        .and_then(|t| t.name.clone())
        .filter(|n| !n.is_empty())
    {
        return Some(name);
    }
    p.dd_table
        .clone()
        .filter(|t| !t.is_empty() && p.dd_field.as_deref().unwrap_or("").is_empty())
}

impl SapSource {
    /// Öffnet die Verbindung zur Destination. Fehler nennen die Destination, nicht den Host.
    pub fn verbinden(dest: &str) -> Result<Self, String> {
        let conn = Connection::new()
            .destination(dest)
            .connect()
            .map_err(|e| format!("destination {dest} is not reachable: {e}"))?;
        Ok(Self {
            dest: dest.to_string(),
            conn,
        })
    }

    fn fehler(&self, was: &str, e: impl Display) -> String {
        format!("{was} failed in destination {}: {e}", self.dest)
    }

    /// Liest höchstens zwei Zeilen einer Tabelle über `RFC_READ_TABLE`. Jede Zeile ist eine Zuordnung von Feldname zu
    /// Wert. Mehr als eine Zeile ist ein Fehler, weil die Bedingungen einen aktiven Eintrag bestimmen.
    fn lesen(
        &self,
        tabelle: &str,
        felder: &[&str],
        bedingung: &str,
    ) -> Result<Vec<BTreeMap<String, String>>, String> {
        let f = self
            .conn
            .function("RFC_READ_TABLE")
            .map_err(|e| self.fehler("RFC_READ_TABLE", e))?;
        let feld_liste: Vec<serde_json::Value> = felder
            .iter()
            .map(|n| serde_json::json!({ "FIELDNAME": n }))
            .collect();
        // Die Bedingung geht in Zeilen von höchstens 72 Zeichen (OPTIONS-TEXT), siehe `bedingung_zeilen`
        let optionen: Vec<serde_json::Value> = bedingung_zeilen(bedingung)?
            .into_iter()
            .map(|zeile| serde_json::json!({ "TEXT": zeile }))
            .collect();
        f.set_parameters(&serde_json::json!({
            "QUERY_TABLE": tabelle,
            "ROWCOUNT": 2,
            "OPTIONS": optionen,
            "FIELDS": feld_liste,
        }))
        .map_err(|e| self.fehler(&format!("RFC_READ_TABLE {tabelle}"), e))?;
        f.execute()
            .map_err(|e| self.fehler(&format!("reading {tabelle}"), e))?;

        // Lage der Felder in der festen Zeile (Name, Versatz, Länge), wie das System sie zurückgibt
        let Value::Table(spalten) = f.get("FIELDS").map_err(|e| self.fehler("FIELDS", e))? else {
            return Err(format!("{tabelle}: FIELDS is not a table"));
        };
        let mut lage: Vec<(String, usize, usize)> = Vec::new();
        for zeile in &spalten {
            if let Value::Structure(s) = zeile {
                let name = s
                    .get("FIELDNAME")
                    .map(|v| text(&v))
                    .map_err(|e| self.fehler("FIELDS-FIELDNAME", e))?;
                let versatz = s
                    .get("OFFSET")
                    .map(|v| text(&v))
                    .map_err(|e| self.fehler("FIELDS-OFFSET", e))?;
                let laenge = s
                    .get("LENGTH")
                    .map(|v| text(&v))
                    .map_err(|e| self.fehler("FIELDS-LENGTH", e))?;
                lage.push((
                    name,
                    zahl(&versatz, "OFFSET")? as usize,
                    zahl(&laenge, "LENGTH")? as usize,
                ));
            }
        }

        let Value::Table(daten) = f.get("DATA").map_err(|e| self.fehler("DATA", e))? else {
            return Err(format!("{tabelle}: DATA is not a table"));
        };
        let mut zeilen = Vec::new();
        for zeile in &daten {
            if let Value::Structure(s) = zeile {
                let wa = s
                    .get("WA")
                    .map(|v| text(&v))
                    .map_err(|e| self.fehler("DATA-WA", e))?;
                let werte: BTreeMap<String, String> = lage
                    .iter()
                    .map(|(name, versatz, laenge)| {
                        let wert: String = wa.chars().skip(*versatz).take(*laenge).collect();
                        (name.clone(), wert.trim().to_string())
                    })
                    .collect();
                zeilen.push(werte);
            }
        }
        if zeilen.len() > 1 {
            return Err(format!(
                "{tabelle}: more than one row for the condition {bedingung}"
            ));
        }
        Ok(zeilen)
    }

    fn dtel_lesen(&self, name: &str) -> Result<Option<DtelQuelle>, String> {
        let zeilen = self.lesen(
            "DD04L",
            &["DOMNAME", "DATATYPE", "LENG", "DECIMALS"],
            &format!("ROLLNAME = '{name}' AND AS4LOCAL = 'A' AND AS4VERS = '0000'"),
        )?;
        let Some(z) = zeilen.first() else {
            return Ok(None);
        };
        Ok(Some(DtelQuelle {
            domname: z["DOMNAME"].clone(),
            datatype: z["DATATYPE"].clone(),
            leng: zahl(&z["LENG"], "DD04L-LENG")?,
            decimals: zahl(&z["DECIMALS"], "DD04L-DECIMALS")?,
        }))
    }

    fn doma_lesen(&self, name: &str) -> Result<Option<DomaQuelle>, String> {
        let zeilen = self.lesen(
            "DD01L",
            &["DATATYPE", "LENG", "DECIMALS", "CONVEXIT"],
            &format!("DOMNAME = '{name}' AND AS4LOCAL = 'A' AND AS4VERS = '0000'"),
        )?;
        let Some(z) = zeilen.first() else {
            return Ok(None);
        };
        Ok(Some(DomaQuelle {
            datatype: z["DATATYPE"].clone(),
            leng: zahl(&z["LENG"], "DD01L-LENG")?,
            decimals: zahl(&z["DECIMALS"], "DD01L-DECIMALS")?,
            convexit: z["CONVEXIT"].clone(),
        }))
    }

    fn ttyp_lesen(&self, name: &str) -> Result<Option<TtypQuelle>, String> {
        let zeilen = self.lesen(
            "DD40L",
            &["ROWTYPE", "ROWKIND", "ACCESSMODE"],
            // DD40L hat keine Spalte AS4VERS (am System gemessen): nur der aktive Stand über AS4LOCAL
            &format!("TYPENAME = '{name}' AND AS4LOCAL = 'A'"),
        )?;
        let Some(z) = zeilen.first() else {
            return Ok(None);
        };
        Ok(Some(TtypQuelle {
            rowtype: z["ROWTYPE"].clone(),
            rowkind: z["ROWKIND"].clone(),
            accessmode: z["ACCESSMODE"].clone(),
        }))
    }
}

impl Metadaten for SapSource {
    fn tabl(&self, name: &str) -> Result<Option<TablQuelle>, String> {
        let typ = self
            .conn
            .dd_type(name)
            .map_err(|e| self.fehler(&format!("DDIF_FIELDINFO_GET {name}"), e))?;
        if typ.object_type.is_empty() {
            return Ok(None);
        }
        let felder = typ
            .fields
            .into_iter()
            .map(|f| FeldRoh {
                name: f.name,
                schluessel: f.key,
                rollname: f.data_element,
                datatype: f.datatype,
                leng: f.length,
                decimals: f.decimals,
            })
            .collect();
        Ok(Some(TablQuelle {
            tabclass: typ.object_type,
            felder,
        }))
    }

    fn dtel(&self, name: &str) -> Result<Option<DtelQuelle>, String> {
        self.dtel_lesen(name)
    }

    fn doma(&self, name: &str) -> Result<Option<DomaQuelle>, String> {
        self.doma_lesen(name)
    }

    fn ttyp(&self, name: &str) -> Result<Option<TtypQuelle>, String> {
        self.ttyp_lesen(name)
    }

    fn funktion(&self, name: &str) -> Result<FunktionQuelle, String> {
        let decl = self
            .conn
            .interface(name)
            .map_err(|e| self.fehler(&format!("function module {name}"), e))?;
        Ok(FunktionQuelle {
            name: decl.name.clone(),
            gruppe: decl.group.clone(),
            parameter: decl
                .parameters
                .iter()
                .map(|p| ParamQuelle {
                    name: p.name.clone(),
                    richtung: richtung(p.direction),
                    typ: ddic_name(p),
                    optional: p.optional,
                })
                .collect(),
            ausnahmen: decl.exceptions.iter().map(|e| e.key.clone()).collect(),
        })
    }
}
