//! Typquellen (FR-031): Der Lader-Trait `TypeSource` liefert die Rohbeschreibung je Name. Der Katalog kümmert sich um
//! Auflösung und Cache und weiß nicht, woher die Daten kommen (Datei, System, Cache).
//!
//! `DirSource` liest ein DDIC-Verzeichnis über `ddic::load_dir` und damit über `ddic::from_files`.
//! Die Logik für abapGit-XML steht nur in `ddic`.

use std::path::{Path, PathBuf};

use crate::ddic::{Ddic, DdicType, TableType};

use super::TypeError;

/// Rohbeschreibung eines Typs, so wie die Quelle sie liefert. Die Felder tragen die DDIC-Typen aus `ddic.rs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawType {
    /// Datenelement mit seinem Typ (Domäne bereits aufgelöst)
    Element(DdicType),
    /// Domäne mit ihrem Typ. `DirSource` liefert sie noch nicht (FR-031, O3).
    Domain(DdicType),
    /// Struktur mit Komponenten in Reihenfolge (Namen in Kleinbuchstaben, Includes aufgelöst)
    Struct(Vec<(String, DdicType)>),
    /// Tabellentyp (Standardtabelle) mit dem Namen seines Zeilentyps in Kleinbuchstaben
    TableType { row: String },
    /// Tabellentyp, den die Quelle kennt, aber nicht abbildet (z. B. Zugriffsart S). Der Text ist der Grund. Die Art
    /// bleibt erhalten, damit eine Verwendung als Skalar die Meldung „ist ein Tabellentyp“ ergeben kann.
    UnsupportedTableType(String),
    /// Typ, den die Quelle kennt, aber nicht abbildet. Der Text ist der Grund.
    Unsupported(String),
}

/// Lader für Rohbeschreibungen je Name. Namen kommen in Kleinbuchstaben. `Send`, damit der Katalog als `dyn TypeSource`
/// auch in der globalen Laufzeit-Registry liegen kann.
pub trait TypeSource: Send {
    /// Rohbeschreibung des Namens. `Ok(None)`, wenn die Quelle den Namen nicht kennt.
    fn load(&self, name: &str) -> Result<Option<RawType>, TypeError>;

    /// Erwartete Fundstelle des Namens für die Meldung `UnknownType`, z. B. eine Dateiliste.
    fn origin(&self, name: &str) -> String;
}

/// Quelle aus einem DDIC-Verzeichnis mit abapGit-XML (TABL, DTEL, DOMA, TTYP).
#[derive(Debug, Clone)]
pub struct DirSource {
    dir: PathBuf,
    ddic: Ddic,
}

impl DirSource {
    /// Liest das DDIC-Verzeichnis. Fehler sind Lesefehler des Verzeichnisses (Text mit Pfad).
    pub fn open(dir: &Path) -> Result<DirSource, String> {
        Ok(DirSource {
            dir: dir.to_path_buf(),
            ddic: crate::ddic::load_dir(dir)?,
        })
    }

    /// Quelle aus einem bereits gelesenen `Ddic`. `dir` dient nur der Meldung.
    pub fn new(dir: PathBuf, ddic: Ddic) -> DirSource {
        DirSource { dir, ddic }
    }
}

impl TypeSource for DirSource {
    /// Suchreihenfolge: Struktur, Datenelement, Tabellentyp. Gleiche Namen in verschiedenen Arten sind offen (FR-031, O4).
    fn load(&self, name: &str) -> Result<Option<RawType>, TypeError> {
        if let Some((_, fields)) = self.ddic.structs.iter().find(|(n, _)| n == name) {
            return Ok(Some(RawType::Struct(fields.clone())));
        }
        if let Some((_, ty)) = self.ddic.elements.iter().find(|(n, _)| n == name) {
            return Ok(Some(RawType::Element(ty.clone())));
        }
        if let Some((_, ty)) = self.ddic.table_types.iter().find(|(n, _)| n == name) {
            return Ok(Some(match ty {
                TableType::Standard { row } => RawType::TableType { row: row.clone() },
                TableType::Unsupported(reason) => RawType::UnsupportedTableType(reason.clone()),
            }));
        }
        Ok(None)
    }

