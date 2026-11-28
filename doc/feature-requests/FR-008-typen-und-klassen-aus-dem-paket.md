# FR-008: Typen, Konstanten und Klassen anderer Objekte des Pakets nutzen

Status: Stufe 1 umgesetzt (Definitionen), Stufe 2 umgesetzt (Rümpfe, Methodenaufrufe, CREATE mit Konstruktor, Zyklen über Rümpfe), Stufe 3 umgesetzt (Zyklen über Typverweise `TYPE REF TO`; Wertzyklen bleiben Fehler)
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
- (Aufgehoben durch Stufe 2.) `CREATE OBJECT` ist nur ohne deklarierten Konstruktor und ohne Interface erlaubt, weil sonst ein
  Konstruktor still ohne Wirkung bliebe (Fehler `cannot be instantiated`, Codegen `iface.rs`).
- (Aufgehoben durch Stufe 2.) Ein Aufruf einer deklarierten Methode einer globalen Klasse ist ein Fehler
  `is not implemented: calls to methods of global classes are not supported yet` (`codegen/routines.rs`). Geprüft
  sind die Anweisungsform `zcl_x=>run( ).`, die Wertform `lv = zcl_x=>run( ).` und der Instanzaufruf `lo->run( ).`.
  Eine Methode, die die Definition nicht hat, meldet die allgemeine Meldung `Field 'zcl_x' is not declared`.
  `CALL METHOD zcl_x=>run.` ist in abapc nicht unterstützt (`CALL` nur für `obj->meth`).
- Festlegung: Unbekannte Kundennamen in `INTERFACES` und `INHERITING FROM` sind ein Fehler (FR-010). Systemnamen
  (`cl_`, `if_`, `cx_`, `trwbo_`) bleiben extern.

### Stufe 2: Rümpfe, Methodenaufrufe, CREATE mit Konstruktor (umgesetzt)

Umsetzung:
- Lesen: `project::global_definition` übernimmt den Rumpf (IMPLEMENTATION) derselben Datei in die Definition
  (`methods`, `other`).
- Übersetzung: `lower::parse_l2_program` definiert zuerst alle Klassen und Interfaces, danach die Rümpfe
  (`Lowerer::implement_global_class`). Jeder Rumpf ist ein eigener Gültigkeitsbereich: er sieht keine Variablen
  des Programms.
- Reihenfolge: `project::referenced_definitions` sortiert nur nach Kopf und Deklarationen. Verweise aus Rümpfen
  verlangen keine Reihenfolge. Gegenseitige Aufrufe zweier Klassen sind daher kein Zyklus.
- Codegen: Methoden globaler Klassen werden erst erzeugt, wenn ein Aufruf sie anfordert (`request_method`, Warteschlange
  in `Codegen::global_queue`). Aufrufe über Interface-Referenz fordern alle Implementierungen des Slots an.
- Statische Attribute: `zcl_x=>attr` lesen und schreiben; unqualifiziert im eigenen Rumpf (`codegen/data.rs`).
- Aufrufe: `zcl_x=>run( )`, `lv = zcl_x=>run( )`, `lo->run( )` über Klassen- und Interface-Referenz, CREATE mit
  Konstruktor und EXPORTING, Interface-Referenz auf globale Klasse.

Festlegung: Regel für nicht übersetzbare Methoden (Weg a)
- Ein Fehler in einem Rumpf betrifft nur diese Methode (`ClassMethod::unsupported`). Eine deklarierte Methode ohne
  Implementierung ebenso (`Lowerer::mark_missing_global_methods`).
- Der Fehler kommt erst beim Aufruf, an der Aufrufstelle, mit englischer Meldung:
  `Method '<m>' of global class '<c>' is not supported: line <n>: <Grund>`. Eine ungenutzte Methode erzeugt keinen
  Fehler, auch nicht, wenn sie eine kaputte Methode aufruft.
