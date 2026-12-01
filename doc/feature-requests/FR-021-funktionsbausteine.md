# FR-021: Funktionsbausteine definieren und lokal aufrufen (`FUNCTION` … `ENDFUNCTION`, `CALL FUNCTION`)

Status: umgesetzt (Stufe 1, 2026-12-01). Stand, Abweichungen und Akzeptanzfälle stehen unten und in `doc/sprache.md`, Abschnitt 5m.
Beispiel: keines direkt (allgemeine Sprachfunktion). Vorbereitung für FR-023 (Remote Function Calls).
Stelle im Beispiel: keine.
Befund: `CALL FUNCTION` ist heute im Code erkannt und endet zur Laufzeit mit Exit 78
(`doc/sprache.md`, Abschnitt 5, „Erkannt“; `abap-rt/src/lib.rs`, `abap_rt_external_call`). Der Parser kennt
`FUNCTION … ENDFUNCTION` schon (`abap-compiler/src/inspect/abap/parser.rs`, Zeile 512), Lowering und Codegen nicht.

## Problem

Ein Programm kann keine eigenen Funktionsbausteine definieren und keinen lokalen Baustein aufrufen. Ein Aufruf
ist heute ein stiller Laufzeitabbruch (verwandt mit B-4 und B-11). Das ist zu ersetzen durch:
eine Übersetzungsprüfung und eine echte Ausführung.

## Echtes ABAP

- Funktionsbausteine gehören zu einer Funktionsgruppe (FUGR). Die Definition steht in einem Include der Gruppe
  (`FUNCTION name IMPORTING … EXPORTING … CHANGING … TABLES … EXCEPTIONS … .` bis `ENDFUNCTION.`).
- Schnittstelle: `IMPORTING`, `EXPORTING`, `CHANGING`, `TABLES` (veraltet, aber in Klassikern vorhanden), `EXCEPTIONS`.
- Aufruf: `CALL FUNCTION 'NAME' EXPORTING … IMPORTING … CHANGING … TABLES … EXCEPTIONS fehler = 1 … .`
- `RAISE fehler` im Baustein beendet den Aufruf und setzt `SY-SUBRC` auf die Nummer der Ausnahme aus `EXCEPTIONS`.
  Ohne passende Zuordnung ist die Ausnahme ein Laufzeitfehler.
- Ein Parameter ohne Typangabe ist ein Fehler im Baustein. Die Typen sind wie bei Methodenparametern festgelegt.

Belegt: SAP-Keyword-Doku (Funktionsbaustein, `CALL FUNCTION`, `RAISE`). Die genaue Meldung bei unbekanntem Namen
und Laufzeitfehler ist eine Projektfestlegung, nicht belegt.

## Festlegungen

1. **Zugehörigkeit:** Ein Baustein gehört zu einer Funktionsgruppe. Die Gruppe ist eine Datei oder ein Include,
   wie im abapGit-Format (FUGR). Entscheidung des Nutzers: pro Funktionsgruppe.
2. **Auflösung zur Übersetzungszeit:** Der Name in `CALL FUNCTION 'NAME'` wird gegen die Bausteine der Quellen
   aufgelöst. Unbekannte Namen sind Übersetzungsfehler, keine Laufzeitfehler.
3. **Schnittstellenprüfung:** Parameternamen, Richtung und Typen werden beim Aufruf gegen die Definition geprüft
   (wie bei Methodenaufrufen).
4. **`SY-SUBRC`:** Ohne Ausnahme bei Erfolg 0. Eine Ausnahme aus `EXCEPTIONS` setzt die Nummer. Die Nummern sind
   die Reihenfolge in der Liste (1, 2, …), nicht der Name.
5. **Keine Abhängigkeit von Ausnahmeklassen:** `RAISE` ohne Klasse (klassische Ausnahme) ist der Umfang.

## Abgrenzung (bewusst nicht im Umfang)

- `STARTING NEW TASK`, `IN BACKGROUND TASK`, `PERFORMING`, `CALLING`, Update-Bausteine (`IN UPDATE TASK`).
- `DESTINATION` (das ist FR-023).
- Ausnahmeklassen für Bausteine.
- `TABLES`-Parameter nur als Tabellenparameter wie in FR-002 (kein Sonderweg für Strukturen mit Kopfzeile).

