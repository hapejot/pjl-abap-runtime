//! `abapc rfc-call` (FR-030): liest die Schnittstelle eines Funktionsbausteins im Zielsystem und gibt den Aufruf als
//! ABAP-Text auf stdout aus, damit er lokal übernommen werden kann. Nur Lesezugriffe, wie `ddic-fetch`.
//!
//! Die Richtung wechselt vom Baustein auf den Aufrufer: ein `IMPORTING` des Bausteins ist beim Aufruf ein `EXPORTING`.
//! Die Variablen heißen `l_<parametername>`. Ihre Typen kommen aus dem DDIC-Namen des Systems. Ein Typ, den das System
//! nicht als DDIC-Namen liefert, bleibt als Platzhalter `<fill in>` stehen, damit der Übersetzer die Stelle meldet.

use clap::Args;
use fugrgen::Richtung;

#[cfg(feature = "rfc")]
use super::{destination_pruefen, destination_waehlen, name_pruefen, Metadaten};
use super::{FunktionQuelle, ParamQuelle};

/// Optionen von `abapc rfc-call`.
#[derive(Debug, Args)]
pub struct Options {
    /// Name des Funktionsbausteins im Zielsystem.
    #[arg(help = "Name of the function module in the target system")]
    pub name: String,
    /// Destination aus `sapnwrfc.ini` (Standard: Umgebungsvariable ABAPC_RFC_DESTINATION).
    #[arg(
        long,
        value_name = "DEST",
        help = "Destination from sapnwrfc.ini (default: environment variable ABAPC_RFC_DESTINATION)"
    )]
    pub dest: Option<String>,
}

/// Name der lokalen Variablen zu einem Parameter: `l_` und der Parametername, höchstens 30 Zeichen (Länge eines
/// ABAP-Namens).
fn variable(name: &str) -> String {
    let mut v = format!("l_{}", name.to_lowercase());
    v.truncate(30);
    v
}

/// Eine Zeile des Aufrufs: der ABAP-Code und ein optionaler Kommentar.
struct Zeile {
    code: String,
    kommentar: String,
}

/// ABAP-Text des Aufrufs. Enthält die `DATA`-Deklarationen der Parameter und den `CALL FUNCTION`-Aufruf mit allen
/// Parametern in der Reihenfolge EXPORTING, IMPORTING, CHANGING, TABLES und den Ausnahmen.
///
/// `tabellentypen` sind die DDIC-Namen der TABLES-Parameter, die Tabellentypen sind (DD40L). Alle übrigen TABLES-Typen
/// sind Strukturen; deren Tabelle wird mit `STANDARD TABLE OF ... WITH DEFAULT KEY` deklariert.
pub fn aufruf_text(
    baustein: &FunktionQuelle,
    destination: &str,
    tabellentypen: &[String],
) -> String {
    let mut out = format!(
        "\" Interface of {} in destination {} (abapc rfc-call)\n",
        baustein.name, destination
    );

    for p in &baustein.parameter {
        let var = variable(&p.name);
        match &p.typ {
            Some(typ) if p.richtung == Richtung::Tabellen && !tabellentypen.contains(typ) => out
                .push_str(&format!(
                    "DATA {var} TYPE STANDARD TABLE OF {typ} WITH DEFAULT KEY.\n"
                )),
            Some(typ) => out.push_str(&format!("DATA {var} TYPE {typ}.\n")),
            None => out.push_str(&format!(
                "DATA {var} TYPE <fill in>. \" no DDIC name from the system for {}\n",
                p.name
            )),
        }
    }
    out.push('\n');

    // Richtung des Bausteins -> Schlüsselwort beim Aufruf
    let abschnitte = [
        (Richtung::Importing, "EXPORTING"),
        (Richtung::Exporting, "IMPORTING"),
        (Richtung::Changing, "CHANGING"),
        (Richtung::Tabellen, "TABLES"),
    ];
    let mut zeilen: Vec<Zeile> = Vec::new();
    for (richtung, schluessel) in abschnitte {
        let params: Vec<&ParamQuelle> = baustein
            .parameter
            .iter()
            .filter(|p| p.richtung == richtung)
            .collect();
        if params.is_empty() {
            continue;
        }
        zeilen.push(Zeile {
            code: format!("  {schluessel}"),
            kommentar: String::new(),
        });
        for p in params {
            let kommentar = if p.optional { "optional" } else { "" };
            zeilen.push(Zeile {
                code: format!("    {} = {}", p.name.to_lowercase(), variable(&p.name)),
                kommentar: kommentar.to_string(),
            });
        }
    }
    if !baustein.ausnahmen.is_empty() {
        zeilen.push(Zeile {
            code: "  EXCEPTIONS".to_string(),
            kommentar: String::new(),
        });
        for (i, ausnahme) in baustein.ausnahmen.iter().enumerate() {
            zeilen.push(Zeile {
                code: format!("    {} = {}", ausnahme.to_lowercase(), i + 1),
                kommentar: String::new(),
            });
        }
    }

    out.push_str(&format!(
        "CALL FUNCTION '{}' DESTINATION '{}'",
        baustein.name, destination
    ));
    let letzte = zeilen.len().saturating_sub(1);
    if zeilen.is_empty() {
        out.push_str(".\n");
        return out;
    }
    out.push('\n');
    for (i, zeile) in zeilen.iter().enumerate() {
        // Der Punkt schließt die Anweisung und steht vor dem Kommentar.
        let punkt = if i == letzte { "." } else { "" };
        out.push_str(&zeile.code);
        out.push_str(punkt);
        if !zeile.kommentar.is_empty() {
            out.push_str(&format!("  \" {}", zeile.kommentar));
        }
        out.push('\n');
    }
    out
}

