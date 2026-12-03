//! Erzeugt aus einer einfachen Tabellenbeschreibung die abapGit-Dateien für TABL, DTEL und DOMA
//! sowie ein SQL-Skript mit `CREATE TABLE`.
//!
//! Eingabeformat (Details in `ddicgen/README.md`): `TABLE <name>` beginnt eine Tabelle, jede weitere
//! Zeile ist ein Feld `<feld> <typ> [länge] [nachkommastellen] [KEY] [ELEMENT <name>]`.
//! `#` leitet einen Kommentar ein.

use std::fmt::{self, Write as _};

pub mod roh;

/// Unterstützte DDIC-Typen. Länge und Nachkommastellen sind beim Parsen bereits geprüft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typ {
    Char(u32),
    Numc(u32),
    Dec { laenge: u32, nachkomma: u32 },
    Dats,
    Tims,
    Int1,
    Int2,
    Int4,
    Int8,
}

impl Typ {
    /// DDIC-Datentyp, wie er in DD01V/DATATYPE steht.
    pub fn datentyp(&self) -> &'static str {
        match self {
            Typ::Char(_) => "CHAR",
            Typ::Numc(_) => "NUMC",
            Typ::Dec { .. } => "DEC",
            Typ::Dats => "DATS",
            Typ::Tims => "TIMS",
            Typ::Int1 => "INT1",
            Typ::Int2 => "INT2",
            Typ::Int4 => "INT4",
            Typ::Int8 => "INT8",
        }
    }

    /// Länge (DD01V/LENG). Feste Typen haben die Standardlänge des DDIC.
    pub fn laenge(&self) -> u32 {
        match *self {
            Typ::Char(n) | Typ::Numc(n) => n,
            Typ::Dec { laenge, .. } => laenge,
            Typ::Dats => 8,
            Typ::Tims => 6,
            Typ::Int1 => 3,
            Typ::Int2 => 5,
            Typ::Int4 => 10,
            Typ::Int8 => 19,
        }
    }

    /// Nachkommastellen (DD01V/DECIMALS). Nur bei DEC vorhanden.
    pub fn nachkomma(&self) -> Option<u32> {
        match *self {
            Typ::Dec { nachkomma, .. } => Some(nachkomma),
            _ => None,
        }
    }

    /// SQL-Typ nach `doc/sql-spezifikation.md`: Ganzzahlen als INTEGER, Zahlen mit fester Genauigkeit,
    /// Zeichen, NUMC, DATS und TIMS als TEXT.
    pub fn sql_typ(&self) -> &'static str {
        match self {
            Typ::Int1 | Typ::Int2 | Typ::Int4 | Typ::Int8 => "INTEGER",
            _ => "TEXT",
        }
    }
}

impl fmt::Display for Typ {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Typ::Char(n) | Typ::Numc(n) => write!(f, "{} {n}", self.datentyp()),
            Typ::Dec { laenge, nachkomma } => write!(f, "DEC {laenge} {nachkomma}"),
            _ => f.write_str(self.datentyp()),
        }
    }
}

/// Fehler mit Zeilennummer der Eingabe (0 = kein Zeilenbezug).
#[derive(Debug, PartialEq, Eq)]
pub struct Fehler {
    pub zeile: usize,
    pub text: String,
}

impl Fehler {
    fn neu(zeile: usize, text: impl Into<String>) -> Self {
        Fehler {
            zeile,
            text: text.into(),
        }
    }
}

impl fmt::Display for Fehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.zeile == 0 {
            f.write_str(&self.text)
        } else {
            write!(f, "line {}: {}", self.zeile, self.text)
        }
    }
}

impl std::error::Error for Fehler {}

/// Ein Feld einer Tabelle. `element` ist der Name des Datenelements (Standard `ZE_<FELD>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feld {
    pub name: String,
    pub typ: Typ,
    pub schluessel: bool,
    pub element: String,
    pub zeile: usize,
}

/// Eine transparente Tabelle mit ihren Feldern in Eingabereihenfolge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tabelle {
    pub name: String,
    pub felder: Vec<Feld>,
    pub zeile: usize,
}

