# FR-023: Remote Function Calls (`CALL FUNCTION … DESTINATION`) über den RFC-SDK-Wrapper

Status: Stufe 1 und Stufe 2 für `TABLES` mit CHAR- und NUM-Komponenten sind umgesetzt und gegen die Destination aus `ABAPC_RFC_DESTINATION` gemessen (Feature `rfc`). Offen: TABLES-Zeilen und Strukturen mit anderen Typen als CHAR und NUM (DEC, DATS, TIMS, INT4), Stufe 3, Pflichtparameter und Ausnahmenliste im Wrapper. Stand: „Stand der Umsetzung (Stufe 2 NUM, 2026-12-03)“ unten, „Stand der Umsetzung (Stufe 2 TABLES, 2026-12-02)“ und `doc/sprache.md`, Abschnitt 5v (R17 bis R24).
Beispiel: keines direkt. Ziel: Aufrufe von Bausteinen in einem angebundenen SAP-System.
Stelle im Beispiel: keine.
Voraussetzung: FR-021 (Schnittstellenmodell, `EXCEPTIONS`, `SY-SUBRC`).
Hinweis (FR-030, Stufe 1, 2026-12-03): Liegt die Schnittstelle des Bausteins als `<gruppe>.fugr.xml` im DDIC-Ordner des
Projekts, übersetzt `CALL FUNCTION … DESTINATION` ohne Verbindung zum System (`doc/sprache.md`, 5w). Fehlt die Datei, bleibt
die Abfrage am System über die Destination.
Lizenz: vorhanden (Nutzer, 2026-12-01). Ein SAP-System ist anschließbar.

## Problem

`CALL FUNCTION 'NAME' DESTINATION 'DEST'` soll einen Baustein in einem SAP-System ausführen. Heute gibt es keine
Anbindung. Der Rust-Wrapper `sapnwrfcsdk-rust` (Verzeichnis `C:\Users\inwid3vl\w\sapnwrfcsdk-rust`) bindet den
SAP NW RFC SDK an und ist vorgegeben. Er muss verwendet werden und wird nicht durch eine eigene Anbindung ersetzt.

## Was der Wrapper bietet (geprüft, `src/`)

- `Connection::new().destination(...).connect()`: Verbindung über `sapnwrfc.ini`.
- `Connection::function(name)`: Funktionsobjekt mit Parameterbeschreibung (`ParameterDescription`). Damit lassen sich
  die Schnittstellen eines Bausteins direkt aus dem Zielsystem lesen.
- `Function::set`, `get`, `execute`, `set_parameters` (JSON), `get_xstring`, `set_xstring`.
- `SapStructure` und `SapTable` für Strukturen und Tabellen (`add_row`, Iterator).
- `SdkError` und `AbapMessage` für Fehler.

Nicht geprüft in diesem Schritt: Vollständigkeit der Typabbildung (z. B. `DEC`, `DATS`, `NUMC`, `INT8`), Verhalten
bei Zeichensätzen (UTF-16 gegenüber der Laufzeit), Umgang mit RFC-Ausnahmen des Bausteins. Das gehört zu Stufe 1.

## Festlegungen (Vorschlag, vom Nutzer zu bestätigen)

1. **Schnittstelle zur Übersetzungszeit:** Der Compiler liest die Parameter des Bausteins über den Wrapper
   (`Connection::function`) und prüft `CALL FUNCTION` dagegen. Unbekannter Baustein, falsche Parameter und
   falsche Typen sind Übersetzungsfehler. Das Zielsystem muss dafür erreichbar sein, wenn die Übersetzung läuft.
   Ist es nicht erreichbar, ist das ein Übersetzungsfehler mit Hinweis auf die Destination, kein stiller Lauf.
2. **Verbindung:** Destinationen stehen in `sapnwrfc.ini`, nicht im Quelltext. Der Pfad zur Datei kommt über
   Umgebungsvariable oder Konfiguration des Laufs. Zugangsdaten werden nicht in Code, Tests, Doku oder Akzeptanzfälle
   übernommen. Die vorhandene `sapnwrfc.ini` im Benutzerverzeichnis wird nicht gelesen und nicht in das Repo kopiert.
3. **Laufzeit:** Der Aufruf läuft über den Wrapper im Laufzeit-Crate (`abap-rt`). Die Verbindung wird je
   Destination einmal aufgebaut und wiederverwendet.