    fn origin(&self, name: &str) -> String {
        format!(
            "{name}.dtel.xml, {name}.tabl.xml, {name}.ttyp.xml or {name}.doma.xml in {}",
            self.dir.display()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ddic::from_files;

    /// Ein Verzeichnis mit einer Struktur, einem Datenelement, einem Tabellentyp und einem nicht abbildbaren Element.
    fn sample_files() -> Vec<(String, String)> {
        vec![
            (
                "zt.tabl.xml".into(),
                "<DD02V><TABNAME>ZT</TABNAME></DD02V><DD03P_TABLE>\
<DD03P><FIELDNAME>NAME</FIELDNAME><DATATYPE>CHAR</DATATYPE><LENG>000020</LENG></DD03P>\
<DD03P><FIELDNAME>DATUM</FIELDNAME><DATATYPE>DATS</DATATYPE><LENG>000008</LENG></DD03P>\
</DD03P_TABLE>"
                    .into(),
            ),
            (
                "ze_nr.dtel.xml".into(),
                "<DD04V><ROLLNAME>ZE_NR</ROLLNAME><DATATYPE>NUMC</DATATYPE><LENG>000004</LENG></DD04V>".into(),
            ),
            (
                "ze_flt.dtel.xml".into(),
                "<DD04V><ROLLNAME>ZE_FLT</ROLLNAME><DATATYPE>FLTP</DATATYPE><LENG>000016</LENG></DD04V>".into(),
            ),
            (
                "ztt.ttyp.xml".into(),
                "<DD40V><TYPENAME>ZTT</TYPENAME><ROWTYPE>ZT</ROWTYPE><ROWKIND>S</ROWKIND>\
<ACCESSMODE>T</ACCESSMODE></DD40V>"
                    .into(),
            ),
            (
                "zts.ttyp.xml".into(),
                "<DD40V><TYPENAME>ZTS</TYPENAME><ROWTYPE>ZT</ROWTYPE><ROWKIND>S</ROWKIND>\
<ACCESSMODE>S</ACCESSMODE></DD40V>"
                    .into(),
            ),
        ]
    }

    fn source() -> DirSource {
        DirSource::new(PathBuf::from("ddic"), from_files(&sample_files()))
    }

    #[test]
    fn struct_is_returned_with_its_components_in_order() {
        let raw = source().load("zt").unwrap();
        assert_eq!(
            raw,
            Some(RawType::Struct(vec![
                ("name".into(), DdicType::Char(20)),
                ("datum".into(), DdicType::Date),
            ]))
        );
    }

    #[test]
    fn data_element_is_returned_with_its_type() {
        assert_eq!(
            source().load("ze_nr").unwrap(),
            Some(RawType::Element(DdicType::Numc(4)))
        );
    }

    #[test]
    fn standard_table_type_is_returned_with_its_row_name() {
        assert_eq!(
            source().load("ztt").unwrap(),
            Some(RawType::TableType { row: "zt".into() })
        );
    }

    #[test]
    fn unsupported_element_is_returned_with_the_reason_from_ddic() {
        let raw = source().load("ze_flt").unwrap();
        assert!(matches!(
            raw,
            Some(RawType::Element(DdicType::Unsupported(r))) if r.contains("FLTP")
        ));
    }

    #[test]
    fn unsupported_table_type_keeps_its_kind_and_reason() {
        // Zugriffsart S ist nicht abgebildet, bleibt aber ein Tabellentyp (für die Meldung als Skalar).
        let raw = source().load("zts").unwrap();
        assert!(matches!(
            raw,
            Some(RawType::UnsupportedTableType(r)) if r.contains("access mode S")
        ));
    }

    #[test]
    fn unknown_name_is_none_not_an_error() {
        assert_eq!(source().load("zfehlt").unwrap(), None);
    }

    #[test]
    fn origin_lists_the_expected_files_in_the_directory() {
        let origin = source().origin("zfehlt");
        assert!(origin.contains("zfehlt.tabl.xml"), "{origin}");
        assert!(origin.contains("zfehlt.dtel.xml"), "{origin}");
        assert!(origin.ends_with("in ddic"), "{origin}");
    }

    #[test]
    fn open_reads_the_xml_files_of_a_directory() {
        // Eigenes Verzeichnis im System-Temp, mit Namen aus Prozess-Kennung: kein Zugriff auf Projektdaten.
        let dir = std::env::temp_dir().join(format!("abapc-fr031-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, xml) in sample_files() {
            std::fs::write(dir.join(name), xml).unwrap();
        }
        let loaded = DirSource::open(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        let source = loaded.expect("directory is readable");
        assert_eq!(
            source.load("ztt").unwrap(),
            Some(RawType::TableType { row: "zt".into() })
        );
    }
}
