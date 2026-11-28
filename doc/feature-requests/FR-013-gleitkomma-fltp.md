# FR-013: Gleitkommatyp FLTP

Status: offen
Beispiel: keines direkt. Aus FR-007 (abgewiesener Typ).
Stelle im Compiler: `abap-compiler/src/lower/ir.rs` (kein Gleitkommatyp), `abap-compiler/src/ddic.rs` (Abweisung FLTP),
`abap-compiler/src/codegen/arith.rs` (Arithmetik), `abap-rt/src/lib.rs` (Ausgabe).

## Problem
DDIC-Typ `FLTP` ist abgewiesen. Der Codegen hat keinen Gleitkommatyp. Ein Abbild als `i` oder `p` wäre still falsch.

## Echtes ABAP
`f` ist ein Gleitkommatyp mit 8 Byte, Dezimalrundung nach IEEE-Regeln. Ausgabe und Vergleich sind eigene Regeln. Belegt
durch die ABAP-Schlüsselwortdokumentation (Stichworte „Floating point numbers“, „Data type f“). Die Fundstelle ist noch
nicht im Repo festgehalten. Der Initialwert ist 0. Genaue Rundungs- und Ausgabeformate sind nicht belegt.

## Vorschlag für abapc
- Typ `f` mit 8 Byte, Arithmetik über LLVM-Gleitkommaoperationen.
- Zuweisung von Ganzzahl und Packed nach `f` und zurück nach den Konvertierungsregeln (noch zu belegen).
- Vergleich mit Toleranz oder exakt: nicht festgelegt, erst belegen.
- Ausgabe bei `WRITE`: Format nicht belegt; erst belegen, dann festlegen.

## Offen
- Ausgabeformat und Ausgabelänge.
- Vergleichsregel (exakt oder mit Toleranz).
- Konvertierungsregeln von und nach `i` und `p`.

## Auswirkung
- `lower/ir.rs`, `lower/decl.rs`, `ddic.rs`, `codegen/arith.rs`, `codegen/expr.rs`, `abap-rt`.
- Akzeptanzfälle (Präfix m27_): Grundrechnung, Initialwert, Zuweisung aus Ganzzahl, Ausgabe nach Belegung.
