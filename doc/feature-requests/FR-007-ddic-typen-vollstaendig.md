# FR-007: DDIC-Typen aus dem Paket vollständig als TYPE nutzen

Status: umgesetzt (Stufe 1 und Stufe 2, Dynpro für Datenelemente ohne Konvertierungsroutine; Einschränkungen siehe Abschnitt „Umsetzung“)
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

## Umsetzung (2026-11-28)

### Stufen
- **Stufe 1 (Basistypen): umgesetzt.** Jeder genannte Typ ist entschieden. Umgesetzt: `CHAR`, `NUMC`, `ACCP`, `TIMS`,
  `DATS`, `INT4`, `STRG`, `DEC`. Abgewiesen: `INT1`, `INT2`, `INT8`, `CURR`, `QUAN`, `FLTP`, `RAW`, `RAWSTRING`,
  `XSTRING`.
- **Stufe 2 (INCLUDE, Tabellentypen): umgesetzt**, mit den offenen Punkten unten. Die Struktur mit INCLUDE und der
  Tabellentyp mit Standardzugriff sind belegt durch Akzeptanzfälle.
- **Dynpro: umgesetzt** für Datenelemente mit Basistyp ohne Konvertierungsroutine.

### Festlegungen
1. Abweisen statt Abbilden, wo der Codegen keine passende Breite oder kein passendes Verhalten hat:
   - `INT1` (0 bis 255), `INT2` (-32768 bis 32767), `INT8` (8 Byte): kein Typ dieser Breite. Ein Abbild als `i` würde
     den Bereich still ändern, daher abgewiesen.
   - `FLTP`: kein Gleitkommatyp im Codegen. Abbild als `i` oder `p` wäre still falsch.
   - `RAW`, `RAWSTRING`, `XSTRING`: Byte-Darstellung und Initialwert (X'00') sind nicht abgebildet. Das Abbild als
     `c` hätte Leerzeichen als Initialwert.
   - `CURR`, `QUAN`: brauchen ein Referenzfeld (Währungs- oder Mengenformat). Das ist eigener Punkt, siehe Offen.
2. Der Fehler kommt beim Gebrauch des Typs, nicht beim Lesen des Exports. Die Struktur bleibt erhalten, nur das Feld
   trägt den Grund. Meldung mit Typ- und Feldname, z. B. `Type 'ZS2' is not supported: component 'MENGE' has DDIC type
   INT2, which is not supported yet`. Der Export meldet nichts mehr als `skipped` für Typen (das Feld `skipped` bleibt
   für nicht lesbare Objekte leer).
3. `NUMC` und `ACCP` sind `n` (`Ty::Char`, Dynpro-Typ `n`). `TIMS` ist `t` (`Ty::Char(6)`). `DEC` bleibt `p`.
4. `ACCP` ist `n` mit LENG 6. Der Beleg (sap-specialist) nennt Typ und Länge; der Initialwert widerspricht sich im
   Auszug. Vermutung: Ziffernfeld.
5. INCLUDE wird flach an der Stelle des `.INCLUDE` eingefügt, rekursiv, Zyklen werden als nicht unterstützt markiert.
   Das XML-Format (`DD03P`, `FIELDNAME=.INCLUDE`, Strukturname in `PRECFIELD`, `COMPTYPE=S`) ist aus den Beispielen
   im Repo belegt. Dass die Komponenten an der Stelle des INCLUDE stehen, ist nur als Flachübernahme belegt. Die
   Reihenfolge ist Festlegung (Test `m25_include_struct`).
6. TTYP: Nur `ROWKIND=S` (Zeilenart Struktur) mit `ACCESSMODE=T` ist abgebildet. Die Bedeutung von `T` als Standard ist
   Annahme (das Beispiel hat nur `T`). Andere Zugriffsarten und Zeilenarten werden beim Gebrauch abgewiesen.
7. Dynpro: Ein Datenelement bekommt den Dynpro-Typ seines Basistyps (`c`, `n`, `d`, `t`, `i`, `p`), dasselbe wie eine
   Deklaration mit diesem Basistyp. Hat das Datenelement eine Konvertierungsroutine (`ALPHA`, `DATUM`), bleibt es
   abgewiesen, weil das Dynpro die Routine nicht anwendet (FR-005).
8. FR-011 bleibt unverändert. Ein `d`-Feld (direkt oder über ein Datenelement ohne Konvertierungsroutine) hat weiter
   Anzeige 10 und Speicher 8. Für das Datenelement-Dynpro-Feld gibt es keinen eigenen Test.

### Offen
- **Abgewiesene Typen** (`INT1`, `INT2`, `INT8`, `FLTP`, `RAW`, `RAWSTRING`, `XSTRING`, `CURR`, `QUAN`): Umsetzung braucht
  Breitenstufen im Codegen (Ganzzahlen), Gleitkomma, einen Bytetyp mit Hexdarstellung und Währungs- und Mengenformat
  mit Referenzfeld. Jeder Punkt wäre ein eigener FR.
