# FR-017: Tabellenkontrolle im Dynpro (Ausgabe und Eingabe von Tabellenzeilen)

Status: umgesetzt (Stufe A). Stufe B ist nicht begonnen. Abweichungen und offene Punkte: siehe „Umsetzung (Stufe A)“ unten.
Beispiel: keines direkt (Dynpro-Funktion, Phase 3 der Spezifikation)
Stelle im Beispiel: keine. Der Bedarf ist allgemein für Dynpros.

Der Entwurf steht in [dynpro-tabellen-vorschlag.md](../dynpro-tabellen-vorschlag.md). Dieser FR hält die Festlegungen,
den belegten SAP-Stand und die offenen Punkte fest.

## Problem

Ein Dynpro kann heute nur einzelne Felder zeigen. Eine interne Tabelle (Positionen, Buchungen) lässt sich nicht
untereinander anzeigen und bearbeiten. Der Benutzer kann nicht blättern, und das Programm muss jede Zeile über eigene
Felder abbilden.

## Echtes ABAP (Stand der Klärung)

Quellen: SAP Library 4.7 und ältere Releases, EM 9.0 und 9.2, Drittanbieter-Spiegel der Keyword-Doku (keine SAP-Quelle).
Ein aktuelles Release (7.5x und neuer) ist nicht direkt gelesen. Das System `sap-adt` war nicht erreichbar, deshalb ist
nichts am System geprüft.

**Belegt (Doku):**

- Deklaration: `CONTROLS tc TYPE TABLEVIEW USING SCREEN n.` Der Typ ist die DDIC-Typgruppe `CXTAB_CONTROL`, kein
  eingebauter Typ. Komponenten (Auszug): `TOP_LINE`, `CURRENT_LINE`, `LINES`, `LEFT_COL`, `COLS`
  (Tabelle `CXTAB_COLUMN` mit `VISLENGTH`, `INVISIBLE`).
- `LINES` ist die **Gesamtzahl aller Zeilen** für die Scrollleiste, nicht die sichtbare Zahl. Bei `LOOP AT itab` setzt das
  System `LINES` beim ersten Durchlauf auf die Zeilenzahl der Tabelle. Bei Schleifen ohne Tabelle setzt es das Programm.
- `SY-LOOPC` ist die Zahl der aktuell sichtbaren Zeilen. `SY-STEPL` ist der Schleifenindex (1-basiert).
- `CURRENT_LINE` ist schreibgeschützt und absolut: `SY-STEPL + TOP_LINE − 1`.
- `TOP_LINE` darf das Programm setzen (wirksam im nächsten PBO). Die Scrollleiste setzt es selbst.
- Schleife in der Ablauflogik: PBO `LOOP AT itab INTO wa WITH CONTROL tc.` ... `ENDLOOP.` Das Zusatzwort `WITH CONTROL`
  steht nur in PBO. In PAI heißt die Form `LOOP AT itab.` ... `ENDLOOP.`
- Übertragung je Zeile: PBO nach jedem Schleifendurchlauf, PAI am Anfang jedes Durchlaufs.
- Die Schleife läuft nur über den sichtbaren Teil der Tabelle. Keine PAI-Übertragung für Zeilen ohne Tabelleneintrag
  (Schluss aus der Doku, plausibel).
- `REQUIRED` ist eine Prüfung auf Bildschirmebene vor der Übertragung und vor der Ablauflogik.
- Fehler je Zeile: `FIELD … MODULE` bzw. `CHAIN` mit `MESSAGE`. Nur das betroffene Feld wird eingabebereit (Phase 2, Abschnitt 12a).
- Eine fehlende PBO- oder PAI-Schleife ist ein Fehler. Mehrere Tabellenkontrollen je Dynpro sind in SAP erlaubt.

**Nicht belegt (nur am SAP-System prüfbar):**

- Tab nach der letzten Spalte: Verhalten zwischen Spalten und Zeilen.
- Automatisches Scrollen, wenn der Cursor den sichtbaren Rand erreicht.
- Ob Eingaben in leeren sichtbaren Zeilen ankommen und ob `REQUIRED` dort wirkt.
- Beispielwiderspruch im Doku-Beispiel bei `TOP_LINE = 0` gegen die 1-basierte Formel.
- Aufbau von `CXTAB_CONTROL` und `VISLENGTH` im Zielrelease.

## Festlegungen des Nutzers

1. **Spaltenbreite kommt aus der `.dynp`** (`COLUMN <komponente> WIDTH n`), damit die Ausgabe prüfbar ist. Mindestbreite:
   Anzeigebreite des Typs (`i` 11, `d` 10, `c LENGTH n` n). Kleiner: Übersetzungsfehler.
