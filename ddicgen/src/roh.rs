//! Ausgabe aus Rohdaten eines Zielsystems (FR-030, Stufe 2). Die Eingabe sind Felder und Typen, wie das System sie
//! liefert, nicht die Tabellenbeschreibung von `ddicgen`. `abapc ddic-fetch` nutzt diese Funktionen, damit das
//! abapGit-Format nur an einer Stelle geschrieben wird. Die Ausgabe der Tabellenbeschreibung (`tabl_xml`, `dtel_xml`,
//! `doma_xml`) bleibt unverändert.
//!
//! Die Leser (`abapc`) ignorieren XML-Kommentare. `mit_herkunft` fügt den Herkunftskommentar nach der
//! XML-Deklaration ein.

use std::fmt::Write as _;

use super::xml_rahmen;

/// Feld einer Struktur, wie das System es liefert. Hat das Feld ein Datenelement (`rollname` nicht leer), steht im XML
/// nur das Element. Sonst stehen Datentyp, Länge und Nachkommastellen im Feld.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FeldRoh {
    pub name: String,
    pub schluessel: bool,
    pub rollname: String,
    pub datatype: String,
    pub leng: u32,
    pub decimals: u32,
}

/// Struktur oder Tabelle (TABL). `tabclass` ist die Objektklasse aus dem System (zum Beispiel `TRANSP`, `INTTAB`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TablRoh {
    pub name: String,
    pub tabclass: String,
    pub felder: Vec<FeldRoh>,
}

/// Escape für Textinhalt eines XML-Elements.
fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// TABL-Datei: Kopf (DD02V) und Felder (DD03P). Ein Feld mit Datenelement nennt nur `ROLLNAME`, ein Feld ohne
/// Datenelement nennt `DATATYPE`, `LENG` und bei DEC `DECIMALS`.
pub fn tabl_xml(tabelle: &TablRoh) -> String {
    let mut s = String::new();
    s.push_str("   <DD02V>\n");
    let _ = writeln!(s, "    <TABNAME>{}</TABNAME>", esc(&tabelle.name));
    let _ = writeln!(s, "    <TABCLASS>{}</TABCLASS>", esc(&tabelle.tabclass));
    s.push_str("   </DD02V>\n");
    s.push_str("   <DD03P_TABLE>\n");
    for feld in &tabelle.felder {
        s.push_str("    <DD03P>\n");
        let _ = writeln!(s, "     <FIELDNAME>{}</FIELDNAME>", esc(&feld.name));
        if feld.schluessel {
            s.push_str("     <KEYFLAG>X</KEYFLAG>\n");
        }
        if feld.rollname.is_empty() {
            let _ = writeln!(s, "     <DATATYPE>{}</DATATYPE>", esc(&feld.datatype));
            let _ = writeln!(s, "     <LENG>{:06}</LENG>", feld.leng);
            if feld.datatype == "DEC" {
                let _ = writeln!(s, "     <DECIMALS>{:06}</DECIMALS>", feld.decimals);
            }
        } else {
            let _ = writeln!(s, "     <ROLLNAME>{}</ROLLNAME>", esc(&feld.rollname));
        }
        s.push_str("    </DD03P>\n");
    }
    s.push_str("   </DD03P_TABLE>\n");
    xml_rahmen("LCL_OBJECT_TABL", &s)
}

/// DTEL-Datei: Datenelement mit Domäne (`DOMNAME`) und, wenn das System einen Datentyp liefert, mit Typ, Länge und
/// bei DEC den Nachkommastellen. Der Leser nimmt den Datentyp vor der Domäne.
pub fn dtel_xml(name: &str, domname: &str, datatype: &str, leng: u32, decimals: u32) -> String {
    let mut s = String::new();
    s.push_str("   <DD04V>\n");
    let _ = writeln!(s, "    <ROLLNAME>{}</ROLLNAME>", esc(name));
    if !domname.is_empty() {
        let _ = writeln!(s, "    <DOMNAME>{}</DOMNAME>", esc(domname));
    }
    if !datatype.is_empty() {
        let _ = writeln!(s, "    <DATATYPE>{}</DATATYPE>", esc(datatype));
        let _ = writeln!(s, "    <LENG>{leng:06}</LENG>");
        if datatype == "DEC" {
            let _ = writeln!(s, "    <DECIMALS>{decimals:06}</DECIMALS>");
        }
    }
    s.push_str("   </DD04V>\n");
    xml_rahmen("LCL_OBJECT_DTEL", &s)
}

