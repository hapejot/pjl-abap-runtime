# FR-009: Mehrere Pakete als Quelle für Typen und Klassen

Status: Stufe 1 umgesetzt (mehrere Quellen für DDIC und Klassendefinitionen), Stufe 2 offen
Beispiel: keines direkt. Aus der Analyse der Paketnutzung (Stand 2026-11-28).
Stelle im Compiler: `abap-compiler/src/main.rs` (eine Eingabe: ZIP oder Verzeichnis, Optionen `--program`,
`--dynp`, `--db-config`), `abap-compiler/src/project.rs` (`load_ddic`, `load_ddic_dir`, `load_programs`),
`abap-compiler/src/library.rs` (Bibliotheks-JSON, bisher nur für `abapc analyze` und `library build`).

## Problem
Eine Übersetzung liest genau ein ZIP oder ein Verzeichnis. Typen oder Klassen, die in einem anderen Paket liegen,
sind damit nicht sichtbar, auch wenn das System sie kennt. Die Bibliotheken (`library.rs`) beschreiben externe
Objekte als JSON, werden beim Übersetzen aber nicht verwendet.

## Echtes ABAP
Objekte eines anderen Pakets sind im Programm nutzbar, wenn die Pakete im System verbunden sind. Die
Sichtbarkeit richtet sich nach Paketregeln und Schnittstellen. Belegt durch die ABAP-Schlüsselwortdokumentation
(Stichworte „Packages“, „Visibility“, „Global classes“). Die Fundstelle ist noch nicht im Repo festgehalten.

## Vorschlag für abapc
- Stufe 1: Mehrere Quellen angeben (wiederholbare Option `--source <zip-oder-ordner>`). Die Quellen werden für
  Typen, Klassen und DDIC zusammengeführt. Doppelte Namen sind ein Fehler mit beiden Fundstellen.
- Stufe 2: Bibliotheks-JSON (`library.rs`) als Quelle für Signaturen nutzen, wenn kein Quelltext vorliegt. Das
  erlaubt Verweise auf Objekte, deren Quelltext nicht zur Verfügung steht.
- Abgrenzung: Keine Paketverwaltung, keine Prüfung von Paketschnittstellen in der ersten Stufe.

## Auswirkung
- `main.rs` (Optionen), `project.rs` (Zusammenführung), `lower/mod.rs` (mehrere Quellen für `preload_ddic`
  und Klassen), `library.rs` (Lesen der JSON-Signaturen).
- Abhängig von FR-008 (Klassen aus dem Paket) und FR-010 (Fehler für unbekannte Verweise).

## Stand der Umsetzung

### Stufe 1: umgesetzt (mehrere Quellen für DDIC und Klassendefinitionen)

Umsetzung:
- Wiederholbare Option `--source <zip-oder-verzeichnis>` in `abapc`. Jede Quelle liefert DDIC-Dateien (TABL, DTEL,
  DOMA, TTYP) und globale Definitionen (CLAS, INTF), wie bei FR-007 und FR-008. Ein Pfad, der kein Verzeichnis ist,
  wird als ZIP gelesen.
- Bei ZIP-Eingabe ist der Export die erste Quelle. `--source` ist dort zusätzlich erlaubt.
- Zusammenführung in `project::merge_sources` (über `SourceParts::read`, `ddic_dir`, `src_dir`). Die Leser sind
  gemeinsam, die bisherigen Funktionen `load_ddic`, `load_ddic_dir`, `load_global_definitions` und
  `load_global_definitions_dir` sind dünne Hüllen darüber.
- Der Lauf in `main.rs` (`lower_input`) hat nur noch einen Pfad für alle Quellen.

Festlegungen:
- Doppelter Name über zwei Quellen ist ein Fehler. Die Meldung nennt beide Fundstellen (englisch), z. B.
  `DDIC file 'zn_nr.dtel.xml' is defined in two sources: <quelle a>\zn_nr.dtel.xml and <quelle b>\zn_nr.dtel.xml`
  oder `Global object 'zcl_x' is defined in two sources: <a> and <b>`. ZIP-Fundstellen sind `<zip>!<eintrag>`.
- Schlüssel für DDIC-Dateien ist der Dateiname (abapGit `<name>.<art>.xml`). Gleicher Name in gleicher Art ist ein
  Fehler. Gleicher Name in verschiedener Art (z. B. TABL und DTEL) ist kein Fehler (Annahme, siehe offen).
- Schlüssel für globale Definitionen ist der Objektname. Klassen und Interfaces teilen einen Namensraum (Annahme,
  nicht im Repo belegt).
- Innerhalb einer Quelle gilt die bisherige Regel unverändert: globale Dubletten sind ein Fehler
  (`Global object '...' is defined twice`), DDIC-Dubletten werden still überschrieben (bisheriges Verhalten).