2. **Sichtbare Höhe heißt `ROWS n` in der `.dynp`.** Die Gesamtzahl der Zeilen kommt aus dem ABAP-Programm (`LINES` bei
   `LOOP AT itab`). Die Abweichung von der ersten Vorgabe „`LINES` fest in der `.dynp`“ ist mit dem Nutzer abgestimmt.
3. **Fehlende PBO- oder PAI-Schleife ist ein Übersetzungsfehler**, keine Warnung.
4. **Fehler je Zeile über `FIELD … MODULE` bzw. `CHAIN`** (SAP-Standard), nicht über einen Schleifenabbruch. Das setzt
   Phase 2 voraus. Ohne Phase 2 gilt in Stufe A nur die globale `REQUIRED`-Prüfung vor dem PAI (Abschnitt 6.4 der Spezifikation).
5. **Genau eine Tabellenkontrolle je Dynpro.** Das ist eine Projektentscheidung. SAP erlaubt mehrere. Eine Erweiterung
   ist nur ohne Mehraufwand vorgesehen und nicht Teil von Stufe A.
6. Keine Zeilen einfügen oder löschen durch den Benutzer in Stufe A (Stufe B).
7. Kein horizontales Scrollen in Stufe A.
8. Scrollen am sichtbaren Rand um eine Zeile. Bild auf und Bild ab verschiebt um `SY-LOOPC`. **Projektfestlegung**,
   nicht SAP-belegt (siehe „Nicht belegt“).
9. Leere Zeilen (ohne Tabelleneintrag): kein PBO-Lauf, keine Übertragung im PAI, keine Prüfung.
10. Header-Text ist ein Literal, wie bei `TEXT`.

**Offen:** Zielrelease (Punkt 5 der Klärung). Die Belege stammen aus älteren Releases. Ohne Festlegung gilt der Stand der
Doku aus diesem FR. Eine Abweichung im Zielrelease ist zu prüfen, sobald das Release feststeht.

## Vorschlag für abapc

**Stufe A (MVP):**

- ABAP: `CONTROLS ... TYPE TABLEVIEW USING SCREEN n` (neue Anweisung). Der Typ `CXTAB_CONTROL` mit den Komponenten
  aus dem Belegstand. `SY-LOOPC` und `SY-STEPL` als Systemfelder.
- ABAP-Schleife nur in der Flow-Logik: PBO `LOOP AT ... INTO ... WITH CONTROL`, PAI `LOOP AT ...` (ohne `WITH CONTROL`).
  Das Ein-Tabellen-Prinzip (Punkt 5) macht die Zuordnung der PAI-Schleife zur Tabellenkontrolle eindeutig.
- `.dynp`: Block `TABLECONTROL name zeile spalte ROWS n` mit `COLUMN komponente WIDTH n [HEADER 'text'] [Attribute]`
  und `LOOP`-Blöcke im `FLOW`. PBO mit `WITH CONTROL`, PAI ohne.
- Spaltenattribute: `INPUT`, `OUTPUT`, `REQUIRED`, `INTENSIFIED`, `COLOR`, `INVISIBLE` (statisch).
- Laufzeit: Blättern mit Pfeil, Bild auf und ab, Tab (Verhalten nach Festlegung 8 und nach Klärung). `TOP_LINE`, `CURRENT_LINE`
  (absolut, schreibgeschützt), `LINES` (Gesamtzahl) und `SY-LOOPC` werden gepflegt.
- Adressen: Spalten speichern den **Versatz** in der Workarea. Die Laufzeit bekommt die Basisadresse je Zeile.
  Die Werte werden je Zeile übertragen (PBO: Anzeige, PAI: Eingabe).
- Die ABI-Skizze steht im Entwurf, Abschnitt 5.

**Stufe B (später):** Zeilen einfügen und löschen, Markierungsspalte, Spalten zur Laufzeit ein- und ausblenden
(`cols-invisible`), `FIELD ... ON CHAIN-REQUEST` in der Schleife, horizontales Scrollen, ggf. mehrere Tabellen je Dynpro.

**Abhängigkeit:** Fehler je Zeile brauchen `FIELD`, `CHAIN` aus Phase 2. Stufe A sollte nach Phase 2 umgesetzt werden,
oder mit deren Teilmenge für Schleifen beginnen.

**Bewusst nicht gehört:** Mehrzeilige Zeilen, Sortierung und Filter in der Oberfläche, ALV, GUI-Controls.

## Auswirkung