- **INCLUDE mit Gruppe oder Suffix:** In den Beispielen kommt nur `.INCLUDE` ohne Suffix vor. Das XML-Format dafür ist
  nicht belegt. Ein solcher Include würde ohne Umbenennung flach übernommen. Das ist eine offene Lücke und kein
  abgefangener Fehler.
- **Reihenfolge des INCLUDE:** Festlegung, nicht vom Doku-Volltext belegt. Belegung über die Doku oder ein System offen.
- **TTYP mit sortiertem oder gehashtem Zugriff, Zeilenart Element:** abgewiesen. Das XML-Format dafür ist im Repo nicht
  belegt.
- **Komponenten einer DDIC-Struktur als Dynpro-Feld** (`ls-komp` mit `ls` aus DDIC): nicht umgesetzt. DDIC-Strukturen
  führen beim Laden keine Dynpro-Typen je Komponente. Der Fehler ist dieselbe Meldung wie bisher.
- **Initialwert numerischer Zeichenfelder** (`n`, `t`, auch `NUMC`, `TIMS`): ABAP-Standard ist `0` bzw. `000000`
  (Vermutung, nicht geprüft). Der Codegen legt Zeichenfelder mit Leerzeichen an. Das ist ungeprüft und nicht Teil dieser
  Umsetzung.
- **poc-crm:** Der Workaround `* WORKAROUND FR-007` in `poc-crm/prog.abap` ist nicht entfernt (Auftrag: poc-crm nicht
  ändern). Eine Kopie mit `DATA: zkunnr TYPE ze_kunnr,` übersetzt ohne Fehler (Exit 0, nur Übersetzung geprüft, kein
  Lauf). Die Akzeptanzfälle `m16_crm` und `m24_*` sind unverändert.
- **Belege:** Die Typbelege stammen aus Suchtreffern der Schlüsselwortdoku (Versionen 7.50 bis 7.54), nicht aus
  vollständig gelesenen Seiten. Ein SAP-System war für die Recherche nicht erreichbar.

### Testfälle
Akzeptanz (`tests/acceptance/`):
- `m25_dtel_numc_tims`: Datenelemente `NUMC` und `TIMS` mit Zuweisung und Ausgabe.
- `m25_include_struct`: Struktur mit `.INCLUDE` in der Mitte, Komponenten einzeln ausgegeben.
- `m25_ttyp_param_attr`: Tabellentyp `TYPE zt_kunden` als Parameter und als Klassenattribut.
- `m25_error_fltp_element`: Datenelement `FLTP` wird abgewiesen (`expected_error.txt`).
- `m25_error_int2_component`: Komponente `INT2` in einer Struktur, Fehler beim Gebrauch (`expected_error.txt`).
- `m25_error_ttyp_sorted`: Tabellentyp mit sortiertem Zugriff wird abgewiesen (`expected_error.txt`).

Unit-Tests (`abap-compiler/src/ddic.rs`): `unsupported_field_keeps_struct_and_marks_the_component`,
`unsupported_basic_types_are_marked_not_mapped`, `numc_accp_and_tims_are_mapped`,
`element_via_unsupported_domain_is_unsupported`, `include_is_flattened_at_its_position`,
`include_chain_is_resolved_recursively_even_when_declared_later`, `include_cycle_is_marked_unsupported`,
`include_of_struct_not_in_export_is_marked_unsupported`, `standard_table_type_with_structure_row_is_mapped`,
`sorted_table_type_is_unsupported`.

Integrationstests (`abap-compiler/tests/ddic_lowering_tests.rs`): `unsupported_element_is_reported_at_use_with_type_name`,
`unsupported_component_is_reported_with_structure_and_component_name`,
`dynpro_field_of_data_element_gets_the_type_of_its_base_type`,
`dynpro_field_of_data_element_with_conversion_routine_is_not_a_dynpro_type`,
`include_is_flattened_in_place_in_the_program_structure`, `standard_table_type_is_usable_as_type_of_a_data_object`,
`sorted_table_type_is_reported_at_use`.

### Erwartungsänderungen
Keine. `m16_crm`, `m24_*` und die übrigen Fälle sind unverändert. Die Änderung am Lader (`.ttyp.xml`) und an der
Dynpro-Typbestimmung hat keine bestehende Erwartung verschoben.

### Änderungen am Code
- `abap-compiler/src/ddic.rs`: Basistypen, Auflösung von INCLUDE, Tabellentypen, Gründe für nicht Abgebildetes.
- `abap-compiler/src/lower/mod.rs`: Vorladung (`preload_ddic`), Dynpro-Typ (`dynpro_field_type`), Fehler beim Gebrauch.
- `abap-compiler/src/lower/decl.rs`: Meldung für nicht abbildbare Typen in `ty_of`, `elem_of` und `LINE OF`.
- `abap-compiler/src/lower/stmt.rs`, `abap-compiler/src/lower/screen.rs`: Dynpro-Typ für `DATA` und Komponenten.
- `abap-compiler/src/project.rs`: `.ttyp.xml` wird aus Verzeichnis und ZIP geladen.