- Dieselbe Quelle zweimal angegeben (auch `--ddic X --source X`) ist ein Dublettenfehler mit zwei gleichen
  Fundstellen. Das ist gewollt, weil jede Datei doppelt vorkommt.
- Eine nicht lesbare Quelle ist ein Fehler mit dem Pfad (wie bei `--ddic` und `--src`).
- Keine Paketverwaltung, keine Prüfung von Paketschnittstellen. Das Paket wird nicht geprüft.

Entscheidung zu `--src` und `--ddic`: Beide bleiben neben `--source` erhalten und werden nicht ersetzt.
Begründung: `--ddic` liest nur DDIC, `--src` liest nur Klassendefinitionen aus einem Verzeichnis für eine einzelne
ABAP-Datei. Die Wirkung bleibt wie bisher (bei ZIP-Eingabe abgelehnt), und die Fälle `ddic/` und `src/` des Runners
bleiben unverändert. Die Leser sind gemeinsam, daher gibt es keine doppelte Lade-Logik. Eine Zusammenlegung zu
Kurzformen von `--source` ist offen und nicht entschieden.

Testfälle:
- Akzeptanz (`tests/acceptance/`):
  - `m31_source_second_dir_ddic`: Struktur `ZS_KUNDE` aus Quelle `b`, deren Komponente das Datenelement `ZN_NR` aus
    Quelle `a` nutzt. Ausgabe `Anna` und `0042`.
  - `m31_source_second_dir_class`: Klasse `zcl_x=>ty_n` aus Quelle `b`, zusammen mit `ZN_NR` aus Quelle `a`.
    Ausgabe `0042` und `        42`.
  - `m31_error_source_duplicate_ddic`: `ZN_NR` in beiden Quellen, Fehler `DDIC file 'zn_nr.dtel.xml' is defined in
    two sources`.
  - `m31_error_source_duplicate_class`: `zcl_x` in beiden Quellen, Fehler `Global object 'zcl_x' is defined in two
    sources`.
  - Alle Quellen sind synthetische, eigene Dateien, keine SAP-Daten.
- Unit (`project.rs`, Modul `source_merge_tests`): `types_and_classes_of_a_directory_and_a_zip_are_merged`
  (ZIP und Verzeichnis zusammen), `same_ddic_file_in_two_sources_is_an_error_naming_both_places`,
  `same_class_in_a_zip_and_a_directory_is_an_error_naming_both_places`,
  `duplicate_inside_one_source_is_not_checked_across_sources`,
  `same_name_of_another_ddic_kind_in_another_source_is_not_a_duplicate`,
  `file_name_of_origin_takes_the_last_part_after_slash_or_backslash`,
  `missing_source_is_an_error_naming_the_path`.
- Runner (`abap-compiler/tests/acceptance.rs`): minimal geändert. Jedes Unterverzeichnis von `sources/` geht als
  `--source` an `abapc` (sortiert). Der Runner kennt kein ZIP, daher ist die ZIP-Quelle nur über den Unit-Test
  `types_and_classes_of_a_directory_and_a_zip_are_merged` geprüft.

### Stufe 2: offen (Bibliotheks-JSON als Quelle für Signaturen)

Nicht umgesetzt. Grund: `library.rs` beschreibt Klassen nur als Signatur (Superklasse, Interfaces, Methoden mit
Parametern und Typnamen, Attribute mit Typnamen, Elemente mit Datentyp und Länge). Typen (`TYPES`) und Konstanten
einer Klasse stehen nicht im Modell. Der Compiler verarbeitet globale Klassen als geparste Definition (`ClassDef`).
Eine Abbildung wäre ein zweiter Weg in der Lowerung für Klassen ohne Quelltext, und das ist nicht klein. Außerdem
sind Methodenaufrufe auf globale Klassen ohnehin noch offen (FR-008 Stufe 2).

### Offene Punkte
- Stufe 2 (Bibliotheks-JSON als Signaturquelle), siehe oben.
- Zusammenlegung von `--ddic` und `--src` zu Kurzformen von `--source` (nicht entschieden).
- Gleicher Name in verschiedenen DDIC-Arten (TABL und DTEL) über Quellen hinweg ist kein Fehler. Ob SAP das
  zulässt, ist nicht belegt; die Annahme ist, dass der Namensraum nur innerhalb einer Art gilt.
- DDIC-Dubletten innerhalb einer Quelle werden weiter still überschrieben (bisheriges Verhalten, nicht geändert).
- Die Reihenfolge der Quellen hat keine Priorität. Doppelte Namen sind immer ein Fehler, nie ein Vorrang.
- Keine Prüfung, ob eine Quelle zum selben Paket oder Release gehört.
