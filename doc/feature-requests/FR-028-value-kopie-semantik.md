# FR-028: Kopie-Semantik von `VALUE(x)` bei FORM, Methoden und Funktionsbausteinen

Status: umgesetzt (Stufe 1, 2026-12-01; Stufe 2, 2026-12-01). Abschnitte 5s und 5t in `doc/sprache.md`.
Beispiel: keines direkt. Auslöser: Befund der Übergabe per Referenz bei allen Parametern (FR-021, Abweichung „Ausgabe
bei Ausnahme“). Nachfolger von FR-027, Stufe 2 (dort als offen geführt).
Stelle im Beispiel: keine.
Voraussetzung: FR-021 (Stufe 1 und 2), FR-001 (Methoden, IMPORTING), FR-027 (Stufe 1).

## Problem

Der Compiler übergibt alle Parameter per Referenz (Zeiger auf den Speicher des Aufrufers). Das gilt für FORM, Methoden und
Funktionsbausteine. Eine Kopie gibt es nicht. Folgen:

1. `FORM f USING VALUE(x)` und `METHODS m IMPORTING VALUE(x)` ergeben eine Änderung des Aufrufers, wenn der Rumpf `x`
   schreibt. Der Standard lässt den Aufrufer unverändert.
2. `VALUE(x)` in der Kopfzeile eines Funktionsbausteins (Altform) ist ein Übersetzungsfehler
   (`Parameter 'VALUE' without TYPE/LIKE is not supported`). In einer Methode wird `VALUE(x)` still zu `x` (der Parser
   entfernt die Klammer, die Angabe geht verloren). In einer FORM scheitert das Parsen.
3. Bei einer Ausnahme, die die Prozedur verlässt, hat der Aufrufer bei `EXPORTING`/`CHANGING` mit `VALUE` schon den
   geänderten Wert gesehen. Der Standard schreibt dann nicht zurück (FR-021, Abweichung „Ausgabe bei Ausnahme“).

## Festlegungen

Regeln aus dem ABAP-Standard. Die Angaben stammen aus einem Bericht des sap-specialist, Auszügen der Doku, Suchtreffern
und einer nur lesenden Prüfung der Zeilenform. Ein SAP-System wurde für die Regeln nicht geändert.

- **R1 (belegt): `VALUE` bei `EXPORTING` oder `CHANGING`.** Beim Aufruf wird eine Kopie des Aktualparameters angelegt
  (hinein). Zurückgeschrieben wird nur, wenn die Prozedur ohne Fehler endet. Bei einer Ausnahme, die die Prozedur verlässt
  (RAISE, Klassenausnahme), bleibt der Aktualparameter unverändert.
- **R2 (belegt): `VALUE` bei `IMPORTING`.** Kopie hinein. Die Wirkung ist nur für Schreibzugriff sichtbar, und
  `IMPORTING` ist im Rumpf nicht schreibbar. Es gibt also kein Zurückschreiben.
- **R3 (belegt, Standard): Ohne `VALUE` bei Methoden ist die Übergabe per Referenz.** `CHANGING` ohne `VALUE` wirkt sofort,
  auch bei einer Ausnahme. `IMPORTING` ohne `VALUE` darf im Rumpf nicht geschrieben werden. Ein Schreibzugriff ist ein
  Übersetzungsfehler (Festlegung des Nutzers: Fehler, nicht Warnung).
- **R4 (belegt): `RETURNING` ist immer `VALUE`.** `RETURNING` darf nicht zusammen mit `EXPORTING` oder `CHANGING` stehen.
  Ein Konstruktor hat nur `IMPORTING`.
- **R5 (teilbelegt): `TABLES`-Parameter in Bausteinen sind per Referenz.** Für `VALUE` auf Tabellen gibt es keinen belegten
  Standard. Festlegung: `VALUE` bei `TABLES` ist ein Übersetzungsfehler mit englischer Meldung, bis der Standard geklärt ist.

Projektfestlegungen (nicht belegt, als solche in `doc/sprache.md`, 5s markiert):