4. **Fehler:** Ein Verbindungs- oder Systemfehler ist die Ausnahme `COMMUNICATION_FAILURE` bzw. `SYSTEM_FAILURE`
   (`SY-SUBRC` wie in ABAP, wenn der Aufruf sie in `EXCEPTIONS` führt). Ohne Zuordnung ist es ein Laufzeitfehler.
   Die Ausnahmen des entfernten Bausteins werden über ihre Nummer aus `EXCEPTIONS` auf `SY-SUBRC` abgebildet
   (wie FR-021).
5. **Parameterabbildung:** Skalare Werte, Strukturen und Tabellen (`TABLES`). Zeichen werden über UTF-16 übergeben
   (Wrapper), Ausgaben mit Leerzeichen-Auffüllung wie in ABAP.
6. **Keine Transaktionen über die Grenze:** Ein RFC-Aufruf ist für abapc keine Teil-LUW. `COMMIT WORK AND WAIT`
   und `BAPI`-Commits sind nicht im Umfang.

## Abgrenzung

- `STARTING NEW TASK`, asynchrone Aufrufe (`RECEIVE`), `CALL FUNCTION … DESTINATION` mit Callbacks.
- `IN BACKGROUND TASK` und `IN UPDATE TASK` (wie FR-021).
- Eigene RFC-Server (der Compiler stellt keine Bausteine bereit).
- Tabellen mit `DEC`/`FLTP`, solange die Typabbildung nicht getestet ist (Übersetzungsfehler, bis Stufe 2).

## Stufen

- **Stufe 1:** Verbindung über `sapnwrfc.ini`, Baustein mit skalaren Parametern und Strukturen, `EXCEPTIONS` für
  Verbindungsfehler und Ausnahmen des Bausteins. Metadaten zur Übersetzungszeit.
- **Stufe 2:** `TABLES`-Parameter über `SapTable`, Typabbildung für `DEC`, `DATS`, `TIMS`, `INT4`.
- **Stufe 3:** Mehrere Destinationen in einem Programm, Wiederverwendung der Verbindung über den Lauf.

## Auswirkung

- `abap-rt/src/rfc/` (neu): Laufzeitschicht über dem Wrapper, C-ABI-Funktion für den Aufruf (`abap_rt_rfc_call`).
- `abap-compiler/src/lower/` (Metadaten, Prüfung), `codegen/` (Aufruf wie FR-021 mit Destination).
- Abhängigkeit: `sapnwrfcsdk-rust` als Pfad- oder Git-Abhängigkeit im Cargo-Workspace (zu entscheiden). Der
  Wrapper braucht LLVM (`LIBCLANG_PATH`) und die SDK-Bibliotheken zur Laufzeit.
- `doc/sprache.md`, Abschnitt 5 (Abgrenzung zu Exit 78) und neuer Abschnitt.
- `doc/sql-spezifikation.md` ist nicht betroffen.

## Tests

- Akzeptanzfälle brauchen ein erreichbares Zielsystem. Sie laufen nur, wenn eine Umgebungsvariable mit dem
  Destination-Namen gesetzt ist, und sonst als übersprungen gemeldet. Die Standardläufe bleiben ohne SAP-System.
- Ohne System: Unit-Tests für die Parameterabbildung mit einem Testdouble, und Akzeptanzfall für den
  Übersetzungsfehler „Destination nicht erreichbar“ (kein System nötig, weil die Verbindung scheitert).
- Akzeptanzfälle (Präfix `m42_`, Zahl vorläufig): `m42_rfc_scalar` (mit System), `m42_rfc_exception` (mit System),
  `m42_error_rfc_unreachable` (ohne System).

## Offene Punkte

- Ob die Metadaten zur Übersetzungszeit oder zur Laufzeit gelesen werden. Vorschlag: Übersetzungszeit (siehe 1).
- Pfad und Name der Destination im Lauf (Umgebungsvariable oder Konfiguration).
- Ob der SDK-Laufzeitteil (DLL) zusammen mit dem Programm ausgeliefert wird. Das ist eine Lizenzfrage und muss vor der
  Auslieferung geklärt sein.
- Verhalten des Wrappers bei Zeichen außerhalb der Basisebene (Surrogatpaare). Siehe SQL-Spezifikation, Abschnitt 18.3.

## Stand der Umsetzung (Stufe 1, 2026-12-01)

Der Blocker ist behoben: Der Nutzer hat im Wrapper `Function::parameters()` und den Export von `ParameterDescription`
und `ParameterDirection` freigegeben. Der Wrapper wurde sonst nicht geändert.

