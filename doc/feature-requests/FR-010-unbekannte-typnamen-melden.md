# FR-010: Unbekannte Typnamen als Übersetzungsfehler melden

Status: offen
Beispiel: keines direkt. Festgestellt mit zwei Proben am 2026-11-28 (siehe unten).
Stelle im Compiler: `abap-compiler/src/lower/decl.rs` (`ty_of`, Zeilen 883 bis 888 für `zcl=>typ`; Fallback für
Bezeichner in `ty_of`/`elem_of`), `abap-compiler/src/lower/mod.rs` (`preload_ddic`).

## Problem
Unbekannte Typnamen werden nicht als Fehler gemeldet. Zwei Proben:

1. `DATA x TYPE zfoo.` (kein DDIC-Objekt dieses Namens): übersetzt ohne Meldung, das Programm läuft.
2. `DATA x TYPE zcl_nix=>ty_foo.` (globale Klasse nicht vorhanden): übersetzt ohne Meldung, das Programm läuft.

Im zweiten Fall wird der Name als externer Typ übernommen (`ty_of`, Zeilen 883 bis 888). Der Typ ist dann nicht
prüfbar, und Fehler zeigen sich erst spät oder gar nicht. Das ist ein stiller Fehler im Sinne von B-1.

## Echtes ABAP
Ein unbekannter Typname ist ein Syntaxfehler zur Prüfzeit. Belegt durch die ABAP-Schlüsselwortdokumentation
(Stichwort „Syntax check“, „Type checking“). Die Fundstelle ist noch nicht im Repo festgehalten.

## Vorschlag für abapc
- Unbekannte Typnamen, einfach und qualifiziert, sind ein Übersetzungsfehler mit Zeilenangabe und Name.
- Ausnahme sind die bekannten Systemtypen, die schon im Fallback stehen (z. B. `any`, `clike`, `xstring`).
- Bis FR-007 und FR-008 umgesetzt sind, betrifft das alle Verweise auf DDIC- und Klassenobjekte, die der
  Compiler noch nicht liest. Diese Fälle werden dann als Fehler gemeldet, statt still zu laufen.

## Auswirkung
- `lower/decl.rs` (`ty_of`, Fallback), kleiner Eingriff, aber Auswirkung auf bestehende Akzeptanzfälle: Die Fälle,
  die einen externen Typ erwarten, müssen geprüft werden.
- Akzeptanzfälle: zwei Fehlerfälle (`expected_error.txt`) für einfache und qualifizierte unbekannte Typnamen.
