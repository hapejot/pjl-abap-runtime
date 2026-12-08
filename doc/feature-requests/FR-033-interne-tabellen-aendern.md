# FR-033: Interne Tabellen ändern, löschen, einfügen und gezielt lesen

Status: teilweise umgesetzt. Umgesetzt sind die Punkte 1 und 2 (`DELETE/INSERT/MODIFY ... INDEX`, `READ TABLE ... INDEX ... INTO`),
Akzeptanzfall `065_table_index_ops`. Offen: `MODIFY ... TRANSPORTING` (weist der Compiler ab), Punkt 3 (`sy-tabix` in der
PAI der Tabellenkontrolle), Punkt 4 und 5 (Prüfung der übrigen Anweisungen, Abweisung im Compiler), `WHERE`- und
Schlüsselformen.
Beispiel: cbam (Umbau auf Tabellenkontrollen, Importliste und Bewegungsliste)
Stelle im Beispiel: `cbam/prog.abap`, Methoden `put_import_row`, `put_movement_row`, `run_import_cmd`, `run_movement_cmd`,
`save_list` (Klasse `lcl_cbam_view`). Workaround-Marker: `* WORKAROUND FR-033` (Umsetzung folgt beim Nutzer).

## Problem

Eine Tabellenkontrolle (FR-017) zeigt eine interne Tabelle und überträgt Eingaben je Zeile in den Arbeitsbereich. Für einen
echten Listendialog braucht das Programm aber die Operationen auf der Tabelle selbst: Zeile ändern, löschen, einfügen,
kopieren, gezielt lesen. Beim Umbau des CBAM-Beispiels (Befehlsspalte S, D, C je Zeile) hat sich gezeigt, dass abapc
diese Operationen für interne Tabellen nicht ausführt.

Befunde aus dem Umbau, jeweils mit dem Ergebnis der Prüfung:

| Anweisung | Ergebnis | Geprüft durch |
|---|---|---|
| `APPEND wa TO itab` | läuft | Probe und CBAM-Lauf |
| `LOOP AT itab INTO wa` (mit `EXIT`) | läuft | CBAM-Lauf |
| `itab1 = itab2` (Tabellenzuweisung, auch Attribut `obj->mt` in globale Tabelle) | läuft | Probe und CBAM-Lauf |
| `CLEAR itab` | läuft | CBAM-Lauf |
| `DESCRIBE TABLE itab LINES n` | läuft | CBAM-Lauf |
| `DELETE itab INDEX n` | übersetzt ohne Fehler, Laufzeitabbruch `external function module 'delete_table_range' not implemented` | Probe |
| `MODIFY itab FROM wa INDEX n` | übersetzt ohne Fehler (`ExternalOperation`), Laufzeitverhalten nicht getestet, nach Code wie DELETE | Code `lower/stmt.rs`, `codegen/stmt.rs:306` |
| `INSERT wa INTO itab INDEX n` | wie MODIFY, nicht getestet | Code |
| `READ TABLE itab INDEX n INTO wa` | übersetzt, Laufzeitabbruch `external function module 'read_table' not implemented` (nur mit `ASSIGNING` implementiert) | CBAM-Lauf |
| `CONCATENATE ... SEPARATED BY` | `ExternalOperation` (`concatenate_separated`), nicht getestet | Code |
| `CONCATENATE x y obj->attr INTO z` | Übersetzungsfehler `Invalid operand: ->` | CBAM-Übersetzung |
| Methodenaufruf in `IF`-Bedingung | laut Projektnotiz nicht unterstützt, nicht erneut geprüft | `CLAUDE.md`/README CBAM |
| `TRANSLATE ... TO UPPER CASE` | Schlüsselwort ist im Lowering eingetragen, Ergebnis nicht geprüft | Code `lower/stmt.rs:907` |
| `IS INITIAL` auf interner Tabelle | nicht geprüft, im Umbau vermieden | – |

Die Zeilen mit „übersetzt ohne Fehler“ sind der eigentliche Befund: Eine nicht umgesetzte Anweisung fällt erst zur Laufzeit
auf, und zwar mitten im Dialog. Das Programm wirkt übersetzt korrekt, bricht aber beim Befehl ab.

## Echtes ABAP