/// Ablauf des Unterbefehls: Schnittstelle lesen, Aufruf auf stdout ausgeben.
#[cfg(feature = "rfc")]
pub fn run(opts: Options) -> Result<(), String> {
    let name = name_pruefen(&opts.name)?;
    let dest = destination_waehlen(opts.dest.as_deref())?;
    destination_pruefen(&dest)?;
    let quelle = super::sap::SapSource::verbinden(&dest)?;
    let baustein = quelle.funktion(&name)?;
    // Welche TABLES-Typen Tabellentypen sind, steht nur im Katalog (DD40L). Alle übrigen sind Strukturen.
    let mut tabellentypen = Vec::new();
    for p in &baustein.parameter {
        if let (Richtung::Tabellen, Some(typ)) = (p.richtung, &p.typ) {
            if quelle.ttyp(typ)?.is_some() {
                tabellentypen.push(typ.clone());
            }
        }
    }
    print!("{}", aufruf_text(&baustein, &dest, &tabellentypen));
    Ok(())
}

/// Ohne Feature `rfc` ist kein Zugriff auf ein System gebaut.
#[cfg(not(feature = "rfc"))]
pub fn run(opts: Options) -> Result<(), String> {
    let _ = opts;
    Err("rfc-call needs abapc built with the rfc feature: cargo build -p abap-compiler --features rfc".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(name: &str, richtung: Richtung, typ: Option<&str>, optional: bool) -> ParamQuelle {
        ParamQuelle {
            name: name.to_string(),
            richtung,
            typ: typ.map(str::to_string),
            optional,
        }
    }

    #[test]
    fn aufruf_ordnet_richtungen_um_und_nennt_ausnahmen() {
        let baustein = FunktionQuelle {
            name: "ZKUNDE_LESEN".to_string(),
            gruppe: Some("ZKUNDE".to_string()),
            parameter: vec![
                param("IV_KUNNR", Richtung::Importing, Some("KUNNR"), false),
                param("EV_NAME", Richtung::Exporting, Some("NAME1"), true),
                param("CV_FLAG", Richtung::Changing, Some("XFELD"), true),
                param("IT_TAB", Richtung::Tabellen, Some("ZTT_KUNDE"), true),
            ],
            ausnahmen: vec!["NOT_FOUND".to_string(), "NO_AUTH".to_string()],
        };
        let text = aufruf_text(&baustein, "H20", &[]);
        assert!(text.contains("DATA l_iv_kunnr TYPE KUNNR."), "{text}");
        // ZTT_KUNDE steht nicht unter den Tabellentypen, also ist es eine Struktur
        assert!(
            text.contains("DATA l_it_tab TYPE STANDARD TABLE OF ZTT_KUNDE WITH DEFAULT KEY."),
            "{text}"
        );
        assert!(
            text.contains("CALL FUNCTION 'ZKUNDE_LESEN' DESTINATION 'H20'\n"),
            "{text}"
        );
        assert!(
            text.contains("  EXPORTING\n    iv_kunnr = l_iv_kunnr\n"),
            "{text}"
        );
        assert!(
            text.contains("  IMPORTING\n    ev_name = l_ev_name  \" optional\n"),
            "{text}"
        );
        assert!(
            text.contains("  CHANGING\n    cv_flag = l_cv_flag  \" optional\n"),
            "{text}"
        );
        assert!(
            text.contains("  TABLES\n    it_tab = l_it_tab  \" optional\n"),
            "{text}"
        );
        assert!(
            text.contains("  EXCEPTIONS\n    not_found = 1\n    no_auth = 2.\n"),
            "{text}"
        );
    }

    #[test]
    fn fehlender_ddic_name_bleibt_als_platzhalter_sichtbar() {
        let baustein = FunktionQuelle {
            name: "ZX".to_string(),
            gruppe: None,
            parameter: vec![param("IV_X", Richtung::Importing, None, false)],
            ausnahmen: Vec::new(),
        };
        let text = aufruf_text(&baustein, "D", &[]);
        assert!(text.contains("DATA l_iv_x TYPE <fill in>."), "{text}");
        assert!(text.contains("    iv_x = l_iv_x.\n"), "{text}");
    }

    #[test]
    fn baustein_ohne_parameter_ist_ein_einzeiliger_aufruf() {
        let baustein = FunktionQuelle {
            name: "ZLEER".to_string(),
            gruppe: None,
            parameter: Vec::new(),
            ausnahmen: Vec::new(),
        };
        let text = aufruf_text(&baustein, "D", &[]);
        assert!(
            text.ends_with("CALL FUNCTION 'ZLEER' DESTINATION 'D'.\n"),
            "{text}"
        );
    }

    #[test]
    fn tabellentyp_wird_direkt_deklariert_struktur_als_standardtabelle() {
        let baustein = FunktionQuelle {
            name: "ZX".to_string(),
            gruppe: None,
            parameter: vec![
                param("IT_TT", Richtung::Tabellen, Some("ZTT_KUNDE"), false),
                param("IT_ST", Richtung::Tabellen, Some("ZKUNDE"), false),
            ],
            ausnahmen: Vec::new(),
        };
        let text = aufruf_text(&baustein, "D", &["ZTT_KUNDE".to_string()]);
        assert!(text.contains("DATA l_it_tt TYPE ZTT_KUNDE.\n"), "{text}");
        assert!(
            text.contains("DATA l_it_st TYPE STANDARD TABLE OF ZKUNDE WITH DEFAULT KEY.\n"),
            "{text}"
        );
    }

    #[test]
    fn variablenname_wird_auf_30_zeichen_gekuerzt() {
        let lang = "X".repeat(40);
        assert_eq!(variable(&lang).len(), 30);
    }
}
