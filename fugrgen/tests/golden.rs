//! Golden-File-Test: das Beispiel in `tests/golden/beispiel` muss byte-genau die erwarteten Dateien
//! erzeugen. Die Erwartungswerte sind von Hand aus dem abapGit-Format geschrieben, nicht aus der Ausgabe.

use std::fs;
use std::path::PathBuf;

use fugrgen::{dateien, parse};

#[test]
fn beispiel_erzeugt_genau_die_erwarteten_dateien_byte_genau() {
    let ordner = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/beispiel");
    let eingabe = fs::read_to_string(ordner.join("gruppe.fgdef")).expect("Eingabe lesen");
    let gruppen = parse(&eingabe).expect("Beispiel muss gültig sein");
    let erzeugt = dateien(&gruppen);

    let erwartet_ordner = ordner.join("erwartet");
    let mut erwartet_namen: Vec<String> = fs::read_dir(&erwartet_ordner)
        .expect("Ordner erwartet lesen")
        .map(|e| {
            e.expect("Eintrag lesen")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    erwartet_namen.sort();
    let mut erzeugt_namen: Vec<String> = erzeugt.iter().map(|d| d.name.clone()).collect();
    erzeugt_namen.sort();
    assert_eq!(erzeugt_namen, erwartet_namen);

    for datei in &erzeugt {
        let erwartet = fs::read(erwartet_ordner.join(&datei.name)).expect("Erwartungsdatei lesen");
        assert_eq!(
            datei.inhalt.as_bytes(),
            erwartet.as_slice(),
            "Inhalt von {} weicht ab",
            datei.name
        );
    }
}