/// DOMA-Datei: Datentyp, Länge (sechs Stellen, mit Nullen), bei DEC die Nachkommastellen und die
/// Konvertierungsroutine (`CONVEXIT`), wenn eine gesetzt ist.
pub fn doma_xml(name: &str, datatype: &str, leng: u32, decimals: u32, convexit: &str) -> String {
    let mut s = String::new();
    s.push_str("   <DD01V>\n");
    let _ = writeln!(s, "    <DOMNAME>{}</DOMNAME>", esc(name));
    let _ = writeln!(s, "    <DATATYPE>{}</DATATYPE>", esc(datatype));
    let _ = writeln!(s, "    <LENG>{leng:06}</LENG>");
    if datatype == "DEC" {
        let _ = writeln!(s, "    <DECIMALS>{decimals:06}</DECIMALS>");
    }
    if !convexit.is_empty() {
        let _ = writeln!(s, "    <CONVEXIT>{}</CONVEXIT>", esc(convexit));
    }
    s.push_str("   </DD01V>\n");
    xml_rahmen("LCL_OBJECT_DOMA", &s)
}

/// TTYP-Datei: Tabellentyp mit Zeilentyp, Zeilenart (`S` Struktur) und Zugriffsart (`T` Standard).
pub fn ttyp_xml(name: &str, rowtype: &str, rowkind: &str, accessmode: &str) -> String {
    let mut s = String::new();
    s.push_str("   <DD40V>\n");
    let _ = writeln!(s, "    <TYPENAME>{}</TYPENAME>", esc(name));
    let _ = writeln!(s, "    <ROWTYPE>{}</ROWTYPE>", esc(rowtype));
    let _ = writeln!(s, "    <ROWKIND>{}</ROWKIND>", esc(rowkind));
    let _ = writeln!(s, "    <ACCESSMODE>{}</ACCESSMODE>", esc(accessmode));
    s.push_str("   </DD40V>\n");
    xml_rahmen("LCL_OBJECT_TTYP", &s)
}