- **P1: Bausteine ohne `VALUE` bleiben bei Referenz.** Festlegung des Nutzers (2026-12-01): Der Standard für
  Funktionsbausteine ist Referenz. Ein ausdrückliches `VALUE(x)` wird mit Kopie umgesetzt. Hat der Baustein einen
  Kommentarblock, gilt der Block (Q3, Abschnitt 5t). Ohne Block gilt die Altform in der Kopfzeile.
- **P2: `VALUE x` ohne Klammern ist ein Übersetzungsfehler.** Der Standard kennt in Parameterdefinitionen die Form
  `VALUE(x)`. Die Form ohne Klammern ist hier nicht übernommen (Annahme, nicht gegen die Doku geprüft). Der Auftrag nannte
  beide Formen; diese Abweichung ist bewusst.
- **P3: Der Ausnahmepfad eines Bausteins** (`RAISE` mit einer Ausnahme des Bausteins, FR-021) zählt wie eine Ausnahme, die die
  Prozedur verlässt. Es wird nicht zurückgeschrieben.
- **P4: `VALUE` bei Tabellen in FORM und Methoden** (keine `TABLES`-Parameter) ist eine Kopie der ganzen Tabelle, wie
  eine Zuweisung. Die Regel ist nicht belegt, sie folgt aus R1 und R2.

Umsetzung der Kopie: Der Rumpf sieht den Parameter als lokale Variable. Am Eintritt wird der Aktualparameter hineinkopiert,
am normalen Ende (RETURN und Rumpfende) zurückkopiert, wenn der Parameter `EXPORTING` oder `CHANGING` ist. Der Ausnahmepfad
hat einen eigenen Austritt ohne Rückkopie (`exit_exc`, `abap-compiler/src/codegen/routines.rs`).

## Stufen

- **Stufe 1 (umgesetzt):** Parser (`VALUE(x)` in FORM, Methoden und der Altform von Bausteinen, Abweisung von `VALUE x`),
  Kopie hinein und zurück mit getrenntem Ausnahmeaustritt, Übersetzungsfehler für `TABLES` mit `VALUE`, Prüfung
  `RETURNING` zusammen mit `EXPORTING`/`CHANGING` (R4). Der Schreibschutz für `IMPORTING` (R2, R3) gilt wie bisher.
- **Stufe 2 (umgesetzt, Abschnitt 5t):** Der Kommentarblock der Bausteine (`*"`-Zeilen nach der `FUNCTION`-Anweisung) ist
  die Quelle, wenn er vorhanden ist. `VALUE(x)` setzt die Kopie, `REFERENCE(x)` und fehlende Angabe bleiben bei Referenz
  (P1), auch bei `VALUE(x)` in der Altform (Festlegung des Nutzers, 2026-12-01). Ohne Block gilt die Altform. Die XML
  trägt keine `VALUE`-Angabe. Fehler bei unbekanntem Namen, doppelter Angabe, Widerspruch zur Altform und `VALUE` bei `TABLES`.
  `fugrgen` schreibt `REFERENCE(...)`, außer die Eingabe nennt `VALUE`.

## Akzeptanzfälle

Präfix `m48_`. Erwartungswerte: ABAP-Standard (R1 bis R5), oder Projektfestlegung (P1 bis P4 in `doc/sprache.md`, 5s).

| Fall | Prüft |
|---|---|
| `m48_form_value_using` | `FORM f USING VALUE(x)`: Änderung im Rumpf; der Aktualparameter bleibt unverändert (R1) |
| `m48_form_value_changing` | `FORM f CHANGING VALUE(x)`: Änderung im Rumpf; der Aktualparameter ist nach dem normalen Ende geändert (R1) |
| `m48_method_value_exception` | Methode mit `EXPORTING VALUE(x)` und `CHANGING VALUE(x)`; Änderung, dann `RAISE EXCEPTION`; der Aufrufer sieht nach `TRY`/`CATCH` den alten Wert (R1) |
| `m48_method_reference_changing` | `CHANGING` ohne `VALUE`, gleiche Konstellation; der Aufrufer sieht die Änderung auch nach der Ausnahme (R3) |
| `m48_method_importing_value_read` | `IMPORTING VALUE(x)`: Lesen im Rumpf, Ausgabe (R2) |
| `m48_form_value_table_struct` | FORM `CHANGING VALUE` mit Tabelle und Struktur: Rückkopie beim normalen Ende (R1, P4) |
| `m48_error_importing_value_write` | Schreibzugriff auf `IMPORTING VALUE`: Übersetzungsfehler (R2) |
| `m48_error_importing_write` | Schreibzugriff auf `IMPORTING` ohne `VALUE`: Übersetzungsfehler (R3) |
| `m48_error_value_tables` | `VALUE` bei einem `TABLES`-Parameter: Übersetzungsfehler (R5, P-Festlegung) |
| `m48_fm_value_header` | Funktionsbaustein mit `VALUE(x)` in der Kopfzeile (Altform, Gruppe in `src/`); der Aktualparameter bleibt bei `RAISE` unverändert (P1, P3) |