- **Compiler:** `inspect/abap` (Anweisung `CONTROLS`, Zusatz `WITH CONTROL` nur in PBO, Systemfelder `SY-LOOPC`, `SY-STEPL`),
  `dynpro/` (Parser `TABLECONTROL` mit `ROWS`, Prüfungen aus dem Entwurf, Abschnitt 6), `codegen/` (Schleifenfunktion,
  Spaltenversatz), `ddic.rs` oder eigener Eintrag für `CXTAB_CONTROL`.
- **Laufzeit:** `abap-rt` `screen/` (Tabellenzustand, Zeilenformatierung, Blättern, Übertragung je Zeile),
  Headless-Backend und `crossterm`.
- **Akzeptanzfälle (Vorschlag):**
  - Grundfall: Ausgabe ab `TOP_LINE`, leere Zeilen am Ende, Gitterabzug.
  - `CURRENT_LINE = SY-STEPL + TOP_LINE − 1`, Zuweisung an `CURRENT_LINE` ist ein Übersetzungsfehler.
  - Blättern: Pfeil und Bild auf/ab mit Eingabeskript, `SNAPSHOT` je Schritt. Untergrenze `TOP_LINE = 1`.
  - Eingabe je Zeile: Änderung in Zeile 2 landet in der Tabelle (PAI).
  - Fehler je Zeile mit `FIELD … MODULE` (nach Phase 2): nur das Feld wird eingabebereit.
  - Übersetzungsfehler: fehlende PBO- oder PAI-Schleife, `WITH CONTROL` in PAI, fremde Workarea, `WIDTH` zu klein,
    fehlendes `WIDTH`, Typ `string`, zweite Tabellenkontrolle im Dynpro.
  - Das Eingabeskript braucht zusätzlich `PAGEUP` und `PAGEDOWN`.
- **Doku:** `doc/dynpro-spezifikation.md` (Phase 3 mit Verweis), `doc/sprache.md` (nach Umsetzung).

## Umsetzung (Stufe A)

Umgesetzt im Compiler, in der Laufzeit und in den Akzeptanzfällen. Die Festlegungen 1, 2, 3, 5 bis 10 sind eingehalten.
Festlegung 4 (Fehler je Zeile über `FIELD`/`CHAIN`) ist in Stufe A nicht umgesetzt, siehe „Nicht umgesetzt / offen“.
Die Sprachbeschreibung steht in `doc/sprache.md`, Abschnitt 5l, die Layoutgrammatik in
`doc/dynpro-spezifikation.md`, Abschnitt 12d.

**Dateien:** `abap-compiler/src/dynpro/{mod,parse,check}.rs`, `abap-compiler/src/lower/{ir,mod,screen,stmt,decl}.rs`,
`abap-compiler/src/codegen/{mod,screen}.rs`, `abap-rt/src/screen/{table (neu),model,abi,input,session,mod,terminal,term,headless}.rs`.

**Entscheidungen, wo der FR nichts festlegt:**

1. Spaltenattribut ohne `INPUT` und `OUTPUT` ist `INPUT`, wie bei `FIELD`. `PASSWORD` ist in Spalten nicht erlaubt.
2. `INVISIBLE` Spalten belegen keine Zellen und keine Breite im Layout. `WIDTH` ist trotzdem Pflicht und wird geprüft.
3. Der `HEADER`-Text wird auf `WIDTH` gekürzt und hervorgehoben (`INTENSIFIED`). Die Kopfzeile liegt in der Zeile von `TABLECONTROL`.
4. Spalten liegen nebeneinander, getrennt durch ein Leerzeichen, ab der Spalte von `TABLECONTROL`.
5. Angezeigt werden `min(ROWS, LINES - TOP_LINE + 1)` Zeilen. `TOP_LINE` ist höchstens `LINES - ROWS + 1` (letzte volle Seite), mindestens 1.
6. Blättern ändert nur `TOP_LINE` und läuft über ein neues PBO. Der Cursor bleibt auf seiner Bildzeile.
   Pfeil auf oder ab am Rand der Datenzeilen blättert um eine Zeile. Bild auf und ab blättert um `SY-LOOPC`.
7. Tab geht zur nächsten Eingabespalte. Nach der letzten Spalte geht er zur ersten Spalte der nächsten Zeile.
   Zellen ohne Tabelleneintrag sind nicht eingabebereit und werden übersprungen.
8. Eingaben laufen je Zeile mit Eintrag über die PAI-Schleife in den Arbeitsbereich der PBO-Schleife. Die Tabelle selbst bleibt unverändert,
   weil der Compiler `MODIFY` für interne Tabellen nicht kennt (siehe offen).
