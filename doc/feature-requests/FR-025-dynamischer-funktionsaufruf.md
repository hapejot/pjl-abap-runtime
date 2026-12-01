# FR-025: Dynamischer Funktionsaufruf (`CALL FUNCTION lv_name`)

Status: umgesetzt (Stufe 1, 2026-12-01; Stufe 2 `TABLES`, 2026-12-01, siehe unten). Stand, Abweichungen und Akzeptanzfälle stehen unten und in `doc/sprache.md`, Abschnitt 5q und 5r.
Beispiel: keines direkt.
Stelle im Beispiel: keine.
Voraussetzung: FR-021 (umgesetzt), FR-024 (Funktionsgruppen als Klasse, für den Gruppenkontext).
Festlegungen des Nutzers (2026-12-01): zunächst nur Bausteine des übersetzten Programms (geschlossene Welt, „später ggf. mehr“);
ein unbekannter Name zur Laufzeit ist ein Laufzeitfehler.

## Problem

`CALL FUNCTION lv_name` (der Name steht in einer Variablen) endet heute mit Exit 78. Das ist ein stiller Abbruch zur
Laufzeit, wie bei B-4 und B-11. Dynamische Aufrufe sind in der ABAP-Praxis üblich (Auswahl eines Bausteins anhand
von Konfiguration oder Tabelleneinträgen).

## Echtes ABAP

- `CALL FUNCTION name` mit einem Feld (ohne Anführungszeichen) ruft den Baustein auf, dessen Name im Feld steht.
  Der Name wird ohne Berücksichtigung der Groß-/Kleinschreibung aufgelöst. Führende und nachgestellte Leerzeichen
  sind ohne Bedeutung.
- Parameter (`EXPORTING`, `IMPORTING`, `CHANGING`, `EXCEPTIONS`) werden zur Laufzeit angepasst. Der Typ wird nicht
  zur Übersetzungszeit geprüft.
- Die Ausnahmen aus `EXCEPTIONS` gelten wie beim statischen Aufruf (`SY-SUBRC` aus der Nummer).

Belegt: Die Keyword-Doku beschreibt den dynamischen Aufruf (Name im Feld). Der Dump-Name bei unbekanntem Baustein ist
nicht belegt. Die Festlegung 3 des Nutzers (Laufzeitfehler) ist die Projektentscheidung.

## Vorschlag für abapc

**Ablauf:**

1. Der Compiler erzeugt für jeden Baustein des Programms (FR-021, FR-024) einen Wrapper mit einheitlicher Signatur.
   Der Wrapper bekommt ein Array von Argumentbeschreibungen: Name, Richtung, Zeiger, Typdeskriptor (wie bei
   Feldsymbolen, `codegen/stmt.rs:644`). Er prüft Namen, Richtung, Typ und Länge jedes Parameters, ruft dann den
   Baustein auf und gibt den Ausnahmecode zurück.
2. Der Compiler erzeugt eine globale Tabelle: Name (Kleinschreibung) → Wrapper.
3. Am Aufrufort sind Parameternamen, Richtung und Ausnahmeliste zur Übersetzungszeit bekannt. Der Compiler baut
   daraus das Argumentarray. Nur der Name kommt zur Laufzeit.
4. Die Laufzeit (`abap-rt`) sucht den Namen (ohne Leerzeichen am Ende, ohne Groß-/Kleinschreibung) in der Tabelle.
   Dann ruft sie den Wrapper auf und bildet den Ausnahmecode auf die Nummer des Aufrufers ab.

**Fehlerfälle (zur Laufzeit):**

- Name nicht in der Tabelle: Laufzeitfehler, Exit-Code 1, Meldung mit dem Namen.
- Parameter nicht im Baustein: Laufzeitfehler.
- Typ, Länge oder Richtung passt nicht: Laufzeitfehler mit Parametername.
- Pflichtparameter fehlt: Laufzeitfehler.
- Ausnahme des Bausteins ohne Zuordnung: Laufzeitfehler (wie FR-021).

## Abgrenzung

- Nur Bausteine des übersetzten Programms (geschlossene Welt). Bausteine aus dem SAP-System: FR-023, Dynamik dort
  später.
- Keine Prüfung der Typen zur Übersetzungszeit. Die Zuordnung der Argumente bleibt eine Laufzeitprüfung.
- `TABLES` (Stufe 2 aus FR-021) gehört in die Stufen dieses FR. Seit FR-021 Stufe 2 ist es umgesetzt (siehe Stufe 2 unten).
- Keine Auflösung von Namen aus Konfigurationsdateien oder anderen Programmen.

## Stufen

- **Stufe 1:** Dynamischer Name, Parameter wie beim statischen Aufruf (skalar und Struktur), Laufzeitfehler bei
  unbekanntem Namen und bei Typkonflikt, Ausnahmen über die Liste des Aufrufers.
- **Stufe 2:** Tabellenparameter (`TABLES`), sobald FR-021 Stufe 2 umgesetzt ist. Umgesetzt, siehe unten.

## Auswirkung

- `abap-compiler/src/lower/stmt.rs` und `lower/function.rs`: `CALL FUNCTION` mit Variablenname (heute Exit 78).
- `abap-compiler/src/codegen/function.rs`: Wrapper je Baustein, Argumentarray am Aufruf, Tabelle.
- `abap-rt/src/` (neues Modul `function.rs` oder Erweiterung der Laufzeit): Suche und Aufruf des Wrappers.
- `doc/sprache.md`, Abschnitt 5 („Erkannt“: dynamischer Aufruf mit Exit 78) und neuer Abschnitt.
- Akzeptanzfälle (Präfix `m44_`, Zahl vorläufig): `m44_dyn_call_basic`, `m44_dyn_call_case_insensitive`
  (Name in Großbuchstaben und mit Leerzeichen), `m44_dyn_call_exceptions`, `m44_dyn_call_changing`,
  `m44_error_dyn_unknown_name` (Laufzeitfehler), `m44_error_dyn_type_mismatch` (Laufzeitfehler).