Umgesetzt (uncommittet):
- Parsen: `CALL FUNCTION 'NAME' DESTINATION 'DEST' …` mit Zeichenliteral (`lower/function.rs`, `Stmt::CallFunctionRemote`).
- Übersetzungszeit (`abap-compiler/src/rfc.rs`): Schnittstelle über `Connection::function(name)` und `parameters()`.
  Je Aktualparameter geprüft: Name, Richtung, Typ und Länge (`check_argument`). Strukturkomponenten: nur CHAR
  (`check_struct_components`, Stand: CHAR, NUM, DATS, TIMS). Meldungen englisch, mit Parametername.
- Codegen (`codegen/function.rs`, `emit_call_function_remote`): Argumentarray und EXCEPTIONS-Liste, Aufruf
  `abap_rt_rfc_call` (in `codegen/mod.rs` deklariert), SY-SUBRC über `set_sy_subrc`.
- Laufzeit (`abap-rt/src/rfc.rs`, rein; `abap-rt/src/rfc_sap.rs`, Feature `rfc`): Verbindung je Destination einmal und
  je Thread gecacht, Parameter setzen (`set` für Zeichenarten und Datum, `set_parameters` für Strukturen), Aufruf,
  Rückgabe lesen. Fehler: `COMMUNICATION_FAILURE`, `SYSTEM_FAILURE`, Ausnahme des Bausteins über den Namen; `OTHERS`
  fängt den Rest; sonst Laufzeitfehler, Exit-Code 1.
- Linken (`abapc/src/main.rs`): mit Feature `rfc` wird `sapnwrfc.lib` aus `SAPNWRFCSDK` (zur Bauzeit) eingebunden.
- Akzeptanzlauf: `requires.txt` (Zeilen `feature rfc`, `env NAME`) überspringt Fälle mit Meldung. Der Platzhalter
  `@ABAPC_RFC_DESTINATION@` im Quelltext wird aus der Umgebungsvariable ersetzt.

Typabdeckung (Stufe 1, nach dem Wrapper):
- CHAR, DATS: Eingabe und Ausgabe.
- NUM, TIMS: nur Eingabe. Ausgabe ist ein Übersetzungsfehler, der Wrapper liest diese Typen nicht.
- INT4: nur Ausgabe. Eingabe ist ein Übersetzungsfehler, der Wrapper setzt nur Zeichenketten.
- Struktur: CHAR, NUM, DATS und TIMS als Komponenten (Stand: Wrapper setzt Komponenten dieser Typen über
  `fill_structure` und liest sie über `read_field`; Prüfung in `check_struct_components`). INT4-Komponenten bleiben
  Übersetzungsfehler, weil die Übergabe Komponenten als Text schickt. **Noch nicht gegen ein System gemessen.**
- TABLES-Zeilen: CHAR und NUM wie bisher, dazu DATS (gegen lokales `d`) und TIMS (gegen lokales `t`). Auch hier
  **noch nicht gegen ein System gemessen.** Offen bleiben RAW, INT2, INT4 und DEC.
- DEC (BCD), STRING, XSTRING, Tabellen (`TABLES`): Übersetzungsfehler mit dem SAP-Typnamen; TABLES ist Stufe 2.

Nicht geprüft oder offen:
- Pflichtangabe (`optional`) und Ausnahmenliste des Bausteins sind im Wrapper nicht öffentlich. Fehlende Pflichtparameter
  und unbekannte Ausnahmenamen werden nicht zur Übersetzungszeit geprüft.
- Strukturkomponenten werden gegen das Zielsystem nicht geprüft; nur die ABAP-Seite.
- Zeichenlänge: die Länge aus dem Wrapper (`ucLength`) wird als Zeichenzahl angenommen, nicht belegt.
- Laufzeit: Die Zuordnung der RFC-Codes zu COMMUNICATION_FAILURE und SYSTEM_FAILURE ist eine Projektfestlegung (Details
  in `doc/sprache.md`, 5v). Die SY-SUBRC-Zahlen der Systemausnahmen sind nicht belegt; die Akzeptanzfälle legen sie
  im Programm fest.
- Kein Lauf gegen ein SAP-System: keine Destination verfügbar (`ABAPC_RFC_DESTINATION` nicht gesetzt).
- Stufe 2: `TABLES`, DEC, DATS/TIMS/INT4 in beide Richtungen, Strukturen mit Nicht-CHAR-Komponenten.
- Stufe 3: mehrere Destinationen im Lauf (der Cache deckt das bereits ab, ungetestet), Verbindung über den Lauf.