/// Ein Datenelement mit seiner Domäne. Beide heißen nach dem Schema `ZE_`/`ZD_`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub name: String,
    pub domaene: String,
    pub typ: Typ,
    pub zeile: usize,
}

/// Eine zu schreibende Datei: Name relativ zum Zielordner und Inhalt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Datei {
    pub name: String,
    pub inhalt: String,
}

/// Liest die Tabellenbeschreibung und prüft sie. Liefert die Tabellen in Eingabereihenfolge.
pub fn parse(text: &str) -> Result<Vec<Tabelle>, Fehler> {
    let mut tabellen: Vec<Tabelle> = Vec::new();

    for (i, roh) in text.lines().enumerate() {
        let zeile = i + 1;
        let ohne_kommentar = roh.split('#').next().unwrap_or("");
        let tokens: Vec<&str> = ohne_kommentar.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }

        if tokens[0].eq_ignore_ascii_case("TABLE") {
            if tokens.len() != 2 {
                return Err(Fehler::neu(zeile, "expected: TABLE <name>"));
            }
            let name = name_pruefen(tokens[1], 16, zeile, "table name")?;
            if tabellen.iter().any(|t| t.name == name) {
                return Err(Fehler::neu(zeile, format!("table {name} is defined twice")));
            }
            tabellen.push(Tabelle {
                name,
                felder: Vec::new(),
                zeile,
            });
            continue;
        }

        let Some(tabelle) = tabellen.last_mut() else {
            return Err(Fehler::neu(
                zeile,
                "field before the first TABLE line".to_string(),
            ));
        };
        let feld = feld_parsen(&tokens, zeile)?;
        if tabelle.felder.iter().any(|f| f.name == feld.name) {
            return Err(Fehler::neu(
                zeile,
                format!(
                    "field {} is defined twice in table {}",
                    feld.name, tabelle.name
                ),
            ));
        }
        tabelle.felder.push(feld);
    }

    if tabellen.is_empty() {
        return Err(Fehler::neu(0, "no TABLE defined in the input"));
    }
    for tabelle in &tabellen {
        tabelle_pruefen(tabelle)?;
    }
    Ok(tabellen)
}

/// Prüft einen Feldnamen oder Tabellennamen (A-Z, 0-9, `_`, Buchstabe am Anfang) und liefert ihn groß.
fn name_pruefen(roh: &str, max: usize, zeile: usize, was: &str) -> Result<String, Fehler> {
    let name = roh.to_ascii_uppercase();
    let beginnt_mit_buchstabe = name.chars().next().is_some_and(|c| c.is_ascii_uppercase());
    let erlaubt = name
        .chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    if !beginnt_mit_buchstabe || !erlaubt {
        return Err(Fehler::neu(
            zeile,
            format!("invalid {was} '{roh}': use letters, digits and '_', starting with a letter"),
        ));
    }
    if name.len() > max {
        return Err(Fehler::neu(
            zeile,
            format!("{was} {name} is longer than {max} characters"),
        ));
    }
    Ok(name)
}

