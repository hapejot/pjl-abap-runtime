# FR-009: Mehrere Pakete als Quelle für Typen und Klassen

Status: offen
Beispiel: keines direkt. Aus der Analyse der Paketnutzung (Stand 2026-11-28).
Stelle im Compiler: `abap-compiler/src/main.rs` (eine Eingabe: ZIP oder Verzeichnis, Optionen `--program`,
`--dynp`, `--db-config`), `abap-compiler/src/project.rs` (`load_ddic`, `load_ddic_dir`, `load_programs`),
`abap-compiler/src/library.rs` (Bibliotheks-JSON, bisher nur für `abapc analyze` und `library build`).

## Problem
Eine Übersetzung liest genau ein ZIP oder ein Verzeichnis. Typen oder Klassen, die in einem anderen Paket liegen,
sind damit nicht sichtbar, auch wenn das System sie kennt. Die Bibliotheken (`library.rs`) beschreiben externe
Objekte als JSON, werden beim Übersetzen aber nicht verwendet.

## Echtes ABAP
Objekte eines anderen Pakets sind im Programm nutzbar, wenn die Pakete im System verbunden sind. Die
Sichtbarkeit richtet sich nach Paketregeln und Schnittstellen. Belegt durch die ABAP-Schlüsselwortdokumentation
(Stichworte „Packages“, „Visibility“, „Global classes“). Die Fundstelle ist noch nicht im Repo festgehalten.

## Vorschlag für abapc
- Stufe 1: Mehrere Quellen angeben (wiederholbare Option `--source <zip-oder-ordner>`). Die Quellen werden für
  Typen, Klassen und DDIC zusammengeführt. Doppelte Namen sind ein Fehler mit beiden Fundstellen.
- Stufe 2: Bibliotheks-JSON (`library.rs`) als Quelle für Signaturen nutzen, wenn kein Quelltext vorliegt. Das
  erlaubt Verweise auf Objekte, deren Quelltext nicht zur Verfügung steht.
- Abgrenzung: Keine Paketverwaltung, keine Prüfung von Paketschnittstellen in der ersten Stufe.

## Auswirkung
- `main.rs` (Optionen), `project.rs` (Zusammenführung), `lower/mod.rs` (mehrere Quellen für `preload_ddic`
  und Klassen), `library.rs` (Lesen der JSON-Signaturen).
- Abhängig von FR-008 (Klassen aus dem Paket) und FR-010 (Fehler für unbekannte Verweise).