Akzeptanzfälle:
- `m42_error_rfc_unreachable` (ohne System, Übersetzungsfehler).
- `m42_rfc_scalar` (mit Feature `rfc` und `ABAPC_RFC_DESTINATION`; sonst übersprungen) nutzt `RFC_SYSTEM_INFO`. Auf `h20`
  gemessen: `system info ok`. Die Länge von `RFCSYSID` im System ist nicht belegt (`zu-pruefen.txt`).
- `m42_rfc_exception` ist noch der alte Fall mit `DATE_CHECK_PLAUSIBILITY` (nicht remote-fähig auf `h20`, R15). Er
  bleibt offen: `RFC_FUNCTION_SEARCH` liefert das Ergebnis über den TABLES-Parameter `FUNCTIONS`, und TABLES ist
  Stufe 2 (R17 in `doc/sprache.md`, 5v).

## Stand der Umsetzung (Stufe 2, Zwischenstand 2026-12-02, überholt durch den Stand unten)

Dieser Zwischenstand ist überholt: Der Wrapper liefert die Feldliste jetzt über `ParameterDescription::fields()`. Der
Text unten bleibt als Verlauf stehen.

Stufe 2 war damals nicht umgesetzt. Blocker: Für `TABLES` braucht der Übersetzer die Feldliste des Zeilentyps (Namen, Typ,
Länge, Versatz). Der Wrapper (`sapnwrfcsdk-rust`, nur lesend geprüft) gibt sie nicht öffentlich heraus:
`ParameterDescription` enthält nur `type_desc_handle`. `SapStructure` (mit Feldliste) und `librfc` sind private Module.
Ein Lesen über den Typ-Handle ist von `abap-compiler` aus nicht möglich. Eine Erweiterung des Wrappers war nach dem
Auftrag nicht zulässig. Ohne diese Metadaten bleibt `TABLES` ein Übersetzungsfehler (R17). Die Typfrage für
`RFC_FUNCTION_SEARCH` (Zeilentyp `RFC_FUNINT`) ist deshalb offen: Eine Lesung des DDIC-Typs über ADT war nicht
möglich (keine ADT-Anmeldung für das System).

Umgesetzt in dieser Runde:
- Längenkorrektur (R18): `ucLength` des Wrappers sind Bytes bei zwei Bytes je Zeichen. Die Prüfung zählt jetzt
  Zeichen (`ucLength / 2`). Vorher wurde ABAP `CHAR 30` für `FUNCNAME` abgelehnt (gemessen: „length 60 in SAP“).
- `m42_rfc_exception` auf `RFC_FUNCTION_SEARCH` umgestellt: nicht vorhandener Name, Ausnahme `NO_FUNCTION_FOUND`
  (SY-SUBRC 2), Ausgabe „not found“. Die Tabelle `FUNCTIONS` wird nicht gelesen (Abweichung vom Auftrag).
- `m42_rfc_length`: Fehlerfall gegen h20 (CHAR 60 für `FUNCNAME`).

Offen: TABLES (Wrapper-Erweiterung nötig, Zustimmung des Nutzers), DEC/DATS/TIMS/INT4 für den Zeilentyp (erst nach
Feldmetadaten belegbar), Treffer-Fall mit Tabelleninhalt.

## Stand der Umsetzung (Stufe 2 TABLES, 2026-12-02)

Die Wrapper-Erweiterung ist freigegeben und umgesetzt: `ParameterDescription::fields()` und der Typ `FieldDescription`
(`sapnwrfcsdk-rust`, nur dort uncommittet). Darauf baut `TABLES` auf.

Umgesetzt (uncommittet, Feature `rfc`):
- Übersetzung (`abap-compiler/src/rfc.rs`, `codegen/function.rs`): Der Zeilentyp kommt aus dem Remote-Parameter. Die
  lokale Zeile muss dieselben Komponenten haben (Namen ohne Unterschied zwischen Groß und Klein), alle CHAR und gleich
  lang in Zeichen. Der Aktualparameter ist eine Variable, deren Zeile eine Struktur ist. Fehlende oder zusätzliche
  Komponenten, andere Typen und Längenabweichungen sind Übersetzungsfehler mit dem Komponentennamen. Fehlt eine
  Komponente, listet die Meldung die SAP-Komponenten (`doc/sprache.md`, 5v, R20).
- Laufzeit (`abap-rt/src/rfc.rs`, `abap-rt/src/rfc_sap.rs`): Eingabe aus den Zeilen der lokalen Tabelle als Array,
  Ausgabe ersetzt den Inhalt. Bei Ausnahme bleibt die Tabelle unverändert (R21).