/// Liest eine Feldzeile: Name, Typ, Typparameter, dann Optionen `KEY` und `ELEMENT <name>`.
fn feld_parsen(tokens: &[&str], zeile: usize) -> Result<Feld, Fehler> {
    if tokens.len() < 2 {
        return Err(Fehler::neu(
            zeile,
            "expected: <field> <type> [length] [decimals] [KEY] [ELEMENT <name>]",
        ));
    }
    let name = name_pruefen(tokens[0], 30, zeile, "field name")?;
    let typname = tokens[1].to_ascii_uppercase();

    // Typparameter: CHAR und NUMC brauchen eine Länge, DEC eine Länge und optional Nachkommastellen.
    let max_zahlen = match typname.as_str() {
        "CHAR" | "NUMC" => 1,
        "DEC" => 2,
        _ => 0,
    };
    let mut rest = &tokens[2..];
    let mut zahlen: Vec<u32> = Vec::new();
    while zahlen.len() < max_zahlen {
        let Some(token) = rest.first() else { break };
        let Ok(n) = token.parse::<u32>() else { break };
        zahlen.push(n);
        rest = &rest[1..];
    }

    let typ = match typname.as_str() {
        "CHAR" | "NUMC" => {
            let Some(&laenge) = zahlen.first() else {
                return Err(Fehler::neu(
                    zeile,
                    format!("{typname} needs a length, for example: {typname} 30"),
                ));
            };
            if !(1..=255).contains(&laenge) {
                return Err(Fehler::neu(
                    zeile,
                    format!("length of {typname} must be 1 to 255, got {laenge}"),
                ));
            }
            if typname == "CHAR" {
                Typ::Char(laenge)
            } else {
                Typ::Numc(laenge)
            }
        }
        "DEC" => {
            let Some(&laenge) = zahlen.first() else {
                return Err(Fehler::neu(
                    zeile,
                    "DEC needs a length and optional decimal places, for example: DEC 15 2",
                ));
            };
            let nachkomma = zahlen.get(1).copied().unwrap_or(0);
            if !(1..=31).contains(&laenge) {
                return Err(Fehler::neu(
                    zeile,
                    format!("length of DEC must be 1 to 31, got {laenge}"),
                ));
            }
            if nachkomma > laenge {
                return Err(Fehler::neu(
                    zeile,
                    format!("decimal places ({nachkomma}) exceed the length ({laenge})"),
                ));
            }
            Typ::Dec { laenge, nachkomma }
        }
        "DATS" => Typ::Dats,
        "TIMS" => Typ::Tims,
        "INT1" => Typ::Int1,
        "INT2" => Typ::Int2,
        "INT4" => Typ::Int4,
        "INT8" => Typ::Int8,
        andere => {
            return Err(Fehler::neu(
                zeile,
                format!(
                    "unknown type '{andere}': supported are CHAR, NUMC, DEC, DATS, TIMS, INT1, INT2, INT4, INT8"
                ),
            ));
        }
    };

    // Optionen nach den Typparametern.
    let mut schluessel = false;
    let mut element: Option<String> = None;
    let mut i = 0;
    while i < rest.len() {
        match rest[i].to_ascii_uppercase().as_str() {
            "KEY" if !schluessel => {
                schluessel = true;
                i += 1;
            }
            "KEY" => {
                return Err(Fehler::neu(zeile, "KEY is given twice"));
            }
            "ELEMENT" if element.is_none() => {
                let Some(roh) = rest.get(i + 1) else {
                    return Err(Fehler::neu(zeile, "ELEMENT needs a data element name"));
                };
                element = Some(name_pruefen(roh, 30, zeile, "data element name")?);
                i += 2;
            }
            "ELEMENT" => {
                return Err(Fehler::neu(zeile, "ELEMENT is given twice"));
            }
            _ => {
                return Err(Fehler::neu(
                    zeile,
                    format!("unexpected '{}': expected KEY or ELEMENT <name>", rest[i]),
                ));
            }
        }
    }

    let element = match element {
        Some(e) => e,
        None => {
            let standard = format!("ZE_{name}");
            if standard.len() > 30 {
                return Err(Fehler::neu(
                    zeile,
                    format!(
                        "field name {name} is too long for the default data element {standard}; use ELEMENT <name>"
                    ),
                ));
            }
            standard
        }
    };

    Ok(Feld {
        name,
        typ,
        schluessel,
        element,
        zeile,
    })
}

/// Regeln je Tabelle: mindestens ein Schlüsselfeld, Schlüsselfelder stehen vorne (wie im ABAP-DDIC).
fn tabelle_pruefen(tabelle: &Tabelle) -> Result<(), Fehler> {
    if tabelle.felder.is_empty() {
        return Err(Fehler::neu(
            tabelle.zeile,
            format!("table {} has no fields", tabelle.name),
        ));
    }
    if !tabelle.felder.iter().any(|f| f.schluessel) {
        return Err(Fehler::neu(
            tabelle.zeile,
            format!("table {} has no KEY field", tabelle.name),
        ));
    }
    let mut erstes_nicht_schluessel: Option<&Feld> = None;
    for feld in &tabelle.felder {
        if feld.schluessel {
            if let Some(nicht) = erstes_nicht_schluessel {
                return Err(Fehler::neu(
                    feld.zeile,
                    format!(
                        "key field {} comes after non-key field {}: key fields must come first",
                        feld.name, nicht.name
                    ),
                ));
            }
        } else if erstes_nicht_schluessel.is_none() {
            erstes_nicht_schluessel = Some(feld);
        }
    }
    Ok(())
}