- Aufruf über Interface-Referenz: konservativ. Der Aufruf gilt als Benutzung aller Implementierungen dieser Methode.
- Fehler auf Klassenebene (Kopf, Deklarationen, Attribute, Anweisungen außerhalb von `METHOD`) bleiben hart.
- Ein Fehler darf nie zur Laufzeit auftreten: Nicht angeforderte Rümpfe bekommen nur eine Funktion für die
  Methodentabelle mit `unreachable`. Sie ist nie erreichbar, weil jeder Interface-Aufruf die Implementierungen
  anfordert (Begründung im Code, `emit_program_body`).

Offen aus Stufe 2:
- (Erledigt in Stufe 3, siehe unten.) Zyklen über Kopf und Deklarationen.

### Stufe 3: Zyklen über Typverweise (umgesetzt)

Umsetzung:
- Lowering in zwei Schichten: `lower::Lowerer::reserve_global_slots` reserviert zuerst die Indizes aller globalen
  Klassen und Interfaces (Platzhalter), danach trägt jede Definition Kopf, Typen, Attribute und Signaturen in den
  reservierten Index ein. Platzhalter sind über `class_reserved` markiert und werden nicht gelesen, bevor sie
  definiert sind.
- Auswahl: `project::referenced_definitions` ordnet nach Wertverweisen (`definition_value_words`). Ein Name direkt nach
  `REF TO` zählt nicht als Abhängigkeit. Die Reihenfolge bleibt topologisch, daher gilt weiter `parent < index`
  (Codegen, `iface.rs`).
- Guards: Eine Oberklasse, die noch nicht definiert ist, und Selbstvererbung sind Fehler (`cannot inherit from
  itself`, `Superclass of '<c>' is not defined before it`). Ein Interface, das per `INTERFACES` ein noch nicht
  definiertes Interface nennt (auch sich selbst), ist ein Fehler.

Grenze (begründet):
- Erlaubt ist ein Zyklus, wenn alle Verweise `TYPE REF TO` sind. Eine Referenz braucht nur den Index, nicht die
  Größe der Zielklasse (`Ty::Ref` ist im Codegen ein Zeiger, `codegen/layout.rs`).
- Wertverweise (`zcl=>typ`, `zcl=>konstante`, `TYPE zcl` ohne REF, `INHERITING FROM`, `INTERFACES`) brauchen die
  fertige Definition. Ein Zyklus darüber bleibt Fehler (`Cyclic reference between global definitions involving ...`):
  - Vererbung: eine Klasse, die direkt oder indirekt von sich selbst erbt, ist ungültig.
  - Interface-Zyklus über `INTERFACES`: Fehler.
  - Struktur: eine Wertkomponente, die die eigene Struktur über einen Zyklus einbettet, hat keine bestimmbare Größe.
- Belegstand: Der sap-specialist konnte kein SAP-System erreichen. Die Gültigkeit der Zyklen und die Fehlerfälle sind
  Annahmen, belegt nur über Doku-Spiegel (Stand: `DEFERRED`-Muster, Hierarchie der Interfaces, Vererbungsbaum).
  Keine Meldungstexte aus dem Standard.

Offen aus Stufe 3:
- Selbstbezug ohne REF (`TYPE zcl_x` in `zcl_x`) ist behoben (B-8): Übersetzungsfehler `Class 'zcl_x' cannot contain
  itself by value`. `TYPE REF TO zcl_x` bleibt gültig. Offen bleibt nur der gleiche Fall über eine andere Klasse
  (`TYPE zcl_other` ohne REF, siehe `doc/sprache.md`, Abschnitt 5g).
- Die Meldungstexte der Zyklusfehler sind eigene Formulierungen, nicht aus dem Standard.

### Testfälle

- Erfolgsfälle: `m30_global_class_type`, `m30_global_class_constant`, `m30_global_class_ref_attr`,
  `m30_global_interface_type`, `m30_global_class_inherit` (Oberklasse im Paket, Reihenfolge),
  `m30_global_class_static_attr` (Anfangswert 0 eines `CLASS-DATA`).
- Fehlerfälle: `m30_error_global_class_missing`, `m30_error_global_interface_missing`,
  `m30_error_unknown_superclass`, `m30_error_global_cycle`.
