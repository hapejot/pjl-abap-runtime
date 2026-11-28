# FR-008: Typen, Konstanten und Klassen anderer Objekte des Pakets nutzen

Status: offen
Beispiel: keines direkt. Aus der Analyse der Paketnutzung (Stand 2026-11-28).
Stelle im Compiler: `abap-compiler/src/project.rs` (`load_programs` liest nur PROG-Objekte; `load_ddic` nur TABL,
DTEL, DOMA), `abap-compiler/src/lower/decl.rs` (`ty_of`, Zweig für `zcl=>typ` und `zcl->attr`).

## Problem
Ein abapGit-ZIP ist ein Paket mit vielen Objekten. Heute werden nur drei Arten gelesen:

- PROG: das Hauptprogramm und die Includes, die es einbindet. Typen, Klassen und Konstanten aus Includes gehen.
- TABL, DTEL, DOMA: Typen für den DDIC (siehe FR-007).
- CLAS, INTF und andere Objekte im ZIP: werden nicht gelesen.

Folge: Ein Verweis auf eine globale Klasse oder ihren Typ ist nicht auflösbar. Qualifizierte Namen wie
`TYPE zcl_x=>ty_foo`, `zcl_x=>konstante` oder `TYPE REF TO zcl_x` werden ohne Fehler als externer Typ übernommen
(`ty_of`, Zeilen 883 bis 888). Der Aufruf `zcl_x=>methode( )` hat keine Definition und läuft zur Laufzeit ins Leere.
Siehe FR-010 zur fehlenden Fehlermeldung.

## Echtes ABAP
Globale Klassen, Interfaces und Typgruppen eines Pakets sind im Programm sichtbar, wenn sie im System vorhanden
sind. Die Verweise `zcl_x=>typ`, `zcl_x=>konstante` und `REF TO zcl_x` sind Standard. Belegt durch die
ABAP-Schlüsselwortdokumentation (Stichworte „Global classes“, „Type groups“, „Static attributes“). Die Fundstelle
ist noch nicht im Repo festgehalten.

## Vorschlag für abapc
- Stufe 1: CLAS und INTF aus dem ZIP einlesen, nur Definitionen (TYPES, CONSTANTS, Attribute, Methodensignaturen).
  Verweise `zcl=>typ`, `zcl=>konstante`, `TYPE REF TO zcl` werden darüber aufgelöst. Unbekannte Verweise sind
  Fehler (FR-010).
- Stufe 2: Implementierungen mitübersetzen, damit Methodenaufrufe und statische Attribute laufen.
- Abgrenzung: Objekte aus anderen Paketen sind FR-009.

## Auswirkung
- `project.rs` (zusätzliches Einlesen von CLAS und INTF), `lower/decl.rs` (Verweise auflösen), `codegen/`
  (Stufe 2: Mitübersetzen fremder Klassen).
- Akzeptanzfälle: Typ und Konstante aus einer globalen Klasse im ZIP; `TYPE REF TO` auf eine globale Klasse;
  Aufruf einer statischen Methode (Stufe 2).