/// Domänenname zu einem Datenelement: `ZE_X` wird `ZD_X`, sonst wird `ZD_` vorangestellt.
pub fn domaene_fuer(element: &str) -> String {
    match element.strip_prefix("ZE_") {
        Some(rest) => format!("ZD_{rest}"),
        None => format!("ZD_{element}"),
    }
}

/// Sammelt die Datenelemente aller Tabellen. Gleiche Elemente werden einmal erzeugt, dürfen aber in
/// allen Tabellen nur einen Typ haben.
pub fn elemente_sammeln(tabellen: &[Tabelle]) -> Result<Vec<Element>, Fehler> {
    let mut elemente: Vec<Element> = Vec::new();
    for tabelle in tabellen {
        for feld in &tabelle.felder {
            if let Some(bekannt) = elemente.iter().find(|e| e.name == feld.element) {
                if bekannt.typ != feld.typ {
                    return Err(Fehler::neu(
                        feld.zeile,
                        format!(
                            "data element {} is used with different types: {} (line {}) and {} (line {}). Give field {} its own name with ELEMENT <name>",
                            feld.element, bekannt.typ, bekannt.zeile, feld.typ, feld.zeile, feld.name
                        ),
                    ));
                }
                continue;
            }
            let domaene = domaene_fuer(&feld.element);
            if domaene.len() > 30 {
                return Err(Fehler::neu(
                    feld.zeile,
                    format!("domain name {domaene} is longer than 30 characters; use a shorter ELEMENT name"),
                ));
            }
            if let Some(anderes) = elemente.iter().find(|e| e.domaene == domaene) {
                return Err(Fehler::neu(
                    feld.zeile,
                    format!(
                        "data elements {} and {} would both use domain {domaene}",
                        anderes.name, feld.element
                    ),
                ));
            }
            elemente.push(Element {
                name: feld.element.clone(),
                domaene,
                typ: feld.typ,
                zeile: feld.zeile,
            });
        }
    }
    Ok(elemente)
}

/// Schreibt die abapGit-Dateien für alle Tabellen, Datenelemente (DTEL) und Domänen (DOMA).
pub fn abapgit_dateien(tabellen: &[Tabelle], elemente: &[Element]) -> Vec<Datei> {
    let mut dateien = Vec::new();
    for tabelle in tabellen {
        dateien.push(Datei {
            name: format!("{}.tabl.xml", tabelle.name.to_lowercase()),
            inhalt: tabl_xml(tabelle),
        });
    }
    for element in elemente {
        dateien.push(Datei {
            name: format!("{}.dtel.xml", element.name.to_lowercase()),
            inhalt: dtel_xml(element),
        });
        dateien.push(Datei {
            name: format!("{}.doma.xml", element.domaene.to_lowercase()),
            inhalt: doma_xml(element),
        });
    }
    dateien
}

/// Rahmen einer abapGit-XML-Datei. `inhalt` sind die Zeilen unterhalb von `<asx:values>`.
fn xml_rahmen(serializer: &str, inhalt: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<abapGit version=\"v1.0.0\" serializer=\"{serializer}\" serializer_version=\"v1.0.0\">\n \
<asx:abap xmlns:asx=\"http://www.sap.com/abapxml\" version=\"1.0\">\n  \
<asx:values>\n{inhalt}  </asx:values>\n \
</asx:abap>\n\
</abapGit>\n"
    )
}

