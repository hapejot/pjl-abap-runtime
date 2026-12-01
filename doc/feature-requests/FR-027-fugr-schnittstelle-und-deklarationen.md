# FR-027: Festlegungen zu Funktionsgruppen, MESSAGE-ID, Deklarationen (VALUE, LIKE, OCCURS) und Ladefehlern

Status: umgesetzt (Stufe 1, 2026-12-01). Stufe 2 (`VALUE(x)` mit Kopie-Semantik) ist in FR-028 übernommen. Abschnitt 5p in `doc/sprache.md`.
Beispiel: keines direkt. Auslöser: Arbeit an FR-021 bis FR-026 und an der Ausgabe von `fugrgen`.
Stelle im Beispiel: keine.
Voraussetzung: FR-021 (Stufe 1), FR-024 (Stufe 1), FR-026 (Stufe 1). Korrigiert die Annahme A2 in FR-026.

## Problem

Fünf Festlegungen des Nutzers betreffen den Compiler und sind bisher nicht oder falsch umgesetzt:

1. `OPTIONAL` gilt bei CHANGING nicht (FR-026 nimmt an, nur IMPORTING). Der Export einer Funktionsgruppe mit einem
   optionalen CHANGING-Parameter wird deshalb abgewiesen.
2. `FUNCTION-POOL <g> MESSAGE-ID <x>.` im TOP-Include ist nicht geregelt. `fugrgen` und abapGit können die Angabe schreiben.
3. `LIKE` und `VALUE` in Deklarationen. `VALUE` im Hauptprogramm wird **still ignoriert**: `DATA lv TYPE i VALUE 5.` und
   `WRITE lv.` ergeben `0` (Befund B-12). Im TOP-Include ist `VALUE` ein Übersetzungsfehler.
4. `OCCURS n` ist ein Übersetzungsfehler (`Type 'i' is not supported yet`). Der Standard hat dazu Kopfzeile und
   Initialgröße; das Projekt soll die Deklaration tolerieren.
5. Ein fehlendes `L<gruppe>UXX` beim Laden der Gruppe (ZIP und `--src`) und `EXCEPTIONS others = 0` in `CALL FUNCTION`.

Zusätzlich fand die Prüfung: Ein EXPORTING-Parameter ohne `OPTIONAL` ist beim Aufruf Pflicht (`Mandatory parameter
'ev' ... is not passed`). Nach der Festlegung 1 ist das falsch.

## Festlegungen

Vom Nutzer festgelegt (verbindlich):

1. **OPTIONAL bei CHANGING erlaubt.** EXPORTING ist immer optional. Gilt im Kopf (FUNCTION-Zeile und `FUNCTIONS` in der
   XML) und in `CALL FUNCTION`. Ein fehlender optionaler CHANGING-Parameter wird nicht zurückgeschrieben. FR-026, Annahme
   A2, ist korrigiert.
   Umsetzung: die XML-Regel „OPTIONAL nur bei IMPORTING“ entfällt (`abap-compiler/src/fugr_xml.rs`). OPTIONAL bei EXPORTING
   wird übernommen und hat keine Wirkung. Der Aufruf verlangt EXPORTING-Parameter nicht mehr
   (`abap-compiler/src/codegen/function.rs`). Ein nicht übergebener CHANGING-Parameter erhält einen Temporär, dessen Wert
   nicht zurückkopiert wird.
2. **`FUNCTION-POOL <g> MESSAGE-ID <x>.` im TOP-Include ist erlaubt.** Die Angabe wird ignoriert. Die Zeile ist keine
   Deklaration, der Name wird wie bisher beim Laden geprüft. Die `MESSAGE`-Anweisung bleibt unverändert: Sie wird
   übersetzt und bricht zur Laufzeit ab (Exit 78). Der Auftrag nahm einen Übersetzungsfehler an; das stimmt nicht, siehe
   B-15 in `doc/feature-requests/README.md` und Annahme A7.
   Projektfestlegung (in `doc/sprache.md`, 5p).
