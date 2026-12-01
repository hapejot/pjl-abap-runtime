# FR-026: Schnittstelle der Funktionsbausteine aus der FUGR-XML (`<gruppe>.fugr.xml`)

Status: umgesetzt (Stufe 1, 2026-12-01; Stufe 2 `TABLES` umgesetzt, siehe Nachtrag unten und FR-021, Stufe 2). Stand, Abweichungen und Akzeptanzfälle stehen unten und in `doc/sprache.md`, Abschnitt 5o und 5r.
Beispiel: keines direkt. Werkzeug für die Gruppen-Dateien: `fugrgen/` (siehe `fugrgen/README.md`).
Stelle im Beispiel: keine.
Voraussetzung: FR-021 (Stufe 1), FR-024 (Stufe 1). Berührte FR-021 Stufe 2 (`TABLES`); Stufe 2 ist seit Nachtrag 2 umgesetzt.

## Problem

Die Schnittstelle eines Funktionsbausteins (IMPORTING, EXPORTING, CHANGING, EXCEPTIONS) steht heute nur in der
FUNCTION-Zeile der `.abap`-Datei des Bausteins. In abapGit-Exporten von SAP steht sie dagegen in der Gruppen-Datei
`<gruppe>.fugr.xml` (Abschnitt `FUNCTIONS`). Das Werkzeug `fugrgen` erzeugt genau diese Dateien. Die Ausgabe von
`fugrgen` ist deshalb nur übersetzbar, wenn `abapc` die XML liest. Die Bausteindatei enthält dann nur `FUNCTION name .`
und den Rumpf.

## Echtes ABAP

- Die Schnittstelle eines Bausteins ist Teil der Funktionsgruppe. Im Repository (SE37 bzw. abapGit-Export) steht sie
  in der Gruppe, nicht in der Quelle des Bausteins. Das Format `<gruppe>.fugr.xml` ist das abapGit-Format
  (`LCL_OBJECT_FUGR`).
- Die Parameterarten sind IMPORTING, EXPORTING, CHANGING, TABLES und die Ausnahmen (EXCEPTIONS). `OPTIONAL` gilt für
  IMPORTING und CHANGING; EXPORTING ist immer optional (Korrektur der früheren Annahme, siehe A2 und FR-027, Festlegung 1).
  `REFERENCE` ist im Quelltext ohne Wirkung, weil Parameter ohnehin per Referenz übergeben werden (Projekt-
  festlegung, die Doku zu `FUNCTION` ist nicht am System geprüft).
- Die Typen sind DDIC-Namen. Sie werden wie der Typ in der FUNCTION-Zeile aufgelöst.

Nicht belegt: Die Zuordnung der Elemente der XML (`RSIMP`, `RSEXP`, `RSCHA`, `RSTBL`, `RSEXC`) ist aus dem Format
übernommen, das `fugrgen` schreibt, und mit dem abapGit-Format abgeglichen. Kein SAP-System geprüft (`sap-adt` war nicht
erreichbar).

## Vorschlag für abapc

Die XML wird in die bestehende Kopfverarbeitung zurückgeführt. Aus `FUNCTIONS` wird eine Kopfzeile erzeugt, zum Beispiel
`FUNCTION ZF_ADD IMPORTING IV_A TYPE I IMPORTING IV_B TYPE I OPTIONAL EXPORTING EV_SUM TYPE I CHANGING CV_X TYPE I
EXCEPTIONS NOT_FOUND.`, und durch den vorhandenen Pfad `parse_function_header` geschickt. Es gibt keine zweite Typlogik.

Festlegungen (vom Nutzer bestätigt bzw. Empfehlung übernommen):

1. Eigener kleiner XML-Leser in `abap-compiler`, keine neue Abhängigkeit. Der Leser kennt nur, was abapGit schreibt:
   Elemente, Text, Entities (`&amp; &lt; &gt; &quot; &apos;`, numerische Zeichenreferenzen), Kommentare und
   Processing Instructions werden übersprungen, ein BOM wird toleriert. Fehler im XML sind Übersetzungsfehler mit
   Dateiname und Zeile.
2. Die XML wird über die Kopfzeile in `parse_function_header` übersetzt (siehe oben). Keine zweite Typlogik.
3. Quellregel je Baustein:
   a) FUNCTION-Zeile ohne Parameter und XML-Eintrag vorhanden: Schnittstelle aus der XML.
   b) FUNCTION-Zeile mit Parametern und kein XML-Eintrag: wie bisher (Altform, `m40_*` und `m43_*` bleiben unverändert).
   c) FUNCTION-Zeile mit Parametern UND XML-Eintrag für denselben Baustein: Übersetzungsfehler.
   d) Weder noch: leere Schnittstelle wie bisher.
   e) XML-Eintrag ohne Quelldatei des Bausteins: Übersetzungsfehler.