/// TABL-Datei: Kopf (DD02V) und Felder (DD03P). Schlüsselfelder bekommen `KEYFLAG`.
fn tabl_xml(tabelle: &Tabelle) -> String {
    let mut s = String::new();
    s.push_str("   <DD02V>\n");
    let _ = writeln!(s, "    <TABNAME>{}</TABNAME>", tabelle.name);
    s.push_str("    <DDLANGUAGE>D</DDLANGUAGE>\n");
    s.push_str("    <TABCLASS>TRANSP</TABCLASS>\n");
    s.push_str("   </DD02V>\n");
    s.push_str("   <DD03P_TABLE>\n");
    for feld in &tabelle.felder {
        s.push_str("    <DD03P>\n");
        let _ = writeln!(s, "     <FIELDNAME>{}</FIELDNAME>", feld.name);
        if feld.schluessel {
            s.push_str("     <KEYFLAG>X</KEYFLAG>\n");
        }
        let _ = writeln!(s, "     <ROLLNAME>{}</ROLLNAME>", feld.element);
        s.push_str("    </DD03P>\n");
    }
    s.push_str("   </DD03P_TABLE>\n");
    xml_rahmen("LCL_OBJECT_TABL", &s)
}

/// DTEL-Datei: Datenelement mit Verweis auf die Domäne.
fn dtel_xml(element: &Element) -> String {
    let mut s = String::new();
    s.push_str("   <DD04V>\n");
    let _ = writeln!(s, "    <ROLLNAME>{}</ROLLNAME>", element.name);
    let _ = writeln!(s, "    <DOMNAME>{}</DOMNAME>", element.domaene);
    s.push_str("   </DD04V>\n");
    xml_rahmen("LCL_OBJECT_DTEL", &s)
}

/// DOMA-Datei: Datentyp, Länge (sechs Stellen, mit Nullen) und bei DEC die Nachkommastellen.
fn doma_xml(element: &Element) -> String {
    let typ = element.typ;
    let mut s = String::new();
    s.push_str("   <DD01V>\n");
    let _ = writeln!(s, "    <DOMNAME>{}</DOMNAME>", element.domaene);
    let _ = writeln!(s, "    <DATATYPE>{}</DATATYPE>", typ.datentyp());
    let _ = writeln!(s, "    <LENG>{:06}</LENG>", typ.laenge());
    if let Some(nachkomma) = typ.nachkomma() {
        let _ = writeln!(s, "    <DECIMALS>{nachkomma:06}</DECIMALS>");
    }
    s.push_str("   </DD01V>\n");
    xml_rahmen("LCL_OBJECT_DOMA", &s)
}

/// `CREATE TABLE` für eine Tabelle. Namen klein wie in `poc-*/db.sql`. Alle Spalten `NOT NULL`.
pub fn sql_tabelle(tabelle: &Tabelle) -> String {
    let mut s = format!("CREATE TABLE {} (\n", tabelle.name.to_lowercase());
    for feld in &tabelle.felder {
        let _ = writeln!(
            s,
            "  {} {} NOT NULL,",
            feld.name.to_lowercase(),
            feld.typ.sql_typ()
        );
    }
    let schluessel: Vec<String> = tabelle
        .felder
        .iter()
        .filter(|f| f.schluessel)
        .map(|f| f.name.to_lowercase())
        .collect();
    let _ = writeln!(s, "  PRIMARY KEY ({})", schluessel.join(", "));
    s.push_str(");\n");
    s
}

