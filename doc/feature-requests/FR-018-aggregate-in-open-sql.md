# FR-018: Aggregatfunktionen (SUM, COUNT, MIN, MAX) in Open SQL

Status: offen
Beispiel: cbam (neu, Berichtsbeispiel für den CBAM-Zertifikatsprozess)
Stelle im Beispiel: `cbam/prog.abap`, Methoden `netto_basis`, `overview`, `check_quarter_holding`, `cert_balance`
(Klasse `lcl_cbam_cert_manager`). Die Nummernvergabe in den DAOs (`lif_dao_import~read_last`, `lif_dao_ledger~read_last`)
nutzt `ORDER BY ... DESCENDING` statt MAX. Workaround-Marker: `* WORKAROUND FR-018`

## Problem

Die Skizze des Nutzers (`cbam/zcl_cbam_cert_manager.abap`) bildet Summen direkt in SQL ab: `SELECT SUM( net_mass_t ) ... WHERE`,
`SELECT SUM( embedded_em_t ) ...` und `SELECT SUM( CASE mvt_type WHEN 'P' THEN qty ELSE -qty END ) ...`.
abapc lehnt das ab (Probe, Fehlertext):

```
abapc: Line 3: SELECT with aggregate SUM is not supported
abapc: Line 3: SELECT with aggregate COUNT is not supported
```

Der Workaround ist `SELECT * ... INTO TABLE` und eine Schleife in ABAP. Das ist für wenige Zeilen je Jahr brauchbar, aber
es holt alle Zeilen in den Speicher und verschiebt die Summe aus der Datenbank in das Programm. Bei einer großen Importtabelle
ist das die falsche Stelle für die Berechnung.

## Echtes ABAP

Open SQL unterstützt Aggregatfunktionen in der Auswahlliste (SUM, COUNT, MIN, MAX, AVG), auch ohne Gruppierung.
**Nicht belegt in dieser Sitzung:** Die Keyword-Dokumentation zu Open SQL, Stichwort „Aggregate functions“, wurde nicht
online gelesen (kein Zugriff in dieser Sitzung). Die Aussage ist eine Vermutung aus dem Standard. Vor einer Umsetzung
ist die Quelle nachzuholen (Doku-URL oder Spiegelseite eintragen).
Ebenfalls Vermutung: Ein `CASE` innerhalb einer Aggregatfunktion (`SUM( CASE ... END )`) ist in Open SQL zulässig.

## Vorschlag für abapc

- Aggregate in der Auswahlliste eines `SELECT` ohne `GROUP BY`: `SUM( spalte )`, `COUNT( * )`, `MIN( spalte )`, `MAX( spalte )`.
  Das Ergebnis geht in einen Skalar (`SELECT SINGLE ... INTO @x`) oder in ein Feld mit passender Breite.
- Der `WHERE`-Teil gilt wie bei den bekannten `SELECT`-Formen (Phase 1 in `doc/sql-spezifikation.md`, Abschnitt 5).
- Abgrenzung: `GROUP BY`, `HAVING` und Joins bleiben außerhalb dieses Requests (laut `doc/sprache.md` Abschnitt 5a nicht unterstützt).
- Ein Aggregat über einen leeren Bereich: Der Ergebniswert ist initial (Vermutung, nicht belegt).

## Auswirkung

- Betroffen (grob): SQL-Zwischenstruktur (`abap-sql-ir`), Übersetzung der Auswahlliste im `lower/`-Teil für `SELECT`,
  Laufzeit für die Ausführung in `abap-rt` (SQL-Adapter), `doc/sql-spezifikation.md` Abschnitt 5 und `doc/sprache.md` Abschnitt 5a.
- Akzeptanzfälle, die dazukommen würden: je ein Fall für SUM, COUNT und MAX ohne Zeilen, dazu ein Fehlerfall für `GROUP BY`.
- Das Beispiel `cbam` würde die Schleifen durch die Aggregate ersetzen. Die Stellen sind mit `* WORKAROUND FR-018` markiert.