## Stufen

- **Stufe 1:** `FUNCTION`/`ENDFUNCTION` in einer Funktionsgruppe, `CALL FUNCTION` mit `EXPORTING`, `IMPORTING`,
  `CHANGING`, `EXCEPTIONS`/`RAISE`. Nur skalare und Strukturparameter.
- **Stufe 2:** `TABLES`-Parameter (wie FR-002, Tabellenparameter).
- **Stufe 3:** Mehrere Funktionsgruppen als Quelle (wie FR-009).

## Auswirkung

- `abap-compiler/src/lower/` (Routinen für Bausteine, Aufruf, Auflösung des Namens), `codegen/` (Aufruf wie FORM),
  `lower/stmt.rs` (`CALL FUNCTION`, bisher `ExternalOperation`).
- `doc/sprache.md`, Abschnitt 5 und neuer Abschnitt 5m.
- Akzeptanzfälle (Präfix `m40_`, Zahl vorläufig): `m40_function_basic`, `m40_function_exceptions` (SY-SUBRC bei
  `RAISE`), `m40_function_changing`, `m40_error_unknown_function` (Übersetzungsfehler),
  `m40_error_wrong_parameter` (Übersetzungsfehler).
- Unit-Tests in `lower` für die Auflösung des Namens.

## Offene Punkte

- Meldungswortlaut für unbekannte Bausteine (Projektfestlegung).
- Ob `CALL FUNCTION` ohne `EXCEPTIONS` bei `RAISE` abbricht (Standard: ja, Laufzeitfehler). Vorschlag: übernehmen.
  Übernommen: ohne passende Zuordnung Laufzeitfehler, Exit-Code 1.

## Stand der Umsetzung (Stufe 1)

Umgesetzt: `FUNCTION`/`ENDFUNCTION` (Kopf mit `IMPORTING`, `EXPORTING`, `CHANGING`, `EXCEPTIONS`), `CALL FUNCTION 'NAME'`
mit literalem Namen, `RAISE name` im Baustein, Schnittstellenprüfung, `SY-SUBRC`. Bausteine aus dem Hauptprogramm und
aus den Funktionsgruppen eines ZIP-Exports. Code: `abap-compiler/src/lower/function.rs`,
`abap-compiler/src/codegen/function.rs`, `abap-rt/src/lib.rs` (`abap_rt_function_exception_unhandled`).

Abweichungen von diesem Plan (Details in `doc/sprache.md`, Abschnitt 5m):

- Festlegung 4 (Nummern nach Listenposition) ist geändert. Die Nummer aus `exc = n` steht in `SY-SUBRC`, wie im
  ABAP-Standard. Die Kurzform ohne Nummer ist ein Übersetzungsfehler.
- `OTHERS = n` ist umgesetzt, obwohl der Plan es nicht nennt. Der Standard kennt es.
- Abweichung 7 (TOP-Include nicht geladen): behoben durch FR-024, Stufe 1. Der Baustein sieht die globalen Daten seiner
  Funktionsgruppe als statische Attribute. Die Programmdaten sieht er weiterhin wie eine FORM (Abweichung bleibt).
- Ein Ausgabeparameter, den der Baustein vor `RAISE` schreibt, ist beim Aufrufer schon sichtbar (Referenzübergabe).
- Nicht belegt: Initialwert von `EXPORTING`-Parametern im Baustein.
- Nicht umgesetzt (Stufe 2 und 3, `DESTINATION`, `TABLES`, `RAISING`): Übersetzungsfehler.

Akzeptanzfälle: `m40_function_basic`, `m40_function_exceptions`, `m40_function_changing`,
`m40_function_error_unhandled` (Laufzeitfehler), `m40_error_unknown_function`, `m40_error_wrong_parameter`.
Unit-Tests: `abap-compiler/src/lower/function.rs` und `call_function_of_docu_get_...` in `abap-compiler/src/lower/mod.rs`.
ZIP-Pfad mit Funktionsgruppe (`load_function_groups` in `abap-compiler/src/project.rs`): von Hand geprüft mit einem
Export aus `zprog.prog.abap` und `zfg.fugr.lzfgf01.abap`; Ausgabe `fugr ok`. Kein Akzeptanzfall, weil die
Akzeptanzläufe nur einzelne Dateien übersetzen.