/// SQL-Skript für alle Tabellen (SQLite-Dialekt, wie in den PoC-Ordnern).
pub fn sql_skript(tabellen: &[Tabelle]) -> String {
    let mut s = String::from("-- Generated by ddicgen. Dialect: SQLite.\n");
    for tabelle in tabellen {
        s.push('\n');
        s.push_str(&sql_tabelle(tabelle));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEISPIEL: &str = "\
# Kunde und Buchung
TABLE zkunde
  KUNNR  INT4 KEY
  NAME   CHAR 30
  UMSATZ DEC 15 2
  BRANCHE CHAR 20 # Freitext

TABLE ZBUCHUNG
  BELEGNR INT4 KEY
  KUNNR   INT4                 # gleiches Element wie in ZKUNDE
  SOLL    CHAR 4 ELEMENT ZE_KONTO
  HABEN   CHAR 4 ELEMENT ZE_KONTO
  BUCHDAT DATS
";

    fn tabellen(text: &str) -> Vec<Tabelle> {
        parse(text).expect("Beispiel muss gültig sein")
    }

    fn fehler(text: &str) -> Fehler {
        parse(text).expect_err("Eingabe muss scheitern")
    }

    #[test]
    fn parst_tabellen_felder_und_standardelemente() {
        let t = tabellen(BEISPIEL);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].name, "ZKUNDE");
        assert_eq!(t[0].felder[0].name, "KUNNR");
        assert!(t[0].felder[0].schluessel);
        assert_eq!(t[0].felder[0].element, "ZE_KUNNR");
        assert_eq!(t[0].felder[1].element, "ZE_NAME");
        assert!(!t[0].felder[1].schluessel);
    }

    #[test]
    fn dec_ohne_nachkommastellen_ist_null() {
        let t = tabellen("TABLE ZT\n  X INT4 KEY\n  BETRAG DEC 15\n");
        assert_eq!(
            t[0].felder[1].typ,
            Typ::Dec {
                laenge: 15,
                nachkomma: 0
            }
        );
        let t = tabellen("TABLE ZT\n  X INT4 KEY\n  BETRAG DEC 15 2\n");
        assert_eq!(
            t[0].felder[1].typ,
            Typ::Dec {
                laenge: 15,
                nachkomma: 2
            }
        );
    }

    #[test]
    fn element_option_und_schluessel_in_beliebiger_reihenfolge() {
        let t = tabellen("TABLE ZT\n  A CHAR 4 ELEMENT ZE_KONTO KEY\n");
        let f = &t[0].felder[0];
        assert!(f.schluessel);
        assert_eq!(f.element, "ZE_KONTO");
    }

    #[test]
    fn gleiches_element_wird_einmal_erzeugt() {
        let t = tabellen(BEISPIEL);
        let e = elemente_sammeln(&t).unwrap();
        let namen: Vec<&str> = e.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(
            namen,
            vec![
                "ZE_KUNNR",
                "ZE_NAME",
                "ZE_UMSATZ",
                "ZE_BRANCHE",
                "ZE_BELEGNR",
                "ZE_KONTO",
                "ZE_BUCHDAT"
            ]
        );
        assert_eq!(e[0].domaene, "ZD_KUNNR");
    }

    #[test]
    fn gleiches_element_mit_anderem_typ_ist_fehler() {
        let t = tabellen(
            "TABLE A\n  X INT4 KEY\n  NAME CHAR 30\nTABLE B\n  Y INT4 KEY\n  NAME CHAR 31\n",
        );
        let err = elemente_sammeln(&t).unwrap_err();
        assert_eq!(err.zeile, 6);
        assert!(err.text.contains("ZE_NAME"), "{err}");
    }

    #[test]
    fn schluessel_muessen_vorne_stehen() {
        let e = fehler("TABLE ZT\n  NAME CHAR 10\n  ID INT4 KEY\n");
        assert_eq!(e.zeile, 3);
        assert!(e.text.contains("must come first"), "{e}");
    }

    #[test]
    fn tabelle_ohne_schluessel_ist_fehler() {
        let e = fehler("TABLE ZT\n  NAME CHAR 10\n");
        assert_eq!(e.zeile, 1);
        assert!(e.text.contains("no KEY field"), "{e}");
    }

    #[test]
    fn unbekannter_typ_nennt_zeile() {
        let e = fehler("TABLE ZT\n  X INT4 KEY\n  Y FLOAT 8\n");
        assert_eq!(e.zeile, 3);
        assert!(e.text.contains("unknown type 'FLOAT'"), "{e}");
    }

    #[test]
    fn feld_vor_table_ist_fehler() {
        let e = fehler("  X KEY INT4\n");
        assert_eq!(e.zeile, 1);
    }

    #[test]
    fn char_braucht_laenge() {
        let e = fehler("TABLE ZT\n  X INT4 KEY\n  NAME CHAR\n");
        assert!(e.text.contains("needs a length"), "{e}");
    }

    #[test]
    fn nachkommastellen_nicht_groesser_als_laenge() {
        let e = fehler("TABLE ZT\n  X INT4 KEY\n  B DEC 3 4\n");
        assert!(e.text.contains("exceed"), "{e}");
    }

    #[test]
    fn name_zu_lang_fuer_standardelement() {
        let lang = "A".repeat(28);
        let e = fehler(&format!("TABLE ZT\n  {lang} CHAR 1 KEY\n"));
        assert!(e.text.contains("too long"), "{e}");
    }

    #[test]
    fn domaene_xml_mit_nachkommastellen() {
        let t = tabellen("TABLE ZT\n  BETRAG DEC 15 2 KEY\n");
        let e = elemente_sammeln(&t).unwrap();
        let xml = doma_xml(&e[0]);
        assert!(xml.contains("<DATATYPE>DEC</DATATYPE>"));
        assert!(xml.contains("<LENG>000015</LENG>"));
        assert!(xml.contains("<DECIMALS>000002</DECIMALS>"));
        assert!(xml.contains("<DOMNAME>ZD_BETRAG</DOMNAME>"));
    }

    #[test]
    fn domaene_xml_ohne_nachkommastellen_bei_chars() {
        let t = tabellen("TABLE ZT\n  NAME CHAR 30 KEY\n");
        let e = elemente_sammeln(&t).unwrap();
        let xml = doma_xml(&e[0]);
        assert!(xml.contains("<LENG>000030</LENG>"));
        assert!(!xml.contains("DECIMALS"));
    }

    #[test]
    fn tabl_xml_markiert_nur_schluessel() {
        let t = tabellen("TABLE ZT\n  A INT4 KEY\n  B CHAR 5\n");
        let xml = tabl_xml(&t[0]);
        assert_eq!(xml.matches("<KEYFLAG>X</KEYFLAG>").count(), 1);
        assert!(xml.contains("<TABNAME>ZT</TABNAME>"));
        assert!(xml.contains("<ROLLNAME>ZE_B</ROLLNAME>"));
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<abapGit"));
    }

    #[test]
    fn sql_tabelle_mit_primaerschluessel() {
        let t = tabellen(
            "TABLE ZKUNDE\n  KUNNR INT4 KEY\n  NAME CHAR 30\n  UMSATZ DEC 15 2\n  BUCHDAT DATS\n",
        );
        assert_eq!(
            sql_tabelle(&t[0]),
            "CREATE TABLE zkunde (\n  kunnr INTEGER NOT NULL,\n  name TEXT NOT NULL,\n  umsatz TEXT NOT NULL,\n  buchdat TEXT NOT NULL,\n  PRIMARY KEY (kunnr)\n);\n"
        );
    }

    #[test]
    fn sql_zusammengesetzter_schluessel() {
        let t = tabellen("TABLE ZB\n  BELEG INT4 KEY\n  POS INT2 KEY\n  TEXT CHAR 10\n");
        assert!(sql_tabelle(&t[0]).contains("PRIMARY KEY (beleg, pos)"));
    }

    #[test]
    fn domaenenname() {
        assert_eq!(domaene_fuer("ZE_KUNNR"), "ZD_KUNNR");
        assert_eq!(domaene_fuer("ZKONTO"), "ZD_ZKONTO");
    }

    #[test]
    fn dateien_je_tabelle_element_und_domaene() {
        let t = tabellen(BEISPIEL);
        let e = elemente_sammeln(&t).unwrap();
        let d = abapgit_dateien(&t, &e);
        let namen: Vec<&str> = d.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(namen[0], "zkunde.tabl.xml");
        assert_eq!(namen[1], "zbuchung.tabl.xml");
        assert!(namen.contains(&"ze_kunnr.dtel.xml"));
        assert!(namen.contains(&"zd_kunnr.doma.xml"));
        assert!(namen.contains(&"ze_konto.dtel.xml"));
        assert!(namen.contains(&"zd_konto.doma.xml"));
        assert_eq!(namen.len(), 2 + 2 * e.len());
    }
}