- Typen: Der Zeilentyp `RFC_FUNINT` von `RFC_FUNCTION_SEARCH` (Tabelle `FUNCTIONS`) hat nach der Probe nur CHAR-Komponenten:
  `FUNCNAME` CHAR 30, `GROUPNAME` CHAR 26, `APPL` CHAR 1, `HOST` CHAR 32, `STEXT` CHAR 74. Umgesetzt ist deshalb nur CHAR.

Offen: TABLES-Zeilen und Strukturen mit DEC, DATS, TIMS, INT4 oder NUM. Sie werden abgelehnt, bis ihre Übergabe belegt
ist. Längenprüfung bei Literalen (siehe unten). Stufe 3. Pflichtparameter und Ausnahmenliste im Wrapper.

Akzeptanz (Feature `rfc`, Destination aus `ABAPC_RFC_DESTINATION`):
- `m42_rfc_exception`: nicht vorhandener Name, Ausnahme `NO_FUNCTION_FOUND`, SY-SUBRC 2, Zeilenzahl 0 (Ausgabe „not found“).
- `m42_rfc_table_found`: `RFC_PING` liefert eine Zeile; die vorab angehängte Zeile wird ersetzt (Ausgabe „found“).
- `m42_rfc_table_exception_keeps_rows`: Ausnahme, die vorab angehängte Zeile bleibt (Ausgabe „not found“, „kept“).
- `m42_error_rfc_table_row`: fehlende Komponente, Übersetzungsfehler (gemessen gegen das System).

Abweichungen vom Auftrag:
- Bei einem nicht vorhandenen Namen erwartete der Auftrag eine leere Tabelle ohne Ausnahme. Gemessen wird die Ausnahme
  `NO_FUNCTION_FOUND` mit SY-SUBRC 2 und 0 Zeilen. Der Fall folgt der Messung.
- Längenprüfung bei Literalen: `EXPORTING funcname = 'RFC_PING'` gegen `CHAR 30` wird als „has length 30 in SAP and 8
  in ABAP“ abgelehnt. Das ist eine bestehende Regel für Ausdrücke. Ob ABAP ein kürzeres Zeichenliteral auffüllt, ist
  nicht belegt. Der Fall verwendet deshalb eine Variable. Nicht geändert, offen.

## Stand der Umsetzung (Stufe 2 NUM, 2026-12-03)

NUM-Komponenten in TABLES-Zeilen sind umgesetzt (R23, R24 in `doc/sprache.md`, 5v). Anlass ist der Zeilentyp
`DFIES` von `DDIF_FIELDINFO_GET` (FR-030, Messung Schritt 1): 12 NUM-Komponenten, die vorher abgelehnt wurden.

Umgesetzt:
- Übersetzung (`abap-compiler/src/rfc.rs`, `check_table_argument`): NUM gegen lokales `n` gleicher Stellenzahl oder
  lokales `c` gleicher Länge. Stellenzahl = `ucLength / 2`. Andere lokale Typen sind Übersetzungsfehler mit dem
  Komponentennamen und dem SAP-Typ NUM. DEC, DATS, TIMS, INT4 bleiben Übersetzungsfehler.
- Codegen (`abap-compiler/src/codegen/function.rs`): die Art NUM geht über `RemoteField.kind` an die Laufzeit.
- Laufzeit (`abap-rt/src/rfc.rs`, `num_bytes`, `encode_row`; `abap-rt/src/rfc_sap.rs`): Eingabe unverändert als Text.
  Ausgabe links mit Nullen auf die Stellenzahl. Leerer Wert ist 0...0. Zu lange oder nicht numerische Werte sind ein
  Laufzeitfehler, kein Abschneiden.
- Akzeptanzfall `m42_rfc_ddic_row` (Feature `rfc`, Destination aus `ABAPC_RFC_DESTINATION`): vollständiger Zeilentyp
  `DFIES` (49 Komponenten). Gemessen: Rückgabe 0, 226 Zeilen, erste Zeile `VBAK`, `MANDT`, Position `0001`.

Nicht umgesetzt (offen): NUM als Ausgabe eines Skalar-Parameters (`check_argument` lehnt sie noch ab, obwohl der Wrapper
NUM lesen kann), DEC, DATS, TIMS, INT4 in Zeilen, Stufe 3, Pflichtparameter und Ausnahmenliste im Wrapper.
