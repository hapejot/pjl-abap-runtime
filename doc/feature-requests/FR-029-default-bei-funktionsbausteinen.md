# FR-029: `DEFAULT` bei Parametern von Funktionsbausteinen

Status: umgesetzt (Stufe 1, Literale; Stufe 2 offen). Abschnitt 5u in `doc/sprache.md`.
Beispiel: keines direkt. Auslöser: Nutzerauftrag 2026-12-01.
Stelle im Beispiel: keine.
Voraussetzung: FR-021 (Stufe 1 und 2), FR-025 (Wrapper des dynamischen Aufrufs), FR-026 (XML-Schnittstelle),
FR-027 (Festlegung OPTIONAL), FR-028 (Abschnitte 5s und 5t).

## Problem

Ein Funktionsbaustein kann einen optionalen Parameter mit `DEFAULT` deklarieren. Der Compiler weist das heute ab:
`DEFAULT is not supported for function module parameters yet` (Altform, `abap-compiler/src/lower/function.rs`) und
`DEFAULT is not supported for function module parameters yet (parameter '...')` (XML, `abap-compiler/src/fugr_xml.rs`).
Ein Programm mit `DEFAULT` lässt sich deshalb nicht übersetzen. Der Wert, den der Baustein bei fehlendem Aufrufparameter
erhalten soll, fehlt.

## Festlegungen

Belegt ist nur, was ausdrücklich so vermerkt ist. Die Belege stammen aus einer Suche (Schnipsel der ABAP-Doku, kein
Volltext) und aus dem Code. Ein SAP-System wurde nicht angesprochen.

- **F1 (Annahme des Nutzers, im Code belegt): Optionaler Parameter ohne `DEFAULT` erhält den Initialwert seines Typs.**
  Der Compiler macht das schon: beim statischen Aufruf legt `abap-compiler/src/codegen/function.rs` für einen nicht
  übergebenen Parameter ein Temporär an und setzt es mit `init_value` (Zeile um 211), im Wrapper des dynamischen
  Aufrufs (FR-025) ebenso (Zeile um 458). Die ABAP-Doku (Schnipsel, sap-specialist) sagt sinngemäß, dass OPTIONAL den
  formalen Parameter typgerecht initialisiert. Der Wortlaut „Initialwert“ ist nicht wörtlich belegt. Änderung am Code
  nicht nötig.
- **F2 (Annahme, Doku sinngemäß): `DEFAULT literal` ersetzt den fehlenden Parameter.** Der Wert wird wie eine Zuweisung
  des Literals in den Typ des Parameters übernommen (`store` im Codegen). Im Rumpf ist der Parameter mit dem Literal
  belegt. Die Doku (Schnipsel) nennt die Umwandlung des Literals in den Typ; der Fall `DEFAULT 'X'` bei `TYPE i` ist
  nicht belegt.
- **F3 (Projektfestlegung, Stufe 1): Konstanten und Namen nach `DEFAULT` sind ein Übersetzungsfehler.** Die Meldung nennt
  den Namen, z. B. `DEFAULT 'ABAP_FALSE' ...`. Die Doku (Schnipsel) nennt als Operand „beliebiges sichtbares
  Datenobjekt“, Konstanten und Parameternamen nicht ausdrücklich. Die Auswertung ist offen (siehe unten).
- **F4 (Projektfestlegung des Nutzers, nicht belegt): `DEFAULT` ohne `OPTIONAL` ist ein Übersetzungsfehler.**
  Gegenhinweis: Die Doku-Syntax (Schnipsel METHODS) zeigt `[OPTIONAL|{DEFAULT def}]`, also als Alternativen. Dann wäre
  `DEFAULT` allein gültig und impliziert Optionalität. Die Festlegung gilt trotzdem, bis der Nutzer entscheidet
  (siehe offene Punkte).
- **F5 (Projektfestlegung, Stufe 1): `DEFAULT` nur bei `IMPORTING`.** Bei `TABLES` und `CHANGING` ist es ein
  Übersetzungsfehler (Festlegung des Nutzers, Punkt 5). Bei `EXPORTING` ist es ebenfalls ein Fehler, weil Ausgabeparameter
  keine Vorgabe für den Eingang haben. Die Ausweitung auf `EXPORTING` ist eine eigene Festlegung.
- **F6 (Projektfestlegung): nur elementare Typen.** `DEFAULT` gilt für `c`, `string`, `i`, gepackte Zahlen (`p`) und
  `d`. Bei anderen Typen (Struktur, Tabelle, Referenz, Interface) ist es ein Übersetzungsfehler. Begründung: ein Literal
  passt nur zu elementaren Typen.
- **F7 (XML, FR-026): Der Wert im Element `DEFAULT`.** Nach der XML-Dekodierung (`&apos;` wird ein `'`) steht dort der
  ABAP-Quelltext des Literals, z. B. `' '` oder `0`. Literale werden übernommen. Namen werden nach F3 abgelehnt. Die
  Kopfzeile, die aus der XML erzeugt wird, trägt `OPTIONAL DEFAULT <literal>` (dieselbe Form wie die Altform).