9. Pro Dynpro gibt es genau eine PBO- und genau eine PAI-Schleife. Jede Schleife ist ein synthetisches Modul `__tc_<nummer>_pbo` bzw. `_pai`.
10. `CURRENT_LINE` wird vor der Anzeige und vor dem PAI auf die Zeile des Cursors gesetzt, wenn der Cursor in den Datenzeilen steht.
    Eine Zuweisung an `CURRENT_LINE` ist ein Übersetzungsfehler (Entwurf 4.1).
11. Pflichtfelder (`REQUIRED`) werden nur in Zeilen mit Eintrag geprüft. Die Meldung nennt die Zelle, z. B. `GS_POS-MATNR[2]`.
12. Eine Spalte, die nicht zur Arbeitsbereichs-Struktur der PBO-Schleife gehört, ist ein Übersetzungsfehler.

**Abweichungen von SAP (Projekt, nicht belegt):** Punkt 6 bis 8 und die Zeilenbegrenzung in 5 sind Projektfestlegungen.
Dazu kommt, dass ungesicherte Eingaben beim Blättern verloren gehen.

**Nicht umgesetzt / offen:**

- `FIELD` und `CHAIN` in einer Tabellenschleife sind ein Übersetzungsfehler (`expected MODULE or ENDLOOP in LOOP`).
  Der Grund: Die Feldmodule laufen über die PAI-Liste des Dynpros, nicht je Zeile. Fehler je Zeile brauchen einen Umbau der
  Laufzeit. Fehler in einem Schleifenmodul (`MESSAGE E`) wirken wie in Abschnitt 6.5 der Spezifikation, nicht je Zeile.
  Akzeptanzfall: `m37_error_tc_field_in_loop`.
- `MODIFY itab FROM wa INDEX n` für interne Tabellen ist im Compiler nicht vorhanden. Der Fall `m37_tc_input` zeigt die
  Eingabe je Zeile über den Arbeitsbereich; das Zurückschreiben in die Tabelle ist nicht geprüft.
- Die Spalten `COLS` und `LEFT_COL` der Steuerstruktur sind nicht umgesetzt. `LEFT_COL` ist ein Feld ohne Wirkung (kein horizontales Scrollen).
- Zielrelease (Punkt 5 der Klärung) und das Verhalten an Stellen mit „nicht belegt“ (Tab, Scrollen am Rand, leere Zeilen) sind am SAP-System
  nicht geprüft. `sap-adt` war beim Umsetzen nicht erreichbar (ECONNREFUSED).
- Stufe B (Einfügen und Löschen, Markierungsspalte, Spalten ein- und ausblenden zur Laufzeit, Mehrfach-Tabellen je Dynpro) ist nicht begonnen.
- Der Entwurf `doc/dynpro-tabellen-vorschlag.md` hat noch den Status „Vorschlag“. Die Umsetzung steht hier.

**Akzeptanzfälle** (Projektvorgaben aus diesem FR, Erwartungswerte in `doc/sprache.md`, Abschnitt 5l):

- Ablauf: `m37_tc_basic` (Gitterabzug, leere Zeilen), `m37_tc_scroll` (Pfeil ab und auf am Rand, Bild ab und auf, `SY-LOOPC`),
  `m37_tc_input` (Eingabe in Zeile 2 kommt in der PAI-Schleife an).
- Übersetzungsfehler: `m37_error_tc_no_pai_loop`, `m37_error_tc_no_pbo_loop`, `m37_error_tc_with_control_in_pai`,
  `m37_error_tc_foreign_workarea`, `m37_error_tc_width_too_small`, `m37_error_tc_missing_width`, `m37_error_tc_string_column`,
  `m37_error_tc_second_tablecontrol`, `m37_error_tc_second_controls`, `m37_error_tc_field_in_loop`,
  `m37_error_tc_current_line_write`.

**Unit-Tests:** Parser (`dynpro::parse::tests`, Namen `tablecontrol_*`, `loop_*`, `second_tablecontrol_*`, `with_control_*`),
Prüfung (`dynpro::check::tests`, Namen `table_control_*`, `column_*`, `string_column_*`, `work_area_*`, `controls_*`),
Lowering (`lower::screen::tests`, `controls_*`, `current_line_*`), Codegen (`codegen::screen::tests::table_control_registers_header_columns_and_loop_modules`),
Laufzeit (`screen::table::tests`, `screen::input::tests::table_*`, `edge_arrows_and_page_keys_scroll_the_table_control`).