- `DELETE itab INDEX n`: löscht die Zeile mit Index n, der Index ist 1-basiert. `sy-subrc` 0 bei Erfolg, 4 wenn es die Zeile nicht gibt.
- `MODIFY itab FROM wa INDEX n [TRANSPORTING f1 f2]`: ersetzt die Zeile; `TRANSPORTING` ändert nur die genannten Komponenten.
- `INSERT wa INTO itab INDEX n`: fügt vor Position n ein, Folgezeilen rücken nach. `sy-tabix` = n.
- `READ TABLE itab INDEX n INTO wa`: kopiert die Zeile, `sy-subrc` und `sy-tabix` werden gesetzt.
- `READ TABLE itab WITH KEY f = v INTO wa` und `WITH TABLE KEY` (Schlüssel über Standardtabelle mit Hilfsindex).
- `LOOP AT itab INTO wa WHERE f = v ...` und `DELETE itab WHERE f = v ...`.
- `CONCATENATE ... SEPARATED BY ...`, `TRANSLATE ... TO UPPER CASE`, `IS INITIAL` für interne Tabellen.
- Umwandlung von Zahlen oder skalaren Werten generell ist nicht Teil der Diskussion hier und ist genau so gültig wir für alle restlichen
  Wertzuweisungen.

## Vorschlag für abapc

Priorität nach Nutzen für Listendialoge:

1. `DELETE itab INDEX n`, `INSERT wa INTO itab INDEX n`, `MODIFY itab FROM wa INDEX n [TRANSPORTING ...]`. Ohne diese drei
   kann eine Tabellenkontrolle nicht schreiben. Der Compiler muss die Operation umsetzen oder mit einem Übersetzungsfehler
   abweisen.
2. `READ TABLE itab INDEX n INTO wa` mit `sy-subrc` und `sy-tabix` (der Fall `ASSIGNING` ist bereits da).
3. `sy-tabix` in der PAI-Schleife der Tabellenkontrolle setzen (wie in PBO, Zeile der Tabelle). Damit entfällt die Formel
   `SY-STEPL + TOP_LINE - 1` im Programm. Der Index muss zur FR-017-Festlegung „Zeilen einfügen und löschen“ passen.
4. `CONCATENATE ... SEPARATED BY`, `TRANSLATE`, Methodenaufruf in `IF` und `IS INITIAL` für Tabellen prüfen und entweder
   umsetzen oder mit Übersetzungsfehler abweisen.
5. Allgemein: Nicht umgesetzte Anweisungen (`Stmt::ExternalOperation`) brechen bereits in der Übersetzung ab, nicht erst im
   Lauf. Eine Liste der bekannten Operationen ist im Compiler zu führen.

**Abgrenzung:** Keine SQL-Tabellenoperationen (die sind FR-018 und Open SQL), keine Sortierung mit `SORT ... BY` (eigener
Request), keine Schlüsseltabellen mit Hashing. Tabellen mit Index bleiben Standardtabellen.

**Abhängigkeit:** FR-017 Stufe B (Zeilen einfügen und löschen) setzt 1 und 3 voraus. Dieser FR ist die Grundlage dafür.

## Auswirkung

- **Compiler:** `abap-compiler/src/lower/stmt.rs` (Zuordnung der Anweisungen, `READ TABLE`, `CONCATENATE`, `TRANSLATE`),
  `abap-compiler/src/codegen/stmt.rs` (Operationen auf Tabellen, `sy-subrc`, `sy-tabix`), `abap-rt` (Tabellenzugriff in der
  Laufzeit, passend zum Typ-Katalog), `codegen/screen.rs` (`sy-tabix` in PAI der Tabellenkontrolle, `emit_tc_loop`).
- **Akzeptanzfälle (Vorschlag, Präfix `m33_`):** `m33_delete_index`, `m33_insert_index`, `m33_modify_transporting`,
  `m33_read_index`, `m33_read_with_key`, `m33_loop_where`, `m33_delete_where`, `m33_tc_pai_tabix` (Zeile 2 in der
  Tabellenkontrolle ist `sy-tabix` 2 bei eingeschränktem Blättern), `m33_error_unsupported_external` (Übersetzungsfehler statt
  Laufzeitabbruch).
- **Beispiele:** `cbam/prog.abap` kann nach Umsetzung die Neuaufbau-Routinen (`put_import_row`, `run_import_cmd`) und die
  Zählschleifen durch direkte Operationen ersetzen. Die Markierung `WORKAROUND FR-033` ist dann zu entfernen.
- **Doku:** `doc/sprache.md` (Abschnitt Tabellen), `doc/dynpro-spezifikation.md` (Abschnitt 12d, `sy-tabix`).

