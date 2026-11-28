# FR-015: Währungs- und Mengenfelder CURR und QUAN

Status: offen
Beispiel: keines direkt. Aus FR-007 (abgewiesene Typen).
Stelle im Compiler: `abap-compiler/src/lower/ir.rs`, `abap-compiler/src/ddic.rs` (Abweisung CURR und QUAN, Referenzfeld
fehlt), `abap-compiler/src/codegen/` (gepackte Zahl, Formatierung), `abap-rt/src/decimal.rs`.

## Problem
DDIC-Typen `CURR` (Währungsbetrag) und `QUAN` (Menge) sind abgewiesen. Beide brauchen in DDIC ein Referenzfeld
(Währungsschlüssel bzw. Einheit), das die Anzahl Nachkommastellen und die Ausgabe bestimmt. Der Compiler liest das
Referenzfeld nicht und kennt kein Währungs- oder Mengenformat.

## Echtes ABAP
`p` mit Referenz auf einen Währungs- oder Mengenschlüssel. Die Anzahl Nachkommastellen richtet sich nach dem Schlüssel
(z. B. bei Währungen mit 0, 2 oder 3 Nachkommastellen). Ausgabe und Rundung folgen dem Referenzfeld. Belegt durch die
ABAP-Schlüsselwortdokumentation (Stichworte „Currency fields“, „Quantity fields“, „Reference fields“). Die Fundstelle ist
noch nicht im Repo festgehalten. Die Tabelle der Nachkommastellen je Währung ist nicht belegt und wäre aus dem System
oder einer Tabelle zu lesen, die der Compiler nicht hat.

## Vorschlag für abapc
- Stufe 1: `CURR` und `QUAN` als gepackte Zahl mit fester Nachkommastellenzahl, wenn das Referenzfeld im DDIC-Export
  steht und die Stellenzahl dort abgelesen werden kann. Fehlt das Referenzfeld, ist es ein Übersetzungsfehler.
- Stufe 2: Ausgabe nach Währungs- oder Mengenformat, sobald die Regeln belegt sind.
- Abgrenzung: Die Tabelle der Währungsstellen ist nicht Teil der ersten Stufe; sie kommt über die Konfiguration oder
  aus dem Export.

## Offen
- Belegung des Referenzfelds und der Nachkommastellenregel.
- Ausgabeformat und Rundung.
- Herkunft der Stellenzahl für Währungen, wenn sie nicht im Export steht.

## Auswirkung
- `ddic.rs` (Referenzfeld lesen), `lower/ir.rs`, `lower/decl.rs`, `codegen/` (gepackte Zahl mit Stellenzahl), `abap-rt/src/decimal.rs`.
- Akzeptanzfälle (Präfix m29_): Feld mit Referenz und fester Stellenzahl, Fehlerfall ohne Referenzfeld, Ausgabe nach Belegung.
