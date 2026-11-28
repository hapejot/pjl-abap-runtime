# FR-007: DDIC-Typen aus dem Paket vollständig als TYPE nutzen

Status: offen
Beispiel: keines direkt. Aus der Analyse der Paketnutzung (Stand 2026-11-28).
Stelle im Compiler: `abap-compiler/src/ddic.rs` (`base_type`, `from_files`), `abap-compiler/src/lower/mod.rs`
(`preload_ddic`), `abap-compiler/src/lower/decl.rs` (`ty_of`, `elem_of`).

## Problem
Datenelemente (DTEL), Domänen (DOMA) und Strukturen (TABL) aus einem abapGit-ZIP werden übernommen, aber nur
teilweise:

- Unterstützte Basistypen: `CHAR`, `NUMC`, `CLNT`, `LANG`, `ACCP`, `CUKY`, `UNIT`, `DATS`, `TIMS`, `STRG`, `INT4`,
  `DEC`. Alle anderen Basistypen (z. B. `INT1`, `INT2`, `INT8`, `QUAN`, `CURR`, `FLTP`, `RAW`, `RAWSTRING`,
  `XSTRING`) machen die ganze Struktur unbrauchbar. Sie wird mit Grund übersprungen, der Typ ist dann nicht nutzbar.
- Strukturen mit `.INCLUDE` werden übersprungen (`ddic.rs`, Grund „contains an INCLUDE structure“).
- Tabellentypen (`TTYP`) werden nicht übernommen. `TYPE STANDARD TABLE OF zkunde` aus einem Paket geht nur,
  wenn der Zeilentyp direkt bekannt ist.
- Datenelemente mit Domäne: Die Übernahme über die Domäne ist vorhanden (`element_via_domain`), aber nur für die
  unterstützten Basistypen der Domäne.

## Echtes ABAP
Alle diese Typen sind als `TYPE` in Programmen, Klassen und Strukturen nutzbar. Belegt durch die
ABAP-Schlüsselwortdokumentation (Stichworte „Data elements“, „Domains“, „Structures“, „Table types“,
„Elementary types“). Die Fundstelle ist noch nicht im Repo festgehalten.

## Vorschlag für abapc
- Stufe 1: Alle elementaren Basistypen aus DTEL und DOMA abbilden (Ganzzahlen, Gleitkomma, Zeit-/Menge-/Währungsfelder,
  Rohtypen). Wo ein Typ nicht abbildbar ist, wird der Fehler mit Typname und Feldname gemeldet, nicht die ganze
  Struktur still übersprungen.
- Stufe 2: Strukturen mit `.INCLUDE` auflösen, Tabellentypen (`TTYP`) als `TYPE TABLE OF` nutzbar machen.
- Abgrenzung: Währungs- und Mengenfelder mit Referenzfeld sind eigener Punkt, wenn nötig.

## Auswirkung
- `ddic.rs` (Basistypen, Übernahme der Strukturen), `lower/mod.rs` (`preload_ddic`, Typen für Codegen),
  `codegen/layout.rs` (Speicherlayout für neue Typen).
- Akzeptanzfälle: je ein Datenelement pro Basistyp mit Ausgabe; Struktur mit INCLUDE; Tabellentyp in
  Parameter und Attribut (FR-002 ist dafür Voraussetzung und umgesetzt).

## Befund aus poc-crm (2026-11-28): Dynpro-Felder mit DDIC-Typ

Die Datenelemente aus `poc-crm/ddic/` (`ze_*`) funktionieren als Typ für `DATA`, Methodenparameter und
Strukturkomponenten. Eine Lücke bleibt bei Dynpro-Feldern: Ein Global, das als Dynpro-Feld dient und mit einem
Datenelement deklariert wird, lehnt der Compiler ab.

- Reproduktion: In `poc-crm/prog.abap` die Zeile `DATA: zkunnr TYPE i,` (Dynpro-Globals, Abschnitt "Glue") auf
  `DATA: zkunnr TYPE ze_kunnr,` ändern und mit `--ddic poc-crm/ddic` übersetzen.
- Meldung: `Type of dynpro field 'ZKUNNR' is not supported (allowed: c, n, d, t, i, p)` (`dynpro/check.rs`, bei
  `FieldType::Other`; die Typbestimmung `lower/screen.rs`, `field_type_of`, kennt nur die Basistypen).
- Im Beispiel: `* WORKAROUND FR-007` über den Dynpro-Globals in `poc-crm/prog.abap`. Die Globals haben Basistypen
  mit gleicher Länge wie das Datenelement.
- Echtes ABAP: Vermutung, nicht belegt. Ein Dynpro-Feld mit Datenelement als Typ ist im Standard üblich. Die
  Fundstelle muss noch der `sap-specialist` oder die Doku liefern.