4. ~~`TABLES` in der XML: Übersetzungsfehler, weil FR-021 Stufe 2 nicht umgesetzt ist. Die Meldung nennt Baustein und
   Parameter. `DBSTRUCT` gehört dazu.~~ **Aufgehoben (FR-021 Stufe 2, 2026-12-01).** `TABLES/RSTBL` ist ein Parameter.
   Der Typ kommt aus `DBSTRUCT` (Standardtabelle des Zeilentyps) oder `TYP` (Tabellentyp). Ohne beides oder mit beidem
   ist es ein Übersetzungsfehler.
5. Fehlt die XML, bleibt alles wie heute. Eine XML ohne `FUNCTIONS` (nur Include-Liste) ist gültig und definiert keine
   Schnittstelle.
6. Meldungen englisch, feste Texte. Doku-Kommentare deutsch.
7. Die Typnamen aus der XML sind DDIC-Namen. Sie laufen durch dieselbe Auflösung wie `TYPE` in der FUNCTION-Zeile.

Annahmen (vom Compiler getroffen, nicht vom Nutzer bestätigt):

- A1: „FUNCTION-Zeile mit Parametern“ heißt: hinter dem Namen steht überhaupt etwas, also IMPORTING, EXPORTING, CHANGING,
  TABLES oder EXCEPTIONS. Eine Zeile nur mit `EXCEPTIONS` gilt damit als Altform (Regel c, sobald die XML denselben
  Baustein enthält).
- A2: Elemente der Schnittstelle, die der Compiler nicht kennt (z. B. Kurztexte in einem echten Export), werden
  übergangen. Ausnahmen: `DEFAULT` mit Literal wird übernommen (FR-029), ein Name oder eine Konstante ist ein Übersetzungsfehler, `OPTIONAL` mit
  einem Wert außer `X` oder leer ist ein Übersetzungsfehler.
  **Korrigiert (FR-027, Festlegung 1):** Die frühere Fassung „`OPTIONAL` bei einem anderen Parameter als IMPORTING ist
  ein Übersetzungsfehler“ war falsch. `OPTIONAL` ist bei IMPORTING und CHANGING erlaubt, bei EXPORTING ohne Wirkung.
- A3: Namen (Baustein, Parameter, Typ, Ausnahme) bestehen aus Buchstaben, Ziffern, `_` und `/`. Andere Zeichen sind
  Übersetzungsfehler, weil die erzeugte Kopfzeile sonst anders zerlegt würde.
- A4: Die Datei heißt `<gruppe>.fugr.xml` (Namensraum wie bei den `.abap`-Dateien: `#ns#` wird zu `/ns/`). Eine Gruppe
  darf nur eine solche Datei haben.
- A5: Die Reihenfolge der Parameter in der Kopfzeile ist die Reihenfolge der XML. Die Sektionen wiederholen das
  Schlüsselwort je Parameter (`IMPORTING a TYPE i IMPORTING b TYPE i`), weil der bestehende Kopfparser das so annimmt.

## Abgrenzung

- Kein Schreiben der XML. `fugrgen` ist das Werkzeug dafür (nicht geändert).
- Kein `LIKE`-Typ aus der XML. `DEFAULT` mit Literal ist seit FR-029 umgesetzt, Namen bleiben Fehler (abapGit schreibt `TYP`). `TABLES` ist seit FR-021 Stufe 2 umgesetzt.
- Kein Lesen der übrigen Elemente des abapGit-Exports (Kurztexte, Dokumentation, Quelltexte der Bausteine).

## Stufen

- **Stufe 1:** XML lesen (`<gruppe>.fugr.xml`, ZIP und `--src`), Schnittstelle je Baustein nach den Regeln a) bis e),
  Fehler für `TABLES`, Akzeptanzfälle `m45_*`.
- **Stufe 2:** `TABLES`-Parameter aus der XML, sobald FR-021 Stufe 2 umgesetzt ist. Umgesetzt (siehe Nachtrag 2).

## Auswirkung

- Neu: `abap-compiler/src/fugr_xml.rs` (XML-Leser, Liste der Bausteine aus `FUNCTIONS`, Kopfzeile, Anwendung auf die
  Gruppen).
- `abap-compiler/src/lib.rs` (Modul eintragen).
- `abap-compiler/src/project.rs`: `load_function_groups` (ZIP) und `load_function_groups_dir` (`--src`) lesen die XML und
  wenden sie an.
