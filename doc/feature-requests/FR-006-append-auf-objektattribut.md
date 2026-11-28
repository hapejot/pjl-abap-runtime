# FR-006: APPEND auf ein Tabellenattribut eines Objekts

Status: umgesetzt (`APPEND` auf öffentliche Tabellenattribute `obj->attr`; Einschränkungen siehe unten)
Beispiel: keines direkt. Gefunden beim Umbau von poc-crm (Mock-Prüfung in `poc-crm/test/`), nicht von poc-crm benötigt.
Stelle im Compiler (ursprünglich): `abap-compiler/src/lower/stmt.rs` (ExternalOperation `append_object_attribute`, jetzt entfernt)

## Problem
`APPEND ls_k TO lo_mock->mt_kunden.` (Tabellenattribut `mt_kunden` eines Objekts, öffentlich deklariert als
`DATA mt_kunden TYPE TABLE OF zkunde.`) wird übersetzt, ohne Fehler. Das Programm bricht zur Laufzeit mit
`abapc runtime: external function module 'append_object_attribute' not implemented` und Exit 78 ab.
Das ist ein stiller Fehler im Übersetzer: Die Anweisung wird nicht umgesetzt, aber auch nicht abgewiesen.

## Echtes ABAP
`APPEND` auf ein Tabellenattribut eines Objekts ist Standard, genau wie auf eine lokale Tabelle.
Belegt durch die ABAP-Schlüsselwortdokumentation (Stichwort „APPEND“, interne Tabellen als Attribut).
Die Fundstelle ist noch nicht im Repo festgehalten.

## Vorschlag für abapc
- Entweder `APPEND` auf Tabellenattribute umsetzen (bevorzugt, gleiche Logik wie bei lokalen Tabellen).
- Oder bis dahin einen Übersetzungsfehler mit Zeilenangabe ausgeben, statt einer Laufzeitabbruch-Anweisung.
  Dieselbe Regel gilt für die anderen ExternalOperation-Varianten auf Tabellenattributen (`INSERT`, `MODIFY`,
  `DELETE`, siehe FR-002 Stufe 3 und den Bericht zu B-1).

## Auswirkung
- `lower/stmt.rs` (Zweig `APPEND`, Zeile 482), `codegen/` (Tabellenattribut als Ziel).
- Akzeptanzfall: `APPEND` auf ein Tabellenattribut mit Ausgabe, und ein Fall für die Abweisung, falls die
  Umsetzung später kommt.

## Umsetzung (2026-11-28)

Gewählt: Umsetzung (bevorzugte Variante), keine Abweisung. Die Zielseite wird wie bei lokalen Tabellen
aufgelöst. Die Attributauflösung (`field_of`, Objektprüfung, Sichtbarkeit) ist dieselbe wie bei anderen
Attributzugriffen.

- `lower/stmt.rs`: Der Zweig `APPEND` erkennt ein Ziel `obj->attr` nach dem letzten `TO`. Der bisherige
  Sammelzweig `ExternalOperation append_object_attribute` ist entfernt. Ein `->` auf der Wertseite
  (`APPEND o->mv TO lt`) fällt jetzt in den normalen Pfad und wird ausgewertet (vorher Laufzeitabbruch).
- `lower/ir.rs`: `Stmt::Append` hat das Ziel als `Target` (`Var` oder `Attr`) statt als Namen.
- `codegen/data.rs`: `table_target` löst das Ziel auf. Attribute laufen über `object` und `field_of`.
- `codegen/stmt.rs`: Für strukturierte Zeilen wird der Zeilentyp geprüft. Nur eine Struktur gleichen Typs
  ist erlaubt. Vorher verwarf die Zuweisung ein Zeichenfeld in einer Strukturtabelle stillschweigend
  (`store`, Zweig `Dest::Mem`). Die Prüfung gilt für lokale und Attribut-Tabellen.
- `lower/decl.rs`: Ein Attributziel gilt nicht als geschriebener Parameter (wie bei anderen Attributzielen).

Meldungen (englisch, mit Zeile):
- Zeilentyp passt nicht: `Work area does not match the table type`
- `APPEND INITIAL LINE` auf ein Tabellenattribut: `APPEND INITIAL LINE to an object attribute is not supported yet`
  (bewusst nicht umgesetzt; Übersetzungsfehler statt Laufzeitabbruch)
- `APPEND` ohne gültiges Ziel: `APPEND expects 'APPEND value TO obj->attr.'`

Testfälle:
- Akzeptanz `m23_append_object_attribute`: `eins`, `zwei`, `o2`. Der ABAP-Standard ist hier der Maßstab, Ablauf wie
  `m18_table_attribute_loop`, nur mit `APPEND` von außen.
- Akzeptanz `m23_error_append_wrong_line_type`: Struktur eines anderen Typs an eine Objekt-Tabelle.
- Akzeptanz `m23_error_append_chars_to_struct_table`: Zeichenfeld an eine lokale Strukturtabelle.
- Akzeptanz `m23_error_append_initial_line_attribute`: `APPEND INITIAL LINE TO o->mt`.
- Unit-Tests in `abap-compiler/src/lower/mod.rs`: `append_to_object_attribute_has_attribute_target`,
  `append_with_object_attribute_as_value_keeps_local_table_target`,
  `append_initial_line_to_object_attribute_is_a_translation_error`.
- Manuell geprüft (nicht als Akzeptanzfall): `APPEND lw TO me->mt` in Methode funktioniert. Privates Attribut von
  außen ist ein Übersetzungsfehler (`Attribute 'mp' is PRIVATE ...`). Ungebundene Referenz führt zur Laufzeit zu
  `CX_SY_REF_IS_INITIAL`.

Einschränkungen und Festlegungen:
- Die Fehlerfälle für den Zeilentyp (`m23_error_append_wrong_line_type`, `m23_error_append_chars_to_struct_table`)
  sind Projektfestlegungen. Die ABAP-Regel ist nicht belegt: Die Doku ist je Release unterschiedlich formuliert
  (Release 7.50 verlangt Kompatibilität, 7.52 erlaubt Konvertierung nach den Konvertierungsregeln). Ein
  SAP-System stand nicht zur Verfügung, und die Originalseiten konnten nicht vollständig gelesen werden.
  Offen: Welches Release der Compiler abbildet und welche Regel gilt. Bis dahin gilt die strenge Regel.
- `APPEND INITIAL LINE` auf lokale Tabellen ist weiterhin nicht umgesetzt (ExternalOperation `append_initial_line`,
  Laufzeitabbruch). Das ist nicht Teil von FR-006 und bleibt offen.
- Die Schreibvarianten `INSERT`, `MODIFY`, `DELETE` auf Tabellenattribute sind nicht geändert.