## Offene Punkte

- Dump-Name und Meldung bei unbekanntem Namen (Projektfestlegung, Doku prüfen).
- Ob ein Name, der einen Baustein der Gruppe nicht eindeutig benennt, Fehler oder Auswahl ist. Vorschlag: Fehler (Namen sind eindeutig, FR-024).
- Verhalten bei sehr vielen Bausteinen: lineare Suche genügt für kleine Programme, Vorschlag: sortierte Tabelle mit Binärsuche, wenn nötig.

## Stand der Umsetzung (Stufe 1, 2026-12-01)

Umgesetzt: `CALL FUNCTION lv_name` mit einem Zeichenfeld als Name. Der Compiler erzeugt je Baustein einen Wrapper,
die Tabelle `abap_dyn_table` und das Argumentarray am Aufruf. Die Laufzeit (`abap-rt/src/function.rs`) sucht den
Namen binär, prüft die Argumente im Wrapper über `abap_rt_dyn_bind` und bildet die Ausnahmen auf die Nummern des
Aufrufers ab. Unbekannter Name, Parameterfehler und unbehandelte Ausnahme sind Laufzeitfehler mit Exit-Code 1.
Akzeptanzfälle: `m44_dyn_call_*` (7) und `m44_error_dyn_*` (4), Abschnitt 5q in `doc/sprache.md`.

## Stand der Umsetzung (Stufe 2, `TABLES`, 2026-12-01)

Umgesetzt: `CALL FUNCTION lv_name TABLES t = var` mit einem Baustein, dessen Schnittstelle `TABLES` hat. Die Entscheidung
aus dem Auftrag (Festlegung 6) ist also umgesetzt: TABLES wird im dynamischen Aufruf unterstützt, sobald der Baustein es
verlangt. Die Übergabe ist wie beim statischen Aufruf per Referenz. Der Aktualparameter muss eine Variable sein.

- Laufzeitrichtung 3 (`DIR_TABLES`, `abap-rt/src/function.rs`). Die Gegenrichtung ist `TABLES` selbst.
- Der Typdeskriptor der Tabelle ist Art 100 + Art des Zeilentyps, mit Länge und Struktur-Id wie beim Zeilentyp
  (`abap-compiler/src/codegen/function.rs`, `dyn_key`). Der Vergleich bleibt eine Gleichheit der Deskriptoren.
- Ein Zeilentyp, der nicht passt, ist ein Laufzeitfehler (`CALL_FUNCTION_PARAM_TYPE`, Akzeptanzfall
  `m47_error_dyn_tables_type`).
- Akzeptanzfall `m47_dyn_tables` (Aufruf mit Summe über die Zeilen).

Offen: Ob der ABAP-Standard den dynamischen Aufruf mit TABLES vorsieht, ist nicht belegt (Teilbeleg: sap-specialist,
nur Suchtreffer). Die Umsetzung ist eine Projektfestlegung. Gleichheit des Zeilentyps wie in FR-025, Festlegung 4.
Details: `doc/sprache.md`, Abschnitt 5r, P6.

Abweichungen und Annahmen:

1. Führende Leerzeichen im Namen werden ebenfalls entfernt. Der Auftrag nannte nur nachgestellte; die FR-Angabe
   (führend und nachgestellt) ist übernommen. Nicht gegen die SAP-Doku belegt.
2. Dump-Bezeichnungen (`CALL_FUNCTION_NOT_FOUND`, `CALL_FUNCTION_PARAM_*`) und der Wortlaut der Laufzeitfehler sind
   Projektfestlegung. Die SAP-Doku dazu ist nicht belegt.
3. Ein Name in der EXCEPTIONS-Liste, den der Baustein nicht kennt, hat keine Wirkung. Der statische Aufruf
   weist ihn ab. Projektfestlegung, nicht gegen die SAP-Doku belegt.
4. Der Typvergleich zur Laufzeit ist ein Vergleich von Art, Länge und (bei Strukturen) dem Strukturtyp. Er ist
   strenger als die FR-Vorgabe „Typ und Länge“ nur bei Strukturen: gleiche Größe allein genügt nicht.
5. Ein Name aus einer Zeichenkette (`string`) ist ein Übersetzungsfehler (Stufe 1).
6. Gepackte Zahlen und Referenzen können nicht als dynamische Aktualparameter übergeben werden. Tabellen gehen seit
   FR-021 Stufe 2 nur als `TABLES`-Parameter (siehe Stand Stufe 2 unten). Ein
   Variable dieses Typs ergibt beim Aufruf den Typfehler, ein Ausdruck ist ein Übersetzungsfehler.
7. Die Prüfung der Argumente liegt in der Laufzeitfunktion `abap_rt_dyn_bind`, die der Wrapper aufruft. Der Wrapper
   selbst setzt nur die Initialwerte fehlender optionaler Parameter und ruft den Baustein auf.
8. Vor dem Schreiben wurde das Verhalten nicht über den sap-specialist oder die ABAP-Doku belegt. Offen sind
   insbesondere: führende Leerzeichen im Namen (Punkt 1), Namen in EXCEPTIONS ohne Entsprechung (Punkt 3) und die
   Typregeln für dynamische Aufrufe. Die Akzeptanzfälle prüfen die ABAP-Semantik des Aufrufs, nicht die Meldungen.