- `lower/function.rs` und `lower/mod.rs` bleiben unverändert: die Kopfzeile geht durch den vorhandenen Pfad.
- `doc/sprache.md`, Abschnitt 5o. Akzeptanzfälle (Präfix `m45_`): `m45_fugr_xml_interface` (Import, Export, Changing,
  Exception, Aufruf mit Ausgabe), `m45_error_fugr_xml_and_header` (Regel c), `m45_error_fugr_xml_tables` (Regel 4).
- Unit-Tests: XML-Leser (Entities, BOM mit und ohne, Kommentare, Fehler mit Zeile), Kopferzeugung, Regeln a) bis e),
  `TABLES`, Ladefunktion für das Verzeichnis.

## Offene Punkte

- Fehler des XML-Lesers sind Ladefehler (wie bei `FUNCTION-POOL`), keine Fehler mit Zeilenbezug im Lowering. Sie nennen
  Datei und Zeile.
- Ob Regel a) auch für eine Zeile mit `EXCEPTIONS` gelten soll (Annahme A1 sagt nein).
- Stufe 2 (`TABLES`) ist mit FR-021 Stufe 2 umgesetzt (Nachtrag 2).

## Stand der Umsetzung (Stufe 1)

Umgesetzt: XML-Leser und Schnittstelle je Baustein nach den Regeln a bis e, Fehler für `TABLES`, Ladefunktionen für ZIP
und `--src`. Code: `abap-compiler/src/fugr_xml.rs` (neu), `abap-compiler/src/lib.rs` (Modul), `abap-compiler/src/project.rs`
(`load_function_groups`, `load_function_groups_dir`, `fugr_xml_entries_zip`), `abap-compiler/src/lower/function.rs`
(`define_function_group`, Zeile `FUNCTION-POOL` im TOP-Include). Doku: `doc/sprache.md`, Abschnitt 5o.

Abweichungen von der Ausgangslage des Auftrags:

- Die Zeile `FUNCTION-POOL <gruppe>.` im TOP-Include war bisher ein Übersetzungsfehler (FR-024). `fugrgen` und abapGit
  schreiben sie. Sie ist jetzt zulässig; der Name ist beim Laden geprüft wie bisher. Das war für die Übersetzung der
  Ausgabe von `fugrgen` nötig und ist eine Änderung an `lower/function.rs`, die im Auftrag nicht vorgesehen war.
- Fehler des XML-Lesers stehen als Ladefehler mit Datei und Zeile (`zfg.fugr.xml:3: ...`), nicht als Meldung der
  Übersetzung.
- Die Annahmen A1 bis A5 gelten, wie oben beschrieben.

Akzeptanzfälle: `m45_fugr_xml_interface`, `m45_error_fugr_xml_and_header`, `m45_error_fugr_xml_tables`. Unit-Tests:
`fugr_xml::tests` (Leser, Kopfzeile, Regeln a bis e, `TABLES`), `project::function_group_tests` (Verzeichnis mit BOM,
fehlerhafte XML), `lower::function::tests::function_pool_line_in_top_include_is_accepted_and_is_not_an_attribute`.

Offen: keine Punkte zu Stufe 2 (`TABLES` ist umgesetzt, siehe Nachtrag 2). `fugrgen` schreibt weiterhin keine TABLES-Parameter.

Nachtrag 2026-12-01: Annahme A2 (OPTIONAL nur bei IMPORTING) ist korrigiert, siehe FR-027, Festlegung 1. Die XML-Regel
ist entfernt; `OPTIONAL` bei CHANGING wird übernommen, bei EXPORTING ist es ohne Wirkung. Test: `optional_on_changing_parameter_is_kept`
(`fugr_xml::tests`), Akzeptanzfall `m46_fugr_optional_changing`.

Nachtrag 2 (2026-12-01, FR-021 Stufe 2): Regel 4 ist aufgehoben. `TABLES/RSTBL` wird als Parameter gelesen; die Kopfzeile
zeigt `TYPE STANDARD TABLE OF <DBSTRUCT>` bzw. `TYPE <TYP>`. Die frühere Übersetzungsmeldung für `TABLES` entfällt. Ein
`TABLES`-Eintrag ohne `DBSTRUCT` und `TYP` oder mit beidem ist ein Ladefehler mit Datei und Zeile. Akzeptanzfälle:
`m47_fugr_tables_xml` (neu), `m45_error_fugr_xml_tables` (Fehler „has neither DBSTRUCT nor TYP“). Unit-Tests:
`fugr_xml::tests::tables_with_dbstruct_or_type_are_written_to_the_header_with_optional_flag`,
`tables_without_dbstruct_or_type_is_an_error_naming_the_parameter`, `tables_with_dbstruct_and_type_is_an_error`.
Stand und Festlegungen: `doc/sprache.md`, Abschnitt 5r.
