//! Fehler des Typ-Moduls (FR-031). Die Meldungen sind feste englische Texte.

use std::fmt;

/// Fehler beim Lesen, Auflösen und Anwenden von Typen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeError {
    /// Der Name ist in der Quelle nicht vorhanden. `origin` nennt die erwartete Fundstelle (Dateiname).
    UnknownType { name: String, origin: String },
    /// Die Auflösung läuft im Kreis. `path` ist die Kette der Namen, der letzte ist der wiederholte Name.
    Cycle { path: Vec<String> },
    /// Der Typ ist bekannt, aber das Modul bildet ihn nicht ab. `name` ist der Typname (bei Komponenten `typ-feld`).
    Unsupported { name: String, reason: String },
    /// Eine Komponente hat keine Zeichenlänge. Die Struktur ist dann nicht flach und hat kein Layout in Zeichen.
    NotFlat { component: String },
    /// Der Text passt nicht in den Typ (Überlauf). Es wird nicht gekürzt.
    Overflow { target: String, value: String },
    /// Der Text enthält Zeichen, die für den Typ nicht zulässig sind (bei NUM: alles außer Ziffern).
    NotDigits { target: String, value: String },
    /// Ein Kürzen würde ein UTF-16-Surrogatpaar teilen.
    SplitSurrogate { target: String },
    /// Der Name ist ein Typ, aber von der falschen Art (z. B. Layout einer Tabelle oder Zeilentyp eines Elements).
    /// `expected` und `found` sind Beschreibungen der Art, z. B. `a structure` und `NUM(4)`.
    WrongKind {
        name: String,
        expected: String,
        found: String,
    },
    /// Die Quelle konnte einen Namen nicht lesen (z. B. Verbindungsfehler eines späteren Systemzugriffs).
    Source { name: String, message: String },
}

impl fmt::Display for TypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TypeError::UnknownType { name, origin } => {
                write!(f, "unknown type '{name}': expected {origin}")
            }
            TypeError::Cycle { path } => {
                write!(f, "cyclic type definition: {}", path.join(" -> "))
            }
            TypeError::Unsupported { name, reason } => {
                write!(f, "type '{name}' is not supported: {reason}")
            }
            TypeError::NotFlat { component } => write!(
                f,
                "component '{component}' has no length in characters; the structure is not flat"
            ),
            TypeError::Overflow { target, value } => {
                write!(f, "value '{value}' does not fit into {target}")
            }
            TypeError::NotDigits { target, value } => {
                write!(
                    f,
                    "value '{value}' is not a valid value for {target}: only digits are allowed"
                )
            }
            TypeError::SplitSurrogate { target } => write!(
                f,
                "value would be cut inside a UTF-16 surrogate pair when fitted into {target}"
            ),
            TypeError::WrongKind {
                name,
                expected,
                found,
            } => write!(f, "type '{name}' is {found}, expected {expected}"),
            TypeError::Source { name, message } => {
                write!(f, "reading type '{name}' failed: {message}")
            }
        }
    }
}

impl std::error::Error for TypeError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_type_message_names_the_type_and_the_expected_file() {
        let e = TypeError::UnknownType {
            name: "zfehlt".into(),
            origin: "zfehlt.dtel.xml, zfehlt.tabl.xml, zfehlt.ttyp.xml or zfehlt.doma.xml".into(),
        };
        assert_eq!(
            e.to_string(),
            "unknown type 'zfehlt': expected zfehlt.dtel.xml, zfehlt.tabl.xml, zfehlt.ttyp.xml or zfehlt.doma.xml"
        );
    }

    #[test]
    fn wrong_kind_message_names_the_found_and_the_expected_kind() {
        let e = TypeError::WrongKind {
            name: "ze_nr".into(),
            expected: "a structure".into(),
            found: "NUM(4)".into(),
        };
        assert_eq!(
            e.to_string(),
            "type 'ze_nr' is NUM(4), expected a structure"
        );
    }

    #[test]
    fn cycle_message_shows_the_chain() {
        let e = TypeError::Cycle {
            path: vec!["za".into(), "zb".into(), "za".into()],
        };
        assert_eq!(e.to_string(), "cyclic type definition: za -> zb -> za");
    }
}