- Stufe 2 (`m33_`): `m33_global_static_call_value` (Wertform, Parameter EXPORTING-Name), `m33_global_static_call_write`
  (Ausgabe in der fremden Methode), `m33_global_instance_call` (Instanzaufruf), `m33_global_create_constructor`
  (CREATE mit EXPORTING), `m33_global_interface_ref` (Interface-Referenz, Aufruf über das Interface),
  `m33_global_static_attr` (lesen und schreiben, unqualifiziert im Rumpf), `m33_global_mutual_calls` (Rümpfe rufen
  einander auf, kein Zyklus), `m33_global_unused_unsupported` (nicht übersetzbare Methoden, ungenutzt: Erfolg),
  `m33_error_global_method_unsupported` (Aufruf: Fehler mit Zeile), `m33_error_global_method_not_implemented`
  (deklariert, nicht implementiert). Erfolgsfälle `m30_error_global_method_call` und
  `m30_error_global_create_constructor` sind seit Stufe 2 Erfolgsfälle (siehe Erwartungsänderungen).
- Unit-Tests `project::global_definition_tests`: `implementation_of_the_same_file_is_attached_to_the_definition`,
  `method_bodies_that_call_each_other_are_no_cycle`.
- Unit-Tests: `project::global_definition_tests` (Dateiauswahl, Reihenfolge, Zyklus, doppelte Namen, Selbstbezug,
  Verzeichnis- und ZIP-Lader).

### Erwartungsänderungen bestehender Fälle

Stufe 1: Keine. Alle 271 bestehenden Akzeptanzfälle laufen unverändert, darunter `m16_crm`, `m22_*`, `m23_*`, `m24_*`,
`m25_*`.

Stufe 2: Zwei Fälle wurden angepasst, weil Stufe 2 die Aufrufe und CREATE mit Konstruktor umsetzt. Ihre Erwartung
war ein Übersetzungsfehler, jetzt ist es der Erfolg aus dem ABAP-Standard (die Methode läuft, Ausgabe `ok`):
- `m30_error_global_method_call`: `zcl_x=>run( ).` mit leerer Methode. Erwartung war `is not implemented: calls to
  methods of global classes are not supported yet`, jetzt `ok` (`expected.txt`, `expected_error.txt` entfernt).
- `m30_error_global_create_constructor`: `CREATE OBJECT` mit leerem Konstruktor. Erwartung war `cannot be
  instantiated`, jetzt `ok`.
Die Verzeichnisnamen behalten das Präfix `error_`. Ein Umbenennen wäre eine weitere Änderung und ist offen.
Alle anderen 291 bestehenden Fälle laufen unverändert.
- Verhaltensänderung (FR-010, mit Akzeptanzfall): Ein unbekannter Kundenname in `INTERFACES` oder
  `INHERITING FROM` war bisher still extern und ist jetzt ein Übersetzungsfehler. Kein bestehender Fall nutzt das.

### Offene Punkte

- Zyklen über Typverweise (`TYPE REF TO`) sind umgesetzt (Stufe 3). Wertzyklen bleiben Fehler. Selbstbezug ohne REF
  ist ein Übersetzungsfehler (B-8).
- Zu prüfen: Ausgabebreite von `WRITE` für `TYPE i` (eine Quelle nennt 11 Zeichen). Die bestehende Erwartung in
  `m30_global_class_static_attr` (10 Zeichen) ist nicht geändert. Die neuen Tests vermeiden Zahlenausgaben.
- Ein Attribut, das erst im Rumpf einer Oberklasse per Interface-Attribut entsteht, fehlt in der Struktur einer schon
  definierten Unterklasse (Reihenfolge der Rümpfe). Für lokale Klassen gilt dasselbe.
- Lokale Typen in `*.locals_def.abap` und Testklassen werden nicht gelesen (sie sind privat zur Klasse).
- Ereignisse (`EVENTS`) und andere nicht unterstützte Komponenten einer referenzierten Klasse führen zu einem Fehler,
  auch wenn der Verweis nur ein Typ ist.
- ZIP-Eingabe wird nur über Unit-Tests des Laders geprüft, nicht über einen Akzeptanzfall (der Runner kennt kein ZIP).
- Objekte aus anderen Paketen: FR-009.
