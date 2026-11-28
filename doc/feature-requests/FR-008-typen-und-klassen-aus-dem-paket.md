# FR-008: Typen, Konstanten und Klassen anderer Objekte des Pakets nutzen

Status: Stufe 1 umgesetzt (Definitionen), Stufe 2 offen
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

## Stand der Umsetzung

### Stufe 1: Definitionen (umgesetzt)

- Lesen: CLAS und INTF aus dem ZIP (`project::load_global_definitions`) und aus einem Verzeichnis mit
  abapGit-Dateien (`project::load_global_definitions_dir`, CLI `--src <verzeichnis>`, nur bei einer einzelnen
  ABAP-Datei). Gelesen wird nur die Hauptdatei `<name>.clas.abap` bzw. `<name>.intf.abap`, also Kopf,
  TYPES, CONSTANTS, Attribute und Methodensignaturen. Rümpfe und `*.locals_def.abap` bleiben unberührt.
- Auswahl: `project::referenced_definitions` nimmt nur die Definitionen, die das Programm über ein Wort erreicht,
  direkt oder über eine andere ausgewählte Definition. Die Reihenfolge ist topologisch (Oberklasse und Interface
  zuerst). Zyklen sind ein Fehler (`Cyclic reference between global definitions ...`), doppelte Namen ebenfalls.
- Übersetzung: `lower::lower_program_with_globals` und `parse_source_with_globals` definieren die Definitionen vor
  dem Programm. Klassen aus dem Paket tragen `definition_only` und ihre Methodennamen (`ClassDef` in `lower/ir.rs`).
  Für sie entfällt die Prüfung auf Methodenrümpfe (`check_all_implemented`).
- Verweise: `TYPE zcl_x=>ty`, `zcl_x=>konstante`, `zcl_x=>statisches_attribut`, `TYPE REF TO zcl_x`,
  `TYPE zif_x=>ty`, `INHERITING FROM zcl_x`, `INTERFACES zif_x`, Attributzugriff auf Instanzen.
- Festlegung: `CREATE OBJECT` ist nur ohne deklarierten Konstruktor und ohne Interface erlaubt, weil sonst ein
  Konstruktor still ohne Wirkung bliebe (Fehler `cannot be instantiated`, Codegen `iface.rs`).
- Festlegung: Ein Aufruf einer deklarierten Methode einer globalen Klasse ist ein Fehler
  `is not implemented: calls to methods of global classes are not supported yet` (`codegen/routines.rs`). Geprüft
  sind die Anweisungsform `zcl_x=>run( ).`, die Wertform `lv = zcl_x=>run( ).` und der Instanzaufruf `lo->run( ).`.
  Eine Methode, die die Definition nicht hat, meldet die allgemeine Meldung `Field 'zcl_x' is not declared`.
  `CALL METHOD zcl_x=>run.` ist in abapc nicht unterstützt (`CALL` nur für `obj->meth`).
- Festlegung: Unbekannte Kundennamen in `INTERFACES` und `INHERITING FROM` sind ein Fehler (FR-010). Systemnamen
  (`cl_`, `if_`, `cx_`, `trwbo_`) bleiben extern.

### Stufe 2: Implementierungen (offen)

- Mitübersetzen der Rümpfe globaler Klassen, damit Methodenaufrufe und `CREATE OBJECT` mit Konstruktor laufen.
  Nicht begonnen. Begründung für die Trennung: Die Rümpfe fremder Klassen können Anweisungen enthalten, die abapc
  noch nicht übersetzt. Dann bräuchte es eine Fehlerregel je Methode. Zudem müssen Abschluss und Prüfung auch die
  Implementierungen erfassen. Eine halbe Umsetzung wurde nicht gebaut.

### Testfälle

- Erfolgsfälle: `m30_global_class_type`, `m30_global_class_constant`, `m30_global_class_ref_attr`,
  `m30_global_interface_type`, `m30_global_class_inherit` (Oberklasse im Paket, Reihenfolge),
  `m30_global_class_static_attr` (Anfangswert 0 eines `CLASS-DATA`).
- Fehlerfälle: `m30_error_global_class_missing`, `m30_error_global_interface_missing`,
  `m30_error_unknown_superclass`, `m30_error_global_method_call`, `m30_error_global_create_constructor`,
  `m30_error_global_cycle`.
- Unit-Tests: `project::global_definition_tests` (Dateiauswahl, Reihenfolge, Zyklus, doppelte Namen, Selbstbezug,
  Verzeichnis- und ZIP-Lader).

### Erwartungsänderungen bestehender Fälle

- Keine. Alle 271 bestehenden Akzeptanzfälle laufen unverändert, darunter `m16_crm`, `m22_*`, `m23_*`, `m24_*`,
  `m25_*`.
- Verhaltensänderung (FR-010, mit Akzeptanzfall): Ein unbekannter Kundenname in `INTERFACES` oder
  `INHERITING FROM` war bisher still extern und ist jetzt ein Übersetzungsfehler. Kein bestehender Fall nutzt das.

### Offene Punkte

- Stufe 2 (siehe oben).
- Zyklische Verweise zwischen globalen Klassen (z. B. zwei Klassen mit `TYPE REF TO` aufeinander) sind abgewiesen.
  In ABAP sind sie gültig. Lösung: zweistufige Definition, offen.
- Lokale Typen in `*.locals_def.abap` und Testklassen werden nicht gelesen (sie sind privat zur Klasse).
- Ereignisse (`EVENTS`) und andere nicht unterstützte Komponenten einer referenzierten Klasse führen zu einem Fehler,
  auch wenn der Verweis nur ein Typ ist.
- ZIP-Eingabe wird nur über Unit-Tests des Laders geprüft, nicht über einen Akzeptanzfall (der Runner kennt kein ZIP).
- Objekte aus anderen Paketen: FR-009.