/// Fügt einen XML-Kommentar mit der Herkunft nach der XML-Deklaration (erste Zeile) ein. Die Leser ignorieren ihn.
/// Die Zeichenfolge `--` ist in XML-Kommentaren verboten und wird deshalb aufgelöst.
pub fn mit_herkunft(xml: &str, herkunft: &str) -> String {
    let kommentar = herkunft.replace("--", "- -");
    match xml.find('\n') {
        Some(i) => format!("{}\n<!-- {kommentar} -->\n{}", &xml[..i], &xml[i + 1..]),
        None => format!("{xml}\n<!-- {kommentar} -->\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feld(name: &str) -> FeldRoh {
        FeldRoh {
            name: name.to_string(),
            ..FeldRoh::default()
        }
    }

    #[test]
    fn tabl_feld_mit_datenelement_nennt_nur_rollname() {
        let t = TablRoh {
            name: "DFIES".to_string(),
            tabclass: "INTTAB".to_string(),
            felder: vec![FeldRoh {
                rollname: "TABNAME".to_string(),
                schluessel: true,
                ..feld("TABNAME")
            }],
        };
        let xml = tabl_xml(&t);
        assert!(xml.contains("<ROLLNAME>TABNAME</ROLLNAME>"), "{xml}");
        assert!(!xml.contains("<DATATYPE>"), "{xml}");
        assert!(xml.contains("<KEYFLAG>X</KEYFLAG>"));
        assert!(xml.contains("<TABCLASS>INTTAB</TABCLASS>"));
    }

    #[test]
    fn tabl_feld_ohne_datenelement_nennt_typ_laenge_und_stellen() {
        let t = TablRoh {
            name: "ZT".to_string(),
            tabclass: "TRANSP".to_string(),
            felder: vec![
                FeldRoh {
                    datatype: "DEC".to_string(),
                    leng: 15,
                    decimals: 2,
                    ..feld("BETRAG")
                },
                FeldRoh {
                    datatype: "INT4".to_string(),
                    leng: 10,
                    ..feld("ANZAHL")
                },
            ],
        };
        let xml = tabl_xml(&t);
        assert!(xml.contains(
            "<DATATYPE>DEC</DATATYPE>\n     <LENG>000015</LENG>\n     <DECIMALS>000002</DECIMALS>"
        ));
        assert!(xml.contains("<DATATYPE>INT4</DATATYPE>\n     <LENG>000010</LENG>\n    </DD03P>"));
    }

    #[test]
    fn dtel_mit_domaene_und_ohne_datentyp() {
        let xml = dtel_xml("DDOBJNAME", "DDOBJNAME", "", 0, 0);
        assert!(xml.contains("<DOMNAME>DDOBJNAME</DOMNAME>"));
        assert!(!xml.contains("<DATATYPE>"));
        assert!(xml.contains("LCL_OBJECT_DTEL"));
    }

    #[test]
    fn dtel_ohne_domaene_nennt_den_typ() {
        let xml = dtel_xml("ZE_DIREKT", "", "DEC", 9, 3);
        assert!(!xml.contains("<DOMNAME>"));
        assert!(xml.contains("<DATATYPE>DEC</DATATYPE>"));
        assert!(xml.contains("<LENG>000009</LENG>"));
        assert!(xml.contains("<DECIMALS>000003</DECIMALS>"));
    }

    #[test]
    fn doma_mit_konvertierungsroutine() {
        let xml = doma_xml("ZD_KONV", "NUMC", 10, 0, "ALPHA");
        assert!(xml.contains("<DATATYPE>NUMC</DATATYPE>"));
        assert!(xml.contains("<LENG>000010</LENG>"));
        assert!(xml.contains("<CONVEXIT>ALPHA</CONVEXIT>"));
        assert!(!xml.contains("<DECIMALS>"));
    }

    #[test]
    fn doma_ohne_konvertierungsroutine_hat_kein_convexit() {
        let xml = doma_xml("ZD_X", "CHAR", 30, 0, "");
        assert!(!xml.contains("CONVEXIT"));
    }

    #[test]
    fn ttyp_nennt_zeilentyp_und_arten() {
        let xml = ttyp_xml("DFIES_TAB", "DFIES", "S", "T");
        assert!(xml.contains("<TYPENAME>DFIES_TAB</TYPENAME>"));
        assert!(xml.contains("<ROWTYPE>DFIES</ROWTYPE>"));
        assert!(xml.contains("<ROWKIND>S</ROWKIND>"));
        assert!(xml.contains("<ACCESSMODE>T</ACCESSMODE>"));
        assert!(xml.contains("LCL_OBJECT_TTYP"));
    }

    #[test]
    fn herkunft_steht_nach_der_xml_deklaration() {
        let xml = doma_xml("ZD_X", "CHAR", 1, 0, "");
        let mit = mit_herkunft(
            &xml,
            "generated by abapc ddic-fetch from destination h20 on 2026-12-03",
        );
        let zeilen: Vec<&str> = mit.lines().collect();
        assert_eq!(zeilen[0], "<?xml version=\"1.0\" encoding=\"utf-8\"?>");
        assert_eq!(
            zeilen[1],
            "<!-- generated by abapc ddic-fetch from destination h20 on 2026-12-03 -->"
        );
        assert!(zeilen[2].starts_with("<abapGit"));
    }

    #[test]
    fn herkunft_loest_doppelten_strich_auf() {
        let mit = mit_herkunft("<?xml version=\"1.0\"?>\n<x/>\n", "a--b");
        assert!(mit.contains("<!-- a- -b -->"), "{mit}");
    }
}