- **F8 (Widerspruch, Festlegung des Nutzers): Gibt es `DEFAULT` in der Altform und in der XML, ist es ein
  Übersetzungsfehler.** Die Prüfung ist schon durch FR-026, Regel c, gegeben: Hat die Kopfzeile Parameter und gibt
  es einen XML-Eintrag, ist es ein Fehler. Eine zweite Prüfung entfällt, weil sie nicht erreichbar ist.

Umsetzung der Werte: Der Aufrufer (statisch und Wrapper) setzt das Literal ein. Das Literal ist konstant, es wird im
Kontext des Aufrufers ausgewertet.

## Stufen

- **Stufe 1 (Literale, umgesetzt):** Parser der Altform (`function_params`, Entnahme von `DEFAULT <literal>` vor
  `parse_params`), Feld `default` in `FuncParam`, Übernahme in den Codegen (statischer Aufruf und Wrapper), XML
  (`read_param`, `header_text`), Ablehnungen F3, F4, F5, F6.
- **Stufe 2 (offen):** Konstanten und Namen als Operand (F3). Vor der Umsetzung ist die Auswertung zu klären (offene
  Punkte).

## Akzeptanzfälle

Präfix `m50_`. Erwartungswerte: ABAP-Semantik (F1, F2, Doku sinngemäß) und Projektfestlegungen (F3 bis F6), in
`doc/sprache.md`, Abschnitt 5u, markiert.

| Fall | Prüft |
|---|---|
| `m50_fm_default_literal` | `IMPORTING iv_x TYPE c DEFAULT 'X' OPTIONAL`, Aufruf ohne `iv_x`; der Rumpf zeigt `X` (F2) |
| `m50_fm_default_initial` | optionaler Parameter ohne `DEFAULT`, Aufruf ohne ihn; Ausgabe leer bei `c`, `0` bei `i` (F1) |
| `m50_fm_default_given` | Aufruf mit Wert überschreibt das `DEFAULT` (F2) |
| `m50_fm_default_dynamic` | derselbe Baustein über `CALL FUNCTION lv_name` ohne Parameter; der Wrapper setzt das `DEFAULT` (F2, FR-025) |
| `m50_fm_default_xml` | Baustein mit XML-Eintrag: `DEFAULT ' '` und `DEFAULT 0`, Aufruf ohne Parameter (F7) |
| `m50_error_default_constant` | `DEFAULT ABAP_FALSE`: Übersetzungsfehler mit dem Namen (F3) |
| `m50_error_default_not_optional` | `DEFAULT` ohne `OPTIONAL`: Übersetzungsfehler (F4, Projektfestlegung) |
| `m50_error_default_changing` | `DEFAULT` bei `CHANGING`: Übersetzungsfehler (F5) |
| `m50_error_default_xml_constant` | XML-Eintrag mit `DEFAULT ABAP_FALSE`: Übersetzungsfehler (F3, F7) |

Unit-Tests: `abap-compiler/src/lower/function.rs` (Parser der Altform mit DEFAULT, Ablehnungen) und
`abap-compiler/src/fugr_xml.rs` (Lesen des DEFAULT-Elements, `header_text`).

## Offene Punkte

- **Konstanten und Namen als `DEFAULT`-Operand (F3, Stufe 2).** Auswertung offen: beim Übersetzen den Wert der Konstante
  aufnehmen (z. B. `ABAP_FALSE` = `' '`) oder zur Laufzeit auswerten? Die Doku (Schnipsel) sagt „beliebiges sichtbares
  Datenobjekt“. Für DDIC-Konstanten fehlt der Wert im Compiler. Nutzerentscheidung nötig.
- **`DEFAULT` ohne `OPTIONAL` (F4).** Die Syntax-Schnipsel sprechen für Alternativen (`OPTIONAL|DEFAULT`). Wenn das so
  gilt, ist F4 falsch und `m50_error_default_not_optional` wäre zu ändern. Vor der Abnahme vom Nutzer entscheiden lassen.
- **Umwandlung eines Literals in den Typ (F2).** Ein nicht passendes Literal (z. B. `DEFAULT 'X'` bei `TYPE i`) ist in
  der Doku nicht belegt. Die Umsetzung folgt der Zuweisung. Ob das ein Übersetzungs- oder Laufzeitfehler ist, ist offen.
- **`DEFAULT` bei `EXPORTING` und Typen außer F6** sind Projektfestlegungen (F5, F6).
- **FORM:** `parse_params` in `abap-compiler/src/lower/decl.rs` überspringt `DEFAULT` bei FORM still. Das ist nicht Teil
  von FR-029 und wurde nicht geändert. Es gehört in die Liste der beobachteten Fehler (B-Reihe), falls der Nutzer das
  so führen will.
- **Zielrelease.** Nicht gegen ein SAP-System geprüft. Der Wortlaut der Doku ist nicht vollständig belegt (nur
  Suchschnipsel).
- **Ausgabebreite von `WRITE` bei `i` (Beobachtung, nicht Teil von FR-029).** Eine ganze Zahl 0 wird mit 9 Leerzeichen
  davor ausgegeben (10 Zeichen). Ob der ABAP-Standard 11 Zeichen verlangt, ist nicht belegt. Die Akzeptanzfälle
  vermeiden deshalb `WRITE` bei Zahlen und prüfen mit `IF ... = 0`.
- **Zählung der Formen im Export** (16 Gruppen, 81 `DEFAULT`-Zeilen) steht in `doc/sprache.md`, Abschnitt 5u.
