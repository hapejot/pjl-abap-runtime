# FR-012: Ganzzahltypen INT1, INT2, INT8

Status: offen
Beispiel: keines direkt. Aus FR-007 (abgewiesene Typen).
Stelle im Compiler: `abap-compiler/src/lower/ir.rs` (`Ty`, `Elem`), `abap-compiler/src/ddic.rs` (`base_type`, Abweisung),
`abap-compiler/src/codegen/layout.rs` (Breiten), `abap-compiler/src/codegen/arith.rs` (Arithmetik), `abap-rt/src/lib.rs`
(Überlauf-Laufzeitfehler, vgl. B-Befunde zu `TYPE i`).

## Problem
DDIC-Typen `INT1` (0 bis 255), `INT2` (-32768 bis 32767) und `INT8` (64 Bit) sind heute abgewiesen. Der Codegen kennt
nur `i` (4 Byte), `p` und Zeichenfelder. Ein Abbild als `i` würde den Wertebereich still ändern. Auch die Programm-
Typen `int1`, `int2`, `int8` werden in `elem_of` still als `i` abgebildet (B-6 in `doc/feature-requests/README.md`).

## Echtes ABAP
Die Typen haben die festen Wertebereiche von oben. Zuweisung außerhalb des Bereichs ist ein Laufzeitfehler wie bei `i`.
Belegt durch die ABAP-Schlüsselwortdokumentation (Stichworte „Elementary data types“, „Integer types int1 int2 int8“).
Die Fundstelle ist noch nicht im Repo festgehalten. Für `INT1` wurde 0 bis 255 gefunden, für `INT2` -32768 bis 32767;
die Ausnahmeklasse beim Überlauf ist nicht belegt.

## Vorschlag für abapc
- Eigene Typen mit Breite 1, 2 und 8 Byte. Arithmetik mit Überlaufprüfung wie bei `i`.
- Zuweisung und Vergleich zwischen den Ganzzahltypen nach den Konvertierungsregeln (noch zu belegen).
- Ausgabe: Länge und Format bei `WRITE` sind nicht belegt; erst belegen, dann festlegen.
- B-6 beheben: `int1`, `int2`, `int8` im Programm nicht mehr still als `i` abbilden.

## Offen
- Ausgabelänge bei `WRITE` für die drei Typen.
- Ausnahmeklasse und Laufzeitverhalten bei Überlauf.
- Konvertierungsregeln zwischen Ganzzahltypen.

## Auswirkung
- `lower/ir.rs`, `lower/decl.rs`, `ddic.rs`, `codegen/layout.rs`, `codegen/arith.rs`, `abap-rt`.
- Akzeptanzfälle (Präfix m26_): je Typ Wertebereichsgrenzen, Überlauf als Fehlerfall, Ausgabe nach Belegung.