3. **LIKE und VALUE in Deklarationen.** Zuerst im TOP-Include, danach bei `DATA` und `CONSTANTS` allgemein.
   - `VALUE x` setzt den Startwert. Umsetzung nach dem Standard: Im Hauptprogramm vor dem ersten Statement (beim Laden
     des Programms). In FORM, Baustein und Methode bei jedem Aufruf neu. Im TOP-Include und bei `CLASS-DATA` beim Start
     des Programms. Der Wert wird wie eine Zuweisung übertragen (mit Konvertierung).
   - `CONSTANTS ... VALUE` war schon umgesetzt.
   - `LIKE` für Variablen war schon umgesetzt (`lower/decl.rs`, `lower/stmt.rs`). Neu: `LIKE` zusammen mit `VALUE`.
   - `VALUE` bei `DATA` **ohne** `CLASS-DATA` (Instanz-Attribute im Klassenabschnitt) ist ein Übersetzungsfehler. Die
     Doku zu diesem Fall ist nicht belegt (siehe Annahme A2). Vorher wurde der Wert still ignoriert.
   - Befund B-12 (stiller Fehler, Hauptprogramm) ist damit behoben.
4. **OCCURS tolerieren.** `DATA itab TYPE typ OCCURS n` (ohne `WITH HEADER LINE`) gilt als interne Tabelle des angegebenen
   Zeilentyps. `n` ist nur eine Initialgröße und wirkt nicht. Bei `TYPE TABLE OF typ OCCURS n` hat `OCCURS` keine Wirkung.
   `WITH HEADER LINE` bleibt ein Übersetzungsfehler. `OCCURS` mit `LIKE` oder ohne Zahl ist ebenfalls ein Übersetzungsfehler.
   **Abweichung vom Standard (Projektfestlegung):** Im Standard erzeugt `OCCURS` eine Kopfzeile und setzt eine Initialgröße.
   Die Kopfzeile fehlt hier.
5. **Fehlendes UXX-Include ist kein Fehler.** SAP exportiert `L<gruppe>UXX` nicht. Der Loader prüft das Include nicht
   (`project.rs`, `collect_function_groups` und `load_function_groups_dir`). Dafür gibt es jetzt Unit-Tests. Die Erzeugung
   der `SAPL`-Datei (`INCLUDE LZFGUXX.`) durch `fugrgen` wird nicht geändert.
   **Zusatz:** `EXCEPTIONS others = 0` in `CALL FUNCTION` wird akzeptiert. Die Zahl 0 wird wie jede andere Rückgabenummer
   übernommen. Ist eine Ausnahme mit `others = 0` aufgetreten, setzt der Compiler `SY-SUBRC` auf 0 (Projektfestlegung,
   siehe Annahme A5).

Nicht umzusetzen (Festlegung des Nutzers, später):

- Die Semantik von `REFERENCE` gegenüber `VALUE(x)` (Kopie). Der Compiler übergibt weiterhin per Referenz. Siehe Stufe 2.
- `DATA BEGIN OF` (Übersetzungsfehler bleibt), `TABLES` (Übersetzungsfehler bleibt).
- Zugriff auf Attribute fremder Funktionsgruppen (FR-024, Stufe 2).

## Stufen

- **Stufe 1 (umgesetzt):** Festlegungen 1 bis 5 wie oben. Akzeptanzfälle `m46_*`, Unit-Tests.
- **Stufe 2 (offen): `VALUE(x)` mit Kopie-Semantik.** Ein `VALUE(x)`-Parameter wird im Standard als Kopie übergeben. Der
  Compiler übergibt weiter per Referenz (FR-021, Abweichung „Ausgabe bei Ausnahme“). Die Stufe ändert den Aufruf und den
  Rumpf eines Bausteins und ist nicht begonnen. Festlegung des Nutzers: später.

## Akzeptanzfälle

Präfix `m46_`. Erwartungswerte: ABAP-Standard, oder Projektfestlegung (in `doc/sprache.md`, 5p markiert).

| Fall | Prüft |
|---|---|
| `m46_fugr_optional_changing` | Aufruf ohne den optionalen CHANGING-Parameter, ohne Rückschreiben; EXPORTING-Parameter nicht übergeben; ohne UXX-Include (`src/`, XML mit OPTIONAL bei CHANGING) |
| `m46_fugr_message_id` | TOP-Include mit `FUNCTION-POOL zfg MESSAGE-ID zz.`; der Wert des TOP-Attributs ist 2 |
| `m46_top_value_like` | `VALUE` und `LIKE` im TOP-Include (Startwerte 5, `xy`, 9) |
| `m46_main_value` | `VALUE` im Hauptprogramm (Ausgabe 5 und `ab`) |
| `m46_occurs_tolerated` | `OCCURS 0` als interne Tabelle, Anfügen und Lesen mit `LOOP AT` (4 und 7) |
| `m46_error_with_header_line` | Übersetzungsfehler `WITH HEADER LINE is not supported` |