Unit-Tests: `abap-compiler/src/lower/mod.rs` (Parser: FORM, Methoden, `!VALUE`, `VALUE x`, RETURNING mit EXPORTING) und
`abap-compiler/src/lower/function.rs` (Kopf des Bausteins, `TABLES`). Die Austrittspfade (normales Ende mit Rückkopie,
Ausnahme ohne Rückkopie) prüfen die Akzeptanzfälle `m48_method_value_exception` und `m48_fm_value_header`.

## Akzeptanzfälle Stufe 2

Präfix `m49_`. Erwartungswerte: R1 und R3 sowie Festlegungen Q1 bis Q7 in `doc/sprache.md`, 5t.

| Fall | Prüft |
|---|---|
| `m49_fm_block_value_copy` | `EXPORTING VALUE(...)` im Kommentarblock, ohne Altform-`VALUE`: Änderung ist nach dem normalen Ende sichtbar (R1, Q2) |
| `m49_fm_block_value_exception` | derselbe Baustein mit `RAISE`: der Aufrufer sieht den alten Wert (R1, P3) |
| `m49_fm_block_reference_default` | `EXPORTING` ohne Angabe im Block: die Änderung ist auch nach `RAISE` sichtbar (R3, P1) |
| `m49_fm_block_missing_is_reference` | Altform `VALUE(ev_x)`, Block nennt `ev_x` nicht: Änderung nach normalem Ende und nach `RAISE` sichtbar (Q3, R3, P1) |
| `m49_error_block_unknown_param` | Block nennt `VALUE(IV_X)`, die Schnittstelle hat kein `IV_X` (Q5) |
| `m49_error_block_conflict` | Kopfzeile `EXPORTING VALUE(EV_X)`, Block `REFERENCE(EV_X)` (Q4) |

Unit-Tests: `inspect/abap/parser.rs` (`interface_marks_*`), `lower/function.rs` (`block_*`, `parameter_without_mark_*`).
Die m45-Fälle haben Blöcke mit `VALUE`. Ihre Ausgabe bleibt gleich (siehe 5t).

## Offene Punkte

- **Standardübergabe von Funktionsbausteinen ohne `VALUE` (P1).** Entschieden: Referenz (Nutzer, 2026-12-01). Umgesetzt in
  Stufe 2.
- **Zielrelease.** Grob S/4HANA 2025, Nutzer: „muss nicht 100 % passen“. Verhalten gegen dieses Release nicht geprüft.
- **Kommentarblöcke der Bausteine** (Befund aus Stufe 1): **behoben** in Stufe 2 (Abschnitt 5t). abapc liest den Block.
  Offen bleibt, ob SAP den Block als Quelle der Übergabe behandelt (Festlegung des Nutzers, nicht gegen SAP geprüft).
- **`VALUE x` ohne Klammern (P2)**: Ablehnung ist eine Annahme, die noch zu belegen ist.
- **Konstruktor nur `IMPORTING` (R4)**: nicht geprüft, siehe Umsetzung der Stufe 1.
- **Abweichung 6 aus FR-021** (Ausgabe sichtbar bei Ausnahme): für FORM und Methoden behoben; für Bausteine behoben,
  Standardübergabe per Referenz (P1) ist Festlegung.
- **Zielrelease und SAP-Verhalten** der Festlegungen Q1 bis Q8: nicht gegen ein SAP-System geprüft.