Die Ausgabe ganzer Zahlen ist 10 Stellen breit, rechtsbündig (Projektfestlegung, `doc/sprache.md`, Abschnitt 6).

Unit-Tests:

- `lower::decl::tests`: Zerlegung von `DATA` (`VALUE`, `OCCURS`, `WITH HEADER LINE`, Fehlerfälle, Name `value`).
- `lower::function::tests`: `VALUE` im TOP-Include wird vor dem Programmrumpf zugewiesen; `others = 0` wird akzeptiert.
- `fugr_xml::tests`: OPTIONAL bei CHANGING wird übernommen; OPTIONAL bei EXPORTING ist ohne Wirkung.
- `project::missing_uxx_tests`: Gruppe ohne `LZFGUXX` lädt über ZIP-Pfad (`collect_function_groups`) und Verzeichnis.

## Annahmen

- **A1 (Startwert im Hauptprogramm und in FORM):** Belegt durch die Doku zu `DATA`-Optionen (`VALUE` wirkt beim Anlegen vor
  `LOAD-OF-PROGRAM`) und zu lokalen Daten in Unterprogrammen (bei jedem Aufruf neu). Die Lage des Startwerts innerhalb eines
  Programms ist nicht im Detail belegt. Umsetzung: vor der ersten Anweisung.
- **A2 (VALUE bei Instanz-Attributen):** Übersetzungsfehler. Nicht belegt. Die Doku zeigt `VALUE` für `CLASS-DATA`, nicht für
  Instanz-Attribute. Der Compiler meldet deshalb einen Fehler, statt still zu ignorieren. Zu klären mit dem Nutzer.
- **A3 (`TYPE i VALUE 5`):** Literale für elementare Typen sind nach der Doku zur Version 7.54 zulässig. Ein Auszug einer
  anderen Quelle nannte Startwerte nur für `string` und `xstring`. Das ist ein Widerspruch. Die Umsetzung folgt der 7.54-Lesart
  (Vermutung). **Offen:** Welcher Releasestand gilt? Der Nutzer entscheidet.
- **A4 (OCCURS):** Projektfestlegung, Abweichung vom Standard (Kopfzeile und Initialgröße).
- **A5 (`EXCEPTIONS others = 0`):** Die Zahl 0 wird übernommen, `SY-SUBRC` ist dann 0. Die Doku sagt nur, dass 0 bei Erfolg
  gesetzt wird. Ob 0 als Rückgabenummer einer Ausnahme zulässig ist, ist nicht belegt (Vermutung).
- **A6 (EXPORTING immer optional):** Belegt durch die Doku zu Funktionsparametern. OPTIONAL bei CHANGING ist belegt.
  Dass ein nicht übergebener optionaler CHANGING-Parameter nicht zurückgeschrieben wird, folgt aus der Doku indirekt
  (Vermutung für den Wortlaut).
- **A7 (MESSAGE-ID):** Die Angabe wird ignoriert. Projektfestlegung, keine Prüfung der Nachrichtenklasse. Die Annahme
  „`MESSAGE` ist ein Übersetzungsfehler“ ist falsch: `MESSAGE e001(zz).` wird übersetzt und bricht zur Laufzeit mit
  `external function module 'message' not implemented` ab (Exit 78). Befund B-15, Entscheidung des Nutzers offen.
- **A8 (Belegstand):** Die Recherche stützte sich auf Suchtreffer, nicht auf vollständig gelesene Seiten. Ein Abgleich
  mit der Doku des Zielreleases ist nötig. Das SAP-System wurde nicht abgefragt.
- **A9 (fugrgen):** Das Verzeichnis `fugrgen/` bleibt unverändert. Eine Anpassung an das echte Format kommt nach der
  parallelen Analyse.
- **A10 (Laufzeit):** `READ TABLE` ist in der Laufzeit nicht umgesetzt (exit 78). Das ist ein eigener Befund (B-13) und
  nicht Teil dieses FR. Der Fall `m46_occurs_tolerated` verwendet deshalb `LOOP AT`.
