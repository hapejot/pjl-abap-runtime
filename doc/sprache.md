# Sprache und Semantik

Stand: 2026-11-27. Quellen dieser Beschreibung: der Code in `abap-compiler/src/lower/`,
`abap-compiler/src/codegen/`, `abap-compiler/src/ddic.rs`, die Laufzeit `abap-rt/src/` und die
Akzeptanzfälle unter `tests/acceptance/` (157 Fälle).

## 1. Eingaben

- **Einzelne Datei**: `abapc prog.abap -o prog.exe`. Der Quelltext ist ein Report mit `REPORT`
  und `START-OF-SELECTION`.
- **abapGit-Export als ZIP**: `abapc export.zip -o prog.exe`. Hauptprogramm ist das einzige Programm
  mit `REPORT`, oder es wird mit `--program <name>` gewählt. Includes werden aufgelöst.
- **DDIC aus dem Export**: Strukturen (TABL) und Datenelemente (DTEL, DOMA) werden übernommen, soweit
  sie abbildbar sind. Typen: `CHAR`, `NUMC`, `CLNT`, `LANG`, `ACCP`, `CUKY`, `UNIT`, `DATS` (8 Zeichen),
  `TIMS`, `INT4`, `STRG`, `DEC`. Andere Typen führen dazu, dass das Objekt übersprungen wird; der Grund
  erscheint als Hinweis (`ddic.rs`).

## 2. Typen

| ABAP | Im Compiler | Bemerkung |
|---|---|---|
| `i` | 4-Byte-Ganzzahl (`Ty::Int`) | Überlauf ist Laufzeitfehler (Entscheidung, siehe 7) |
| `c` (`LENGTH n`) | Puffer fester Länge aus UTF-16-Einheiten | Länge in Zeichen, nicht Bytes (belegt: `m3_unicode_char_len`) |
| `string` | Handle auf `RtStr` | wird nie freigegeben, es gibt keinen GC (`abap-rt/src/lib.rs`) |
| `p` / `DEC` | gepackte Dezimalzahl, Ziffernarithmetik beliebiger Länge | Commit `2c190dc`; Speicherform BCD (`abap-rt/src/decimal.rs`) |
| `TABLE OF <typ>` | interne Tabelle (`RtTable`) mit Elementen `i`, `c`, `string` oder Struktur | Zeilen werden als Bytes kopiert |
| Struktur (`BEGIN OF ... END OF`, TABL) | feste Feldfolge im Speicher | Layout in `codegen/layout.rs` |
| `REF TO <klasse>` | Zeiger auf Objekt | `CREATE OBJECT` legt es an |
| Feldsymbole | `FIELD-SYMBOLS`, `ASSIGN`, auch dynamisch | belegt: `m9*`, `m4c_is_assigned` |

`n` und `t` werden über DDIC als Zeichenfelder fester Länge abgebildet (`NUMC`, `TIMS`).
Eine eigenständige Numerik für `n` gibt es nicht. Zeichenfelder tragen ihre Zeichenart (`c`, `n`, `t`). Sie
bestimmt den Initialwert, siehe unten.

**Initialwerte je Typ (FR-020):** Deklaration ohne `VALUE`, `CLEAR`, Strukturkomponenten, Attribute,
`APPEND INITIAL LINE` und `IS INITIAL` verwenden den Initialwert des Typs.

| Typ | Initialwert | Belegt |
|---|---|---|
| `c` | Leerzeichen über die ganze Länge | `m38_initial_c_is_blank` |
| `n` | Ziffer `0` über die ganze Länge (z. B. `0000`) | `m38_initial_n_declared`, `m38_initial_n_is_initial` |
| `t` | `000000` | `m38_initial_t_declared` |
| `d` | `00000000` | FR-011, siehe unten |
| `i`, `p` | 0 | bestehende Fälle |
| `string` | leer | bestehende Fälle |

- `IS INITIAL` vergleicht mit dem Initialwert des Typs, nicht mit Leerzeichen. Bei `n(4)` ist es wahr bei `0000`
  und falsch bei `0001`. Belegt: `m38_initial_n_is_initial`.
- Teilfeld: `c` ergibt `c`, `n`, `d` und `t` ergeben `n` (Keyword-Doku, Tabelle „Substring Access“). Belegt:
  `m38_initial_n_substring`.
- `CLEAR` setzt den Initialwert des Typs. Festlegung des Auftraggebers, nicht aus der Doku belegt. Belegt:
  `m38_clear_n_and_t`.
- Strukturkomponenten beginnen mit dem Initialwert ihres Typs. Festlegung des Auftraggebers, nicht aus der Doku
  belegt. Belegt: `m38_struct_component_n`, `m38_append_initial_line_n`.
- Feldsymbole (`ASSIGN`) und Formalparameter prüfen Zeichenfelder gleicher Länge ohne Rücksicht auf die Zeichenart.
  Das ist das Verhalten vor FR-020, nicht eigens belegt. Regressionsfall: `m12_sql_exception_in_endselect`.
- Offen: Der Initialwert von `x` (X'00') ist nicht umgesetzt, `x` wird wie `c` gespeichert. Zuweisung von Zeichen an
  `n` ist nicht geregelt (FR-020).

**Datum `d` (`DATS`, FR-011):** eigener Typ `Ty::Date`, nicht mehr `c(8)`. Speicher 8 Zeichen `JJJJMMTT`.
- Initialwert `00000000` bei Deklaration, in Strukturen, Attributen und Tabellenzeilen. `CLEAR` setzt darauf zurück.
  `IS INITIAL` ist wahr genau bei `00000000`. Belegt: `m24_date_initial_display`, `m24_date_is_initial`,
  `m24_date_struct_attr_table`, `m24_date_clear`.
- Zuweisung eines Zeichenwerts: enthält der Wert ein Leerzeichen (auch leer oder blank), wird `00000000` gesetzt.
  Festlegung des Auftraggebers, belegt: `m24_date_blank_assign`. Die Doku sagt nur, dass die ersten acht Stellen als
  `JJJJMMTT` gelesen werden.
- Ganze Zahl an `d`: Übersetzungsfehler. Das Verhalten ist nur für 0 belegt. Belegt: `m24_error_date_from_integer`.
- Ausgabe (`WRITE`): immer 10 Zeichen. Initialwert als Leerzeichen, sonst `TT.MM.JJJJ` (`20261120` → `20.11.2026`).
  Projektfestlegung, das SAP-Format ist benutzerabhängig. Belegt: `m24_date_display_format`, `m24_date_ddic_convexit`.
- Teilfeld `d+4(2)` ist erlaubt (Ergebnis `n`), belegt: `m24_date_display_format`.
- DDIC: `DATS` wird `d`. Die Domäne `zd_datum` trägt den CONVEXIT `DATUM` (Projektroutine). Belegt:
  `m24_date_ddic_convexit`.
- Datenbank: ein `DATS`-Wert mit Leerzeichen wird beim Lesen zu `00000000`. Dynpro: Anzeige 10 Zeichen,
  Eingabe nur `TT.MM.JJJJ` oder leer (Annahme, siehe FR-011).
- Die SAP-Doku belegt im Wesentlichen den Initialwert `00000000` (Keyword-Dokumentation, als Snippet). Alle übrigen
  Aussagen oben sind Festlegungen oder Annahmen, siehe `doc/feature-requests/FR-011-datum-initialwert.md`.

**DDIC-Basistypen (FR-007, Stufe 1) und Tabellentypen (Stufe 2):**

| DDIC | Im Compiler | Bemerkung |
|---|---|---|
| `CHAR`, `CLNT`, `LANG`, `CUKY`, `UNIT` | `c` (`Ty::Char`, Länge LENG) | |
| `NUMC`, `ACCP` | `n` (`Ty::Char(n, CharKind::N)`, Dynpro-Typ `n`) | `ACCP` mit LENG 6. Initialwert `0` über die Länge (FR-020) |
| `TIMS` | `t` (`Ty::Char(6, CharKind::T)`) | Dynpro-Typ `t`. Initialwert `000000` (FR-020) |
| `DATS` | `d` (`Ty::Date`) | FR-011 |
| `INT4` | `i` | |
| `STRG` | `string` | |
| `DEC` | `p` mit Stellen (LENG) und Nachkommastellen (DECIMALS). Die Bytezahl folgt aus den Stellen (`packed_bytes`: Stellen / 2 + 1), nicht aus INTLEN (FR-031 Stufe 2b) | Bytes nur dort, wo Codegen, Dynpro oder Datei-Adapter einen Speicherbereich brauchen |
| `INT1`, `INT2`, `INT8` (als DDIC-Komponente) | Layout-Länge 3, 5, 19 Stellen (gemessen auf h20). Programm und RFC weiter abgewiesen | siehe unten. Im Programm als `TYPE int1`, `int2`, `int8` seit Abschnitt 5z |
| `RAW n` (DDIC, Datenelement) | Bytefeld fester Länge, `n` Bytes (LENG). Seit Abschnitt 5z-2 (Stufe 2) als `TYPE` nutzbar, nicht als Parameter einer Remote-Schnittstelle | siehe 5z-2, Stufe 2 |
| `CURR`, `QUAN`, `FLTP`, `RAWSTRING`, `XSTRING` (DDIC) | nicht abgebildet, Übersetzungsfehler | siehe unten. Im Programm sind `x` und `xstring` seit Abschnitt 5z-2 nutzbar |

- Die Struktur bleibt beim Export erhalten, auch wenn ein Feld einen nicht abgebildeten Typ hat. Der Fehler kommt erst
  beim Gebrauch des Typs. Die Meldungen kommen seit FR-031 Stufe 2b aus dem Typ-Katalog (`types/error.rs`): Name in
  Kleinbuchstaben, Komponente als `typ-feld`. Belegt: `m25_error_int2_component`, `m25_error_fltp_element`.
  - Geändert (Stufe 2b), `m25_error_int2_component`. Alt: `Type 'ZS2' is not supported: component 'MENGE' has DDIC type
    INT2, which is not supported yet`. Neu: `type 'zs2-menge' is not supported: has DDIC type INT2, which is not supported yet`.
  - Geändert (Stufe 2b), `m25_error_fltp_element`. Alt: `Type 'ZE_FLOAT' has DDIC type FLTP, which is not supported yet`.
    Neu: `type 'ze_float' is not supported: has DDIC type FLTP, which is not supported yet`.
  - Geändert (Stufe 2b), `m25_error_ttyp_sorted`. Alt: `Type 'ZT_SORTED' has table access mode S, which is not supported
    yet`. Neu: `type 'zt_sorted' is not supported: has table access mode S, which is not supported yet`.
- Abgewiesen wird, weil der Codegen keine passende Breite und kein passendes Verhalten hat. Für `INT1`, `INT2` und `INT8`
  gilt das als DDIC-Komponente, siehe Abschnitt 5z. Im Programm sind sie seit 5z als eigene Typen nutzbar. `INT1` und
  `INT2` haben eigene Bereiche (0 bis 255, -32768 bis 32767), `INT8` hat 8 Byte, `FLTP` ist Gleitkomma. Ein Abbild als
  `i` würde den Bereich still ändern. `RAW` ist seit 5z-2 abgebildet. `RAWSTRING` und `XSTRING` sind nicht belegt (siehe 5z-2). `CURR` und `QUAN` brauchen ein
  Referenzfeld (Währungs- und Mengenformat), das ist ein eigener Punkt.
- Tabellentypen (TTYP): nur Zeilenart Struktur mit Standardzugriff. `DATA x TYPE zt_tab.`, Parameter `TYPE zt_tab` und
  Attribut `TYPE zt_tab` sind Tabellen mit dieser Zeile. Belegt: `m25_ttyp_param_attr`. Sortierte und gehashte Tabellen
  werden beim Gebrauch abgewiesen (`m25_error_ttyp_sorted`).
- INCLUDE in einer Struktur (`.INCLUDE`) wird an seiner Stelle flach eingefügt, auch verschachtelt. Belegt:
  `m25_include_struct`. Gruppen- und Suffixnamen werden nicht ausgewertet (offen, siehe FR-007).
- Ein Dynpro-Feld mit DDIC-Datenelement ist erlaubt, wenn der Basistyp im Dynpro darstellbar ist (`c`, `n`, `d`, `t`,
  `i`, `p`). Hat das Datenelement eine Konvertierungsroutine, bleibt es abgewiesen (FR-005).

Unbekannte Typnamen sind ein Übersetzungsfehler mit Zeile (FR-010): `DATA x TYPE zfoo.` meldet `Unknown type 'zfoo'`,
`DATA x TYPE zcl_nix=>ty_foo.` meldet `Type 'zcl_nix=>ty_foo' is not defined`. Bekannt sind Quelle, Includes und
DDIC aus `--ddic`. Ausgenommen bleiben Builtins und SAP-Systemtypen (`cl_`, `if_`, `cx_`,
`trwbo_`), die abapc nicht liest. Systemfelder `sy-...` müssen in `SYST` deklariert sein (Abschnitt 2a). Belegt: Akzeptanzfälle `m22_error_unknown_type`, `m22_error_unknown_qualified_type`,
`m22_error_unknown_ref_to`.

## 2a. Systemfelder (`SY`)

`SY` ist eine globale Variable vom Typ `SYST` (eingebauter Typ, siehe Abschnitt 2). Die Systemfelder `SY-…` sind ihre
Komponenten. `SY-SUBRC` und `sy-subrc` bezeichnen dasselbe Feld. `SY` kann als Ganzes gelesen und zugewiesen werden
(`lx_sy = sy.`, Fall `055_sy_is_structure`). Im Speicher ist `SY` ein Global der Struktur, jedes Systemfeld ist ein
Feld darin (Codegen, `abap_g_sy`).

Die folgende Tabelle listet alle Felder von `SYST`. Die Typen übernimmt der Übersetzer aus `SYST`; sie sind nicht gegen
ein SAP-System geprüft. Die Spalte „Gesetzt durch“ nennt, wer den Wert während des Laufs schreibt. „Nicht gesetzt“ heißt:
Das Feld hat den Initialwert und das Programm ändert es nicht. „Beleg“ nennt den Abschnitt, der das Feld ausdrücklich
behandelt.

| Feld              | Typ     | Gesetzt durch                                                                              | Beleg                                         |
| ----------------- | ------- | ------------------------------------------------------------------------------------------ | --------------------------------------------- |
| `SUBRC`           | `i`     | Anweisungen mit Rückgabewert: SQL, Funktionsbausteine, `CREATE DATA`, Datenreferenzen, RFC | Abschnitte 5a, 5m, 5q, 5v, 5x                 |
| `TABIX`           | `i`     | `LOOP AT` (Zeilenindex im Schleifenkörper, nach `ENDLOOP` wieder der Wert davor), `READ TABLE … INDEX` (die gelesene Zeile), `APPEND` (Zeilenzahl nach dem Anhängen). Hash-Tabellen und Schlüssel-Zugriffe fehlen (Lücke) | Abschnitt 2a, Fall `064_sy_tabix`            |
| `INDEX`           | `i`     | Nicht gesetzt                                                                              | Lücke gegenüber dem Standard                  |
| `DBCNT`           | `i`     | SQL: Zahl der gelesenen oder betroffenen Zeilen                                            | Abschnitt 5a                                  |
| `CUCOL`           | `i`     | Nicht gesetzt                                                                              | Lücke gegenüber dem Standard                  |
| `CUROW`           | `i`     | Nicht gesetzt                                                                              | Lücke gegenüber dem Standard                  |
| `FDPOS`           | `i`     | Nicht gesetzt                                                                              | Lücke gegenüber dem Standard                  |
| `TFILL`           | `i`     | Nicht gesetzt                                                                              | Lücke gegenüber dem Standard                  |
| `LOOPC`           | `i`     | Tabellenkontrolle im Dynpro (Schleifenindex)                                               | Abschnitt 5l                                  |
| `STEPL`           | `i`     | Tabellenkontrolle im Dynpro (erste Zeile des Ausschnitts)                                  | Abschnitt 5l                                  |
| `ARGC`            | `i`     | Prolog des Programms: Zahl der Kommandozeilenargumente                                     | Abschnitt 5y                                  |
| `ARG0` bis `ARG9` | `c` 255 | Prolog des Programms: Kommandozeilenargumente                                              | Abschnitt 5y                                  |
| `REPID`           | `c` 40  | Nicht gesetzt (Programmname)                                                               | Lücke gegenüber dem Standard                  |
| `UNAME`           | `c` 12  | Nicht gesetzt (Benutzername)                                                               | Lücke gegenüber dem Standard                  |
| `UCOMM`           | `c` 70  | Dynpro: Funktionscode der Eingabe                                                          | `doc/dynpro-spezifikation.md` (Funktionscode) |
| `DYNNR`           | `c` 4   | Dynpro: Nummer des laufenden Bildes                                                        | `doc/dynpro-spezifikation.md`                 |
| `LANGU`           | `c` 1   | Nicht gesetzt (Anmeldesprache)                                                             | Lücke gegenüber dem Standard                  |
| `MSGTY`           | `c` 1   | Nicht gesetzt (Meldungsart)                                                                | Lücke gegenüber dem Standard                  |
| `DATUM`           | `d`     | Prolog des Programms: Systemdatum (UTC, siehe Festlegung)                                  | Fall `063_sy_datum_uzeit`                     |
| `UZEIT`           | `t`     | Prolog des Programms: Systemuhrzeit (UTC, siehe Festlegung)                                | Fall `063_sy_datum_uzeit`                     |

Jeder Zugriff auf `SY-<FELD>` setzt voraus, dass `<FELD>` in `SYST` deklariert ist. Ein Feld, das `SYST` nicht hat, zum
Beispiel `SY-ZZFELD`, ist ein Übersetzungsfehler: `Field 'sy-zzfeld' is not declared`. Das gilt für Ausdrücke, Ziele,
Typangaben (`TYPE sy-zzfeld`, `LIKE sy-zzfeld`, `LINE OF`) und Elementtypen von Tabellen. Es gibt keinen stillen
Ersatzwert. Belegt: Akzeptanzfälle `062_error_sy_undeclared_field`, `055_sy_is_structure`.

**Festlegung des Projekts**: `SY-DATUM` und `SY-UZEIT` werden beim Start des Programms aus derselben Systemuhr gesetzt,
in UTC. Die Zeitzone des Application Servers ist noch nicht festgelegt.

**SY-TABIX im Detail** (Belege: ABAP-Schlüsselwortdokumentation, Release 7.52, Seiten „LOOP AT itab“, „READ TABLE“,
„APPEND“ und „Systemfelder“):
- `LOOP AT itab`: Im Schleifenkörper steht in `SY-TABIX` der 1-basierte Zeilenindex der aktuellen Zeile. Nach `ENDLOOP`
  steht wieder der Wert von vor der Schleife. Läuft die Schleife nicht (leere Tabelle), bleibt der Wert unverändert.
  Ein Verlassen mit `EXIT` behandelt abapc wie `ENDLOOP`. Die Doku nennt diesen Fall nicht ausdrücklich (Vermutung).
- `READ TABLE … INDEX n`: `SY-TABIX` ist `n`, die gelesene Zeile.
- `APPEND`: `SY-TABIX` ist die Zeile der zuletzt angehängten Zeile.
- Nicht umgesetzt: Hash-Tabellen (Doku: `SY-TABIX` ist dort 0). abapc unterscheidet die Tabellenarten derzeit nicht. Zugriff
  über Schlüssel bei `READ TABLE`. Bei `INSERT ... INDEX` und `MODIFY ... INDEX` setzt abapc `SY-TABIX` auf den Index,
  wenn die Operation gelingt (FR-033, Fall `065_table_index_ops`); bei `DELETE ... INDEX` bleibt `SY-TABIX` unverändert.

Fehlt ein Feld, das der Standard hat, ist das eine Lücke der Struktur `SYST`. Sie wird durch Ergänzen von `SYST` geschlossen,
nicht durch Ausnahmen im Übersetzer.

**Festlegung des Projekts**: Die Felder `ARGC` und `ARG0` bis `ARG9` gehören nicht zum SAP-Standard. Ihr Name und ihre
Länge sind eine Vorgabe des Projekts (Abschnitt 5y).

## 3. Zeichen, Längen und Vergleich

- Intern sind Zeichen UTF-16-Einheiten. Die Ausgabe erfolgt als UTF-8. Längen sind immer Zeichenzahlen.
- Zeichenfelder werden mit Leerzeichen aufgefüllt. Zuweisung kürzt auf die Feldlänge (`m3_char_truncate`).
- Beim Vergleich von `c`-Feldern werden nachgestellte Leerzeichen ignoriert (belegt:
  `m3_char_compare_padding`). Für `string` gilt das nicht.
- Teilfelder `name+off(len)` sind 0-basiert, wie in ABAP (`m3_offset_read`, `m3_offset_write`).
  Ein Offset außerhalb des Feldes ist ein Übersetzungsfehler (`m3_error_offset_out_of_range`).
- Teilfelder ohne Offset: `name(len)`, `struct-komp(len)` und `<fs>-komp(len)` (belegt:
  `003_component_slice`). Ohne `+off` beginnt das Teilfeld bei 0.
- Unterscheidung Teilfeld/Methodenaufruf im Parser über Leerzeichen: `c(10)` ist ein Teilfeld
  (keine Leerzeichen nach `(`), `c( 10 )` und `meth( )` sind Aufrufe. Eingebaute Funktionen
  (`boolc`, `strlen`, `xstrlen`, `lines`) bleiben Aufrufe.
- `CONCATENATE` mit `COMPRESSED` entfernt nachgestellte Leerzeichen der Operanden. Ohne
  `RESPECTING BLANKS` sind die Leerzeichen erhalten (`m3_concatenate_keeps_blanks`).

## 4. Ausdrücke und Operatoren

- Arithmetik `+`, `-`, `*`, `/`, `MOD`, unäres Minus, Klammern. Präzedenz ist getestet (`m1_precedence`).
- Division `/` bei `i` rundet kaufmännisch, Hälfte von Null weg (`m1_div_trunc`: `7 / 2` ergibt 4).
- `DIV` bei `i` schneidet die Nachkommastellen ab (`m1_div_keyword`: `7 DIV 2` ergibt 3). Negative Werte
  werden zur Null hin abgeschnitten; ob stattdessen immer nach unten gerundet werden soll, ist offen.
  Bei DEC-Feldern nutzt `DIV` bisher dieselbe Routine wie `/` und ist daher noch nicht korrekt.
- Verkettung `&&` und String-Templates `|...|` (`m3_string_concat_op`, `m3d_string_template`).
- Vergleiche `=`, `<>`, `<`, `>`, `<=`, `>=`; Logik `AND`, `OR`, `NOT`; `IS INITIAL` (`m2_cond_and_or_not`, `m2b_is_initial`).
- `LINES OF`, `STRLEN` und andere Ausdrucksfunktionen über den AST in `ast.rs`.

## 5. Anweisungen

Der Parser erkennt die folgenden Schlüsselwörter. Die Liste steht in `abap-compiler/src/lower/stmt.rs`.
Ob ein Schlüsselwort ausführbar ist, hängt vom Fall ab. Unbekannte Anweisungen führen zu einem
Übersetzungsfehler `Nicht unterstütztes Statement: <Name>` (belegt: `m1_unknown_stmt`, dort `SORT`).

**Ausführbar, mit Akzeptanzfällen:**

- Daten: `DATA`, `CONSTANTS ... VALUE`, `CLEAR`, `MOVE`, `MOVE EXACT`, `SET`, `FIELD-SYMBOLS`, `ASSIGN`, `UNASSIGN`
- Zeichenketten: `CONCATENATE`, `WRITE`
- Tabellen: `APPEND` (auch auf Tabellenattribute `obj->attr`, FR-006, `m23_*`; `APPEND INITIAL LINE TO tab` auf lokale Tabellen, B-4, `m32_*`), `READ TABLE` (mit `INDEX`, `ASSIGNING`, `INDEX ... INTO wa`, FR-033), `DELETE/INSERT/MODIFY ... INDEX` (FR-033, `065_table_index_ops`), `DESCRIBE TABLE ... LINES`, `LOOP AT` (`m4_*`)
- Kontrollfluss: `IF`/`ELSEIF`/`ELSE`, `CASE`/`WHEN`/`OTHERS`, `DO ... TIMES`, `WHILE`, `EXIT`, `CONTINUE`, `CHECK`
- Unterprogramme: `PERFORM` mit `USING`/`CHANGING` (`m5_*`)
- Klassen und Methoden: `CLASS`, `INTERFACE`, `CREATE OBJECT`, `CALL METHOD`, Methodenaufrufe in Ausdrücken, `RETURNING` (`m5*`, `m6*`)
- Ausnahmen: `RAISE EXCEPTION`, `TRY`/`CATCH` (`m8_exceptions`)

**Erkannt, Verhalten nur teilweise belegt oder als Platzhalter:**

- `CALL FUNCTION` mit dynamischem Namen (`CALL FUNCTION lv_name`) ist seit FR-025 umgesetzt (Abschnitt 5q). Die
  Laufzeitfunktion `abap_rt_external_call` ist für andere Operationen weiterhin ein Platzhalter (Exit 78).
  Bausteine mit literalem Namen sind umgesetzt (Abschnitt 5m). `TABLES` ist seit FR-021 Stufe 2 umgesetzt (Abschnitt 5r).
  `DESTINATION` (FR-023) ist nicht umgesetzt und ergibt einen Übersetzungsfehler.
- `SUBMIT`, `EXPORT`/`IMPORT`, `RECEIVE`, `WAIT`,
  `AUTHORITY-CHECK`, `MESSAGE`, `CONVERT`, `FIND`/`SEARCH`/`SHIFT`/`SPLIT`/`CONDENSE`/`TRANSLATE`/`OVERLAY`,
  `REPLACE`, `COLLECT`, `DESCRIBE` (weitere Formen), `GET`: im Code erkannt, aber ohne
  Akzeptanzfall. Ihre Semantik ist daher nicht festgelegt.

**Ignoriert (kein Laufzeitverhalten):**

- `REPORT`, `TYPES`, `TABLES`, `PARAMETERS`, `SELECT-OPTIONS`, `SELECTION-SCREEN`, `CLASS ... DEFERRED`,
  `INTERFACE ... DEFERRED`.
- `INCLUDE ... IF FOUND`, wenn die Datei fehlt. Ein `INCLUDE` ohne `IF FOUND` mit fehlender Datei ist
  ein Fehler (`m5_include_unresolved`).

## 5a. Datenbankzugriff (Open SQL)

Die Datenbank ist eine Laufzeit-Schnittstelle mit austauschbaren Adaptern (SQLite, Datei mit festem Satzaufbau,
externer Prozess). Der Dateiadapter (`file`, FR-022) kennt nur `SELECT` und `INSERT`. Satzaufbau kommt aus der
DDIC-Tabelle, Feldtypen `C`, `N`, `D`, `T`. Einzelheiten stehen in [sql-spezifikation.md](sql-spezifikation.md), Abschnitt 7.4.
Der Compiler erzeugt pro Anweisung eine Zwischenstruktur (SQL-IR, JSON). Die Laufzeit führt sie aus. Die
Spezifikation steht in [sql-spezifikation.md](sql-spezifikation.md).

**Phase 1 (umgesetzt, Akzeptanzfälle `m11_*`):**

- `SELECT [SINGLE] <* | Spalten> FROM <tab> [WHERE …] [ORDER BY …] [UP TO n ROWS] INTO <ziel>` aus einer Tabelle,
  mit Zielen Arbeitsbereich, `@DATA(…)`, `INTO TABLE`, `APPENDING TABLE`.
- `SELECT … ENDSELECT` als Cursor. `SY-DBCNT` zählt die gelesenen Zeilen, `SY-SUBRC` ist 0 bei mindestens
  einer Zeile, sonst 4.
- WHERE mit `=`, `<>`, `<`, `<=`, `>`, `>=`, `BETWEEN`, `IN (…)`, `LIKE`, `AND`, `OR`, `NOT`, Klammern.
  Hostvariablen mit `@x` oder `:x`.
- Prüfung zur Übersetzungszeit: unbekannte Tabelle oder Spalte, Typkonflikt bei Vergleichen. Meldungen englisch,
  mit Zeile. `abapc --dump-sql <datei>` zeigt die IR.

**Phase 2 (umgesetzt, Akzeptanzfälle `m12_*`):**

- `INSERT` als Einzelsatz (`VALUES`, `FROM wa`) und `INSERT … FROM TABLE` (mit `ACCEPTING DUPLICATE KEYS`).
- `UPDATE … SET … WHERE …` und `UPDATE … FROM wa` (Zeile nach Schlüssel).
- `DELETE FROM … WHERE …`, `DELETE … FROM wa`, `DELETE FROM TABLE itab`.
- `MODIFY … FROM wa` und `MODIFY … FROM TABLE itab` (Upsert nach Schlüssel).
- `COMMIT WORK [AND WAIT]`, `ROLLBACK WORK`.
- `CORRESPONDING FIELDS OF` bei `SELECT`.
- `SY-DBCNT` zählt betroffene Zeilen. `SY-SUBRC` ist 4, wenn keine Zeile betroffen ist.

Dublette bei einem Einzelsatz-`INSERT`: `SY-SUBRC` 4, keine Ausnahme. Bei `INSERT FROM TABLE` ohne
`ACCEPTING DUPLICATE KEYS` bricht das Programm mit einem Laufzeitfehler ab (`duplicate key`) und die offene
LUW wird zurückgerollt. Eine Ausnahmeklasse `CX_SY_OPEN_SQL_DB` ist noch nicht umgesetzt.

Transaktionen: Eine LUW je Verbindung beginnt beim ersten schreibenden Zugriff. Offene LUWs werden am
Programmende und bei `LEAVE PROGRAM` zurückgerollt.

`LIKE` ist case-sensitiv wie in ABAP. Ein `ESCAPE` wird abgelehnt.

Übersetzung mit `abapc --db-config <datei>`: Der Compiler prüft die Fähigkeiten der Verbindungen zur
Übersetzungszeit. Verbindungen vom Typ `postgres` und `odata` sind in dieser Version nicht verfügbar und
führen zu einem Übersetzungsfehler. Verbindungen vom Typ `extern` werden erst zur Laufzeit geprüft.

Trace: Mit der Umgebungsvariablen `ABAPC_TRACE_SQL` gibt das Programm Dialekttext und Parameternamen auf
stderr aus, keine Feldwerte.

**Nicht unterstützt (Übersetzungsfehler):** Joins, Aliase mit `~`, `DISTINCT`, `OFFSET`, Aggregate,
`GROUP BY`, `HAVING`, `FOR ALL ENTRIES`, `CONNECTION`, `IS NULL`, Unterabfragen, `ESCAPE`, `STRING`-Spalten,
`INSERT` mit Spaltenliste, `UPDATE … FROM TABLE`.

Konfiguration: `<NAME>.toml` neben der EXE oder im Arbeitsverzeichnis, oder `ABAPC_DB_CONFIG`. Die Datei
enthält keine Geheimnisse, nur Namen von Umgebungsvariablen (Spezifikation, Abschnitt 9).

## 5b. Interne Tabellen als Parameter und Attribute (FR-002)

Umgesetzt in drei Stufen. Tabellenparameter (`IMPORTING`, `EXPORTING`, `CHANGING`, `RETURNING`), `FORM`-Parameter,
Tabellenzuweisung `tab = expr`, `SELECT ... INTO TABLE` in einen Tabellenparameter und Tabellenattribute
in Klassen. Die Belege sind Doku-Ausschnitte aus Suchtreffern (ABAP-Schlüsselwortdokumentation, Stichworte
„Internal tables“, „Method parameters“, „INTO TABLE“), nicht vollständig gelesene Seiten. Ein SAP-System
stand für den Abgleich nicht zur Verfügung. Die Quelle je Fall steht in der Spalte „Quelle“.

| Akzeptanzfall | Ausgabe bzw. Fehler | Quelle |
|---|---|---|
| `m18_table_param_importing` | `alpha`, `beta` (je Zeile) | ABAP-Standard: IMPORTING-Tabelle, Schleife über den Parameter |
| `m18_table_param_exporting` | `gamma`, `delta` | ABAP-Standard: EXPORTING-Tabelle. Die Methode leert mit `CLEAR`, daher hängt der Fall nicht an Festlegung 8 |
| `m18_table_param_changing` | `alt`, `neu` | ABAP-Standard: CHANGING-Tabelle, Änderung wirkt im Aufrufer |
| `m18_table_return` | `eins`, `zwei` | ABAP-Standard: RETURNING-Tabelle wird per Wert übergeben, Zuweisung `lt = o->make( )` |
| `m18_table_assign` | `a`, `b`, `c`, `original`, `a`, `b` | ABAP-Standard: `lt2 = lt` kopiert alle Zeilen. Der Inhalt des Ziels wird ersetzt. Eine spätere Änderung des Ziels wirkt nicht auf die Quelle |
| `m18_table_form_param` | `form` | Festlegung 5 (FORM-Tabellenparameter aktiv). Typisierung `TYPE TABLE OF` ist ABAP-Standard |
| `m18_table_param_select` | `0400`, `0401` | ABAP-Standard: `SELECT ... INTO TABLE` leert das Ziel, vorher gefüllte Zeile `9999` verschwindet. Ausgabe `n(4)` ist die Zeichenform der Spalte |
| `m18_table_attribute_loop` | `eins`, `zwei`, `o2` | ABAP-Standard: Tabellenattribut je Objekt. Das Wort `o2` ist eine Überschrift des Programms, danach ist das Objekt `o2` leer |
| `m18_table_attribute_select` | `0400`, `0401` | ABAP-Standard: `SELECT ... INTO TABLE` in ein Tabellenattribut, derselbe Ablauf wie `m18_table_param_select` |
| `m18_error_table_param_type` | `Type does not match formal parameter: 'lt'` | Festlegung 7 (Typprüfung). Der Fehlertext ist eine Projektfestlegung |
| `m18_error_importing_table_write` | `Importing parameter 'it' is read-only and cannot be changed` | ABAP-Standard: Schreiben auf IMPORTING ist ein Syntaxfehler (Doku-Ausschnitt). Der Fehlertext ist Projektfestlegung |
| `m18_error_importing_scalar_write` | `Importing parameter 'iv' is read-only and cannot be changed` | wie oben, für einen Skalar `TYPE i` |

Zu FR-006 (`APPEND` auf ein öffentliches Tabellenattribut `obj->attr`):

| Akzeptanzfall | Ausgabe bzw. Fehler | Quelle |
|---|---|---|
| `m23_append_object_attribute` | `eins`, `zwei`, `o2` | ABAP-Standard: `APPEND` von außen auf ein Tabellenattribut, Ausgabe über eine Schleife in der Methode. Das Objekt `o2` ist leer |
| `m23_error_append_wrong_line_type` | `Work area does not match the table type` | Projektfestlegung. Die ABAP-Regel ist je Release unterschiedlich formuliert und nicht belegt (siehe FR-006) |
| `m23_error_append_chars_to_struct_table` | `Work area does not match the table type` | Projektfestlegung, wie oben. Zeichenfeld an eine lokale Strukturtabelle |
| `m23_error_append_initial_line_attribute` | `APPEND INITIAL LINE to an object attribute is not supported yet` | Projektfestlegung: nicht umgesetzt, Übersetzungsfehler statt Laufzeitabbruch |

Zu B-4 (`APPEND INITIAL LINE TO tab` auf eine lokale Tabelle):

Angehängt wird eine Zeile, deren Komponenten die Initialwerte ihres Typs haben (`i` 0, `c` Leerzeichen, `n` Nullen, `t` `000000`, `d` `00000000`, `string` leer, Strukturen komponentenweise; FR-020). Es gibt keinen Quellwert. Belegt nur über Ausschnitte aus Suchtreffern der Keyword-Doku zu `APPEND` (Variante `INITIAL LINE`) und zu den Initialwerten der Datentypen (Volltext nicht gelesen).

| Akzeptanzfall | Ausgabe | Quelle |
|---|---|---|
| `m32_append_initial_line` | `three lines`, `zero`, `value`, `zero`, `date initial`, `char initial`, `int initial` | ABAP-Standard: Initialwerte je Zeilentyp (Tabelle `i`, `d` und Struktur mit `c`- und `i`-Komponente) |

## 5c. Verkettete Aufrufe und Komponentenzugriff auf Attribute (FR-003)

Umgesetzt: Aufrufketten `a->m( )->n( )`, `a->attr->m( )`, `a->m( )->attr` (auch als Anweisung), Lesen und
Schreiben einer Strukturkomponente über ein Objekt `obj->struktur-komponente` (auch verschachtelt, nur
Lesen über Ketten) sowie die Sichtbarkeitsprüfung für Attribute beim Zugriff von außen.
Die Belege sind Doku-Ausschnitte aus der ABAP-Schlüsselwortdokumentation (Stichworte „Method calls“,
„Object component selector“, „Structure component selector“, „PRIVATE“, „PROTECTED“). Gelesen wurden
Spiegelseiten (eduardocopat.github.io/abap-docs, Release 7.54), nicht die offizielle Seite. Ein SAP-System
stand für den Abgleich nicht zur Verfügung. Die Quelle je Fall steht in der Spalte „Quelle“.

| Akzeptanzfall | Ausgabe bzw. Fehler | Quelle |
|---|---|---|
| `m19_chain_two_calls` | `42` (Kette `o->get_inner( )->value( )`, auch als Anweisung ohne Ergebnis) | ABAP-Standard: Aufruf auf dem Rückgabewert (Stichwort „Method calls“). Ausgabeformat siehe Abschnitt 6 |
| `m19_chain_attribute` | `7` (Kette `o->mo_inner->value( )`) | ABAP-Standard: Attribut als Basis eines Aufrufs. Zuweisung `o->mo_inner = lo_in` ist Schreiben auf ein öffentliches Attribut |
| `m19_struct_component_read` | `40`, `3` | ABAP-Standard: Komponente über Objekt (Stichwort „Object component selector“), lesend |
| `m19_struct_component_write` | `5`, `50` | Schreiben `obj->struktur-komponente = wert` über dieselbe Regel. Belegt nur für Lesen; das Schreiben ist Vermutung, siehe Festlegung 3 |
| `m19_protected_in_subclass` | `5` | ABAP-Standard: PROTECTED-Attribut in Unterklasse über `me->` sichtbar (Stichwort „PROTECTED“) |
| `m19_error_protected_attribute_from_outside` | `Attribute 'mv_secret' is PROTECTED in class 'base' and not visible here` | ABAP-Standard: Zugriff von außen auf PROTECTED ist ein Syntaxfehler (Stichwort „PROTECTED“). Der Meldungstext ist Festlegung 4 |
| `m19_error_private_write` | `Attribute 'mv_secret' is PRIVATE in class 'base' and not visible here` | ABAP-Standard: PRIVATE nur in der Klasse selbst (Stichwort „PRIVATE“). Der Meldungstext ist Festlegung 4 |

**Festlegungen:**

1. **Sichtbarkeit vor FR-003**: Der Compiler prüfte die Sichtbarkeit weder bei `obj->attr` noch bei
   Methodenaufrufen. Mit FR-003 wird sie für Attribute beim Lesen und Schreiben geprüft, auch für
   Komponenten. Die Regel gilt für alle Zugriffe gleich. Methodenaufrufe werden weiterhin nicht geprüft (offen).
2. **PRIVATE** ist nur in der deklarierenden Klasse sichtbar. Friends sind nicht umgesetzt (belegt: Stichwort „Friends“).
3. **PROTECTED** ist in der deklarierenden Klasse und ihren Unterklassen sichtbar, und nur über eine Referenz,
   deren statischer Typ die zugreifende Klasse oder eine Unterklasse davon ist. Der Fall „Unterklasse greift über
   eine Referenz des Oberklassentyps auf PROTECTED zu“ ist in der Doku nicht eindeutig belegt. Die Festlegung ist
   bewusst streng: der Zugriff wird abgewiesen. Vor einer Änderung der Regel prüfen. Die Schreibrichtung der
   Komponente (`obj->struktur-komponente = wert`) ist nicht vollständig belegt, sie folgt der Regel für
   `obj->attr = wert`.
4. **Meldungen**: `Attribute '<name>' is <PROTECTED|PRIVATE> in class '<klasse>' and not visible here`. Der Text
   ist eine Projektfestlegung. Eine Anweisung ohne Klassenkontext (Programm, FORM) gilt als Zugriff von außen.
   Statische Methoden gelten als Klassenkontext ihrer Klasse.
5. **Initiale Referenz in der Kette**: Ein Zwischenwert ohne Objekt bricht mit dem Laufzeitfehler
   `object reference is not set (CX_SY_REF_IS_INITIAL)` ab (Exit-Code 1, kein Dump). Der Dump-Name ist belegt
   (Stichwort „Method calls“, Praxisbeleg). Ob der Fehler in ABAP behandelbar ist, ist widersprüchlich belegt
   (Doku 7.40 und 7.54). Der Compiler kennt keine Ausnahmebehandlung für diesen Fall.
6. **Attribut ohne Sichtbarkeitseintrag** (z. B. Interface-Attribute `intf~attr`, Attribute aus einer externen
   Oberklasse) gilt als öffentlich.

**Lücken (nicht umgesetzt):**

- Zuweisung an eine verkettete Stelle `a->b->c = wert` bleibt ein Übersetzungsfehler
  (`Assignment to chained attribute not supported yet`). Lesen über Ketten ist umgesetzt.
- Sichtbarkeit von Methodenaufrufen (`obj->privat( )`) wird nicht geprüft.
- Sichtbarkeit von Klassenattributen (`cls=>attr`) wird nicht geprüft.
- Unqualifizierter Zugriff einer Unterklasse auf ein PRIVATE-Attribut der Oberklasse (`attr` ohne `me->`) wird
  nicht abgewiesen. Der Zugriff über `me->` wird geprüft.

## 5d. Interface-Referenzen und Methodentabelle (FR-001, Stufe 1)

Umgesetzt: `TYPE REF TO <interface>` bei Attributen, Parametern, Rückgabewerten und lokalen Variablen;
`CREATE OBJECT <ref> TYPE <klasse>` mit Prüfung der Implementierung; Aufruf von Interface-Methoden über eine
Interface-Referenz über die Methodentabelle des Objekts; Zuweisung und Übergabe einer Klassenreferenz an eine
Interface-Referenz (Upcast). Nicht umgesetzt: CAST, Vererbung zwischen Interfaces als Zuweisung (Stufe 1),
statische Interface-Methoden über eine Referenz, Interface-Attribute über eine Referenz (`ref->attr`).
Die Factory (Stufe 2) ist ABAP-Code im Beispiel und steht nicht in diesem Abschnitt. Der Akzeptanzfall
`m20_iface_factory_return` zeigt sie als Compilerfall.

| Akzeptanzfall | Ausgabe bzw. Fehler | Quelle |
|---|---|---|
| `m20_iface_two_impls` | `add`, `x` | Zwei Klassen implementieren dasselbe Interface. Der Aufruf über die Referenz löst zur Laufzeit auf die Implementierung des Objekts auf. Der Parameter `iv` wird an die Implementierung übergeben. Belegt durch Doku-Auszug („Conversion Rules for References“, Upcast) |
| `m20_iface_mock_replaces_impl` | `mock`, `database` | Mock-Klasse ersetzt die echte Implementierung über den Konstruktor-Parameter `TYPE REF TO <interface>` (Upcast beim Aufruf). Zwei Service-Objekte mit unterschiedlichen Implementierungen |
| `m20_iface_attr_and_param` | `param ok`, `attr ok` | Interface-Referenz als Parameter (`IMPORTING`) und als Attribut, Rückgabe per `RETURNING ... TYPE REF TO`. Der Aufruf über das Attribut ist Aufruf über die Tabelle |
| `m20_iface_factory_return` | `mul`, `add` | Factory-Methode gibt `TYPE REF TO <interface>` zurück, die Implementierung wird im Rumpf per `CREATE OBJECT ro TYPE` gewählt |
| `m20_iface_inherited_table` | `base` | Unterklasse ohne eigene Implementierung erbt den Interface-Eintrag der Oberklasse (Festlegung 2). Zuweisung `lo = lc` ist Upcast über die geerbte Implementierung (Festlegung 3) |
| `m20_error_create_type_not_implemented` | `Class 'lcl_plain' does not implement interface 'lif_x'` | `CREATE OBJECT ... TYPE` mit einer Klasse, die das Interface nicht implementiert. Die Regel (Klasse muss implementieren) ist belegt (Auszug, „CREATE OBJECT“). Die Fehlerklasse (Syntax oder Laufzeit) ist nicht belegt; hier Übersetzungsfehler (Festlegung 4) |
| `m20_error_create_iface_without_type` | `an interface reference needs TYPE` | `CREATE OBJECT` ohne `TYPE` bei einer Interface-Referenz. Die Pflicht zu `TYPE` ist belegt (Auszug, „CREATE OBJECT“). Die Fehlerklasse ist nicht belegt (Festlegung 4) |

Unit-Tests: `lower::tests::interface_methods_are_qualified_and_sorted_with_sub_interfaces`,
`lower::tests::lowers_create_with_type_clause_and_arguments`, `codegen::iface::tests::implemented_closure_adds_sub_interfaces_once`.

**Festlegungen:**

1. **Methodentabelle**: Jedes Interface des Programms bekommt einen festen Offset: die Summe der Methodenzahlen
   der vorher definierten Interfaces. Die Methoden eines Interface (einschließlich der aus Unter-Interfaces
   übernommenen, qualifiziert `iface~methode`) sind nach dem qualifizierten Namen sortiert. Der Slot ist
   `Offset(Interface) + Index(Methode)`. Der Offset ist programmweit gleich, weil der Aufruf über eine
   Interface-Referenz den Offset zur Übersetzungszeit kennt, nicht den Klassentyp des Objekts. Eine Tabelle
   je Klasse hat Slots für alle Interfaces bis zum höchsten belegten Slot. Nicht belegte Slots sind null.
2. **Oberklasse (Regel)**: Die Tabelle einer Klasse beginnt als Kopie der Tabelle ihrer Oberklasse. Eigene
   Implementierungen von Interface-Methoden (`iface~methode`) überschreiben den Slot. Eine Unterklasse ohne
   eigene Implementierung erbt also den Eintrag. Diese Regel ist eine Projektfestlegung. Die Vererbung
   von Interface-Implementierungen ist in der Doku nicht vollständig belegt. Das Überschreiben über
   `METHODS iface~m REDEFINITION` in einer Unterklasse ist im Compiler verdrahtet, aber nicht durch einen
   Akzeptanzfall geprüft. Die Tabellenlogik überschreibt den Slot mit der eigenen Implementierung. Ob der Parser
   `METHODS iface~m REDEFINITION` in einer Unterklasse für Interface-Methoden annimmt, ist nicht geprüft.
   Die Doku-Auskunft (Spiegelseiten, nicht SAP-original) stützt das Überschreiben, die dynamische Auflösung
   über die Referenz ist Vermutung.
3. **Upcast**: Eine Klassenreferenz darf einer Interface-Referenz zugewiesen oder als Interface-Parameter
   übergeben werden, wenn die Klasse das Interface implementiert. Das gilt auch für geerbte Interfaces und
   für Interfaces, die das Interface über `INTERFACES` einbinden. Bei CHANGING muss der Typ gleich sein.
   Die Regel ist durch einen Doku-Auszug belegt („Conversion Rules for References“).
4. **Fehlerklasse**: Alle Verstöße gegen die Implementierungspflicht (Zuweisung, `CREATE OBJECT ... TYPE`,
   fehlendes `TYPE`) sind Übersetzungsfehler, weil die Klasse zur Übersetzungszeit bekannt ist. Ob ABAP
   dafür einen Syntaxfehler oder eine Laufzeitausnahme ausgibt, ist nicht belegt. Die Meldungstexte sind
   Projektfestlegung.
5. **Abstrakte Klasse**: `CREATE OBJECT` einer abstrakten Klasse ist ein Übersetzungsfehler
   (`... is abstract and cannot be instantiated`). Der Grund ist, dass Slots abstrakter Klassen nicht gefüllt
   sind. Die ABAP-Fehlerklasse ist nicht belegt (Festlegung 4).
6. **Objektkopf**: Ein Objekt wird mit 8 Byte Kopf vor dem Objektzeiger angelegt. Der Kopf enthält den Zeiger
   auf die Methodentabelle der Klasse. Der Objektzeiger zeigt auf die Attribute wie vorher. Eine Interface-
   Referenz ist derselbe Zeiger. Dies ist eine Umsetzungsfestlegung, nicht ABAP.
7. **Signatur**: Die Implementierung einer Interface-Methode muss Parameterzahl, Typ, CHANGING-Kennzeichen und
   Rückgabetyp der Interface-Methode haben. Sonst ist es ein Übersetzungsfehler (`does not match the signature
   of the interface method`). Parameternamen werden nicht geprüft. Der Aufruf über die Tabelle passt die
   Argumente nur über die Position an.
8. **Nicht getroffen**: Ein Aufruf über eine initiale Interface-Referenz verwendet die bestehende Prüfung
   (`object reference is not set`). Interface-zu-Interface-Zuweisung ist nur für das gleiche Interface
   zulässig. Zuweisung eines Oberinterface aus einem Unter-Interface ist ein Übersetzungsfehler.

**Lücken (nicht umgesetzt):**

- CAST (`?=`, `CAST`) und Zuweisung von Interface-Referenz an Klassenreferenz.
- Statische Interface-Methoden über eine Referenz (`ref->m( )` mit `CLASS-METHODS` im Interface): Fehler.
- Interface-Attribute über eine Referenz (`ref->attr`, Kettenschritt ohne Aufruf): Fehler.
- Überschreiben von Interface-Methoden in Unterklassen (`REDEFINITION`) ist ohne Akzeptanzfall.
- Keine Vererbung zwischen Interfaces als Zuweisung (Stufe 1).

## 5e. Zuweisung einer ganzen Zahl an ein Zeichenfeld (FR-004)

Die Zuweisung `TYPE i` → `TYPE c` ist keine Ausgabe mit `WRITE`. Sie folgt eigenen Regeln. Es gibt keinen
Übersetzungsfehler und keinen Laufzeitabbruch, auch bei Überlauf (Festlegung des Nutzers, 2026-11-28).

Quelle der Erwartungswerte: SAP-Testlauf S/4HANA 2025, Kernel 916, Angabe des Nutzers. Der Report steht in
`doc/feature-requests/sap-belegtests-fr004-fr005.md`, die Beobachtungen in `doc/feature-requests/FR-004-zahl-in-zeichenfeld.md`.
Eine Belegung in der Keyword-Dokumentation ist nicht gelesen und wird hier nicht behauptet.

Regel mit L = Feldlänge und d = Anzahl der Ziffern von |Wert| (0 hat eine Ziffer):
- positiv oder 0, d < L: Ziffern rechtsbündig in L−1 Stellen, letzte Stelle Leerzeichen.
- positiv, d = L: nur die Ziffern, keine Vorzeichenstelle.
- positiv, d > L: `*` vorne, danach die rechten L−1 Ziffern.
- negativ, d < L: Ziffern rechtsbündig in L−1 Stellen, letzte Stelle `-`.
- negativ, d ≥ L: `*` vorne, danach die rechten L−2 Ziffern, letzte Stelle `-`. Bei L = 1 bleibt nur `*`.

Erwartungswerte (in der Tabelle steht `_` für ein Leerzeichen, wie im SAP-Report). „Zeile“ heißt: die Zeile steht
wörtlich im Repo (FR-004, Abschnitt „Beispiele aus dem Lauf“). „Regel“ heißt: aus der Regel abgeleitet, eine
SAP-Zeile dazu liegt im Repo nicht vor.

| Fall | Wert | Feld | Erwartung | Beleg |
|---|---|---|---|---|
| T1 | 42 | c15 | `____________42_` (15 Zeichen) | Regel. Die Zeile in FR-004 hat 19 Zeichen, siehe Offenes |
| T1 | -42 | c15 | `____________42-` | Zeile |
| T2 | 42 | c10 | `_______42_` | Regel |
| T2 | -42 | c10 | `_______42-` | Regel |
| T3 | 42 | c9 | `______42_` | Regel |
| T3 | 42 | c5 | `__42_` | Regel |
| T4 | WRITE 42 | (WRITE) | `________42` (10 Zeichen) | Angabe in FR-004, Projektfestlegung Abschnitt 7, Punkt 1 |
| T4 | WRITE -42 | (WRITE) | `________42-` (11 Zeichen) | Angabe in FR-004, Projektfestlegung Abschnitt 7, Punkt 1 |
| T9 | 12345 | c5 | `12345` | Regel |
| T9 | -12345 | c5 | `*345-` | Zeile |
| T10 | 12345678 | c9 | `12345678_` | Zeile |
| T10 | 123456789 | c9 | `123456789` | Zeile |
| T10 | 123456789 | c10 | `123456789_` | Regel |
| T12 | 123456 | c5 | `*3456` | Zeile |
| T12 | -123456 | c5 | `*456-` | Zeile |
| T12 | 1234 | c5 | `1234_` | Zeile |
| T12 | 0 | c1 | `0` | Zeile |
| T12 | -5 | c1 | `*` | Zeile |
| T5 | 42 | n6 (`WRITE`) | `000042` | Zeile |
| T5 | n6 = 42 | c15 | `000042_________` | Zeile |
| T5 | -42 | n6 | `000042` | Regel |
| T5 | 1234567 | n6 | `234567` | Regel |
| T5 | 0 | n6 | `000000` | Regel |

Ziel `n` (T5): Regel für ganze Zahlen an `n`: Betrag rechtsbündig mit führenden Nullen, das Vorzeichen entfällt, zu
viele Stellen werden links abgeschnitten, ohne Fehler. Das gilt für jedes Schreibziel vom Typ `n` (Variable, Komponente,
Teilfeld eines `n`-Feldes, DDIC-Typ `NUMC`). Vorher wurde wie bei `c` umgewandelt (` 42 ` statt `0042`).

Akzeptanzfälle: `m21_t01_zahl_in_c15`, `m21_t02_zahl_in_c10`, `m21_t03_zahl_in_c9_und_c5`, `m21_t04_write_ganze_zahl`,
`m21_t05_zahl_in_n6`, `m21_t09_ueberlauf_c5`, `m21_t10_grenzen_c9_c10`, `m21_t12_randwerte_c5_c1`. Die Ausgabe enthält
keine `|`-Markierung des Reports.

Abgrenzung: `WRITE` bleibt unverändert (Abschnitt 6, `m1_write_int`). Eine Dezimalzahl (`TYPE p`) an ein
Zeichenfeld ist weiterhin ein Übersetzungsfehler, weil dafür keine Regel belegt ist.

Nicht umgesetzt und ohne Akzeptanzfall: T6 bis T8 und T11 (`MATNR` mit ALPHA-Konvertierung,
`CALL FUNCTION`). Dafür gibt es im Repo keine SAP-Ausgabe, und sie gehören zu FR-005.

Die Erwartungen T1 bis T12 (bei T5 die Zeilen mit „Zeile“) stimmen mit der SAP-Ausgabe überein (Datei `doc/feature-requests/sap-belegtests-fr004-fr005.md`).
Offen: Die Länge 0 (`TYPE c LENGTH 0`) liefert eine leere Ausgabe. Das ist
eine Annahme und nicht belegt.

## 5f. Konvertierungsroutine ALPHA bei der Ausgabe (FR-005, Stufe 1)

Eine Domäne im Data Dictionary kann eine Konvertierungsroutine haben (Element `CONVEXIT` in `DD01V`, abapGit-Datei
`*.doma.xml`; belegt durch den Serializer-Quelltext des abapGit-Standalone-Reports, Abschnitt `DD01V`). Der Compiler
liest den Namen aus dem Data Dictionary. Routinen aus dem ABAP-Quelltext gibt es nicht.

Umgesetzt ist nur `ALPHA`. Die Anwendung in Stufe 1: `WRITE` einer Variable, die mit `DATA ... TYPE <Datenelement>`
deklariert ist, wenn das Datenelement eine Domäne mit der Routine `ALPHA` hat. Andere Ausgaben bleiben unverändert.
Eingabe (Dynpro, Selektionsbild, Parameter) ist nicht angebunden, auch wenn `abap-rt` die Eingaberegel hat.

Regel (ALPHA-Ausgabe):
- Ist der Wert rein numerisch (nur Ziffern `0` bis `9`, nachfolgende Leerzeichen zählen nicht), werden die führenden
  Nullen entfernt. Das Ergebnis ist linksbündig und rechts mit Leerzeichen auf die Feldlänge aufgefüllt.
- Belegt: Der SAP-Testlauf T11 gibt für MATNR mit gespeicherten Nullen `42` aus (`doc/feature-requests/sap-belegtests-fr004-fr005.md`).
  Der Doku-Auszug zu ALPHA nennt die Regel „rein numerisch“ und linksbündiges Ergebnis (SAP-Keyword-Doku, Suchtreffer,
  nicht im Volltext geprüft).
- Festlegung, nicht belegt: Nicht-numerische Werte bleiben unverändert. Nur-Nullen ergibt `0`. Führende Leerzeichen
  machen den Wert nicht numerisch. Die Regel für Vorzeichen und Buchstaben ist nicht im Volltext geprüft.
- Festlegung: Ohne Routine (Domäne ohne `CONVEXIT` oder Datenelement mit direktem Typ) gibt es keine Umwandlung.

Eingabe-Regel (in `abap-rt`, noch nicht vom Codegen aufgerufen): rein numerische Werte werden links mit Nullen auf
die Feldlänge aufgefüllt, rechtsbündig (belegt durch T8 `CONVERSION_EXIT_ALPHA_INPUT('42')` in c18 mit Nullen, und
die Doku-Auszüge). Nicht-numerische Werte: Festlegung, linksbündig mit Leerzeichen.

Erwartungswerte (in der Tabelle steht `_` für ein Leerzeichen):

| Fall | Programm | Erwartung | Beleg |
|---|---|---|---|
| `m22_alpha_write_domain`: `lv_nr` (Datenelement mit Domäne ALPHA, 18 Zeichen) = `'0000000000000042'`, `WRITE / lv_nr.` | Feld wird als `42` plus 16 Leerzeichen ausgegeben | T11 (Wert `42`). Ausgabebreite = Feldlänge: Festlegung |
| `m22_write_without_domain`: `lv_plain` (Datenelement ohne Domäne, 18 Zeichen) = `'000000000000000042'`, `WRITE / lv_plain.` | `000000000000000042` | T11 (c18 mit Nullen bleibt) |
| `m22_write_without_domain`: `lv_nr` (Domäne ohne Routine) = `'0000000000000042'`, `WRITE / lv_nr.` | `0000000000000042` plus 2 Leerzeichen | Festlegung: keine Routine, keine Umwandlung |
| `m22_error_unknown_conversion_routine`: Domäne mit Routine `ZTKV_UNBEKANNT`, `DATA lv_nr TYPE ztkv_nr.` | Übersetzungsfehler `Conversion routine 'ZTKV_UNBEKANNT' of data element 'ztkv_nr' is not supported` | Festlegung: kein stiller Fallback |

Akzeptanzfälle: `m22_alpha_write_domain`, `m22_write_without_domain`, `m22_error_unknown_conversion_routine`. Die
DDIC-Daten dieser Fälle sind synthetisch (Namen `ZTKV_*`) und liegen im Unterverzeichnis `ddic/` des Falls. Sie stammen
nicht aus den SAP-Beispielexporten. Der Runner übergibt das Verzeichnis mit `abapc --ddic`.

Abgrenzung: Die Feldlänge der Ausgabe ist die Länge des Feldes, nicht die `OUTPUTLEN` aus der Domäne (Festlegung,
offen). Klassenattribute und Strukturkomponenten sind in Stufe 1 nicht erfasst (nur `DATA`-Anweisungen).

### 5f, Stufe 2: Klasse als Konvertierungsroutine (FR-005)

Nennt das `CONVEXIT` einer Domäne keine eingebaute Routine (`ALPHA`, `DATUM`), ist es der Name einer Klasse. Die Klasse
steht im Programm (lokale Klasse). Festlegung des Nutzers (2026-11-30). Die Klasse hat zwei statische Methoden:

- `CLASS-METHODS output IMPORTING iv_intern TYPE <Datenelement> RETURNING VALUE(rv_anzeige) TYPE c LENGTH n`
- `CLASS-METHODS input IMPORTING iv_anzeige TYPE c LENGTH n RETURNING VALUE(rv_intern) TYPE <Datenelement>`

`n` ist die Länge des Datenelements (nur `c` und `n`). Der Compiler prüft beim Übersetzen (Fehler mit Zeile und Name,
Präfix `Conversion routine '<Klasse>' of data element '<Element>' is not supported`):
- die Klasse existiert im Programm (sonst `no class <Klasse> in the program`);
- `output` und `input` fehlen nicht und sind statisch (`CLASS-METHODS`);
- die Typen passen zum Datenelement (exakt, nicht nur die Art: Eingabe- und Rückgabetyp `TYPE <Datenelement>`, Anzeige
  `c LENGTH n`).

Die Prüfung läuft nach dem Lowering, damit die Klasse auch weiter unten im Programm stehen darf.

Annahme (offen, nicht belegt): `TYPE c` ohne `LENGTH` in `RETURNING` wird abgelehnt. Der sap-specialist fand in der
Doku (Snippets, keine Systemquelle, die Destination war nicht erreichbar), dass der Rückgabewert vollständig typisiert
sein muss. Der genaue Meldungstext ist nicht belegt (Forum-Beleg: „The type of a returning parameter must be fully
specified“). Für `IMPORTING` ist generisches `c` ohne `LENGTH` dagegen erlaubt (belegt). Der Compiler kann generische
Längen nicht (`arg_ptr` verlangt gleiche Länge), daher `c LENGTH n`. `string` ist nicht vorgesehen (Nutzerentscheidung).

Anwendung:
- `WRITE` einer Variable mit dieser Routine ruft `output` und schreibt das Ergebnis (volle Länge `n`, Auffüllung mit
  Leerzeichen).
- Dynpro (PBO): Die Variable zeigt den Anzeigepuffer `__disp_<variable>` (Typ `c LENGTH n`). Ein synthetisches PBO-Modul
  setzt ihn aus `output` nach den Benutzermodulen des PBO. Der Wert geht dann an das Dynpro.
- Dynpro (PAI): Vor den Einträgen der Ablauflogik überträgt der Compiler das Feld in den Anzeigepuffer (Eintrag ohne
  Modul, `abap_rt_screen_pai_field` mit Nullzeiger). Ein synthetisches PAI-Modul setzt danach die Variable aus `input`,
  bevor Benutzermodule laufen.
- Ohne Klassenroutine bleibt alles wie bisher. `ALPHA` und `DATUM` sind unverändert eingebaut.

Nicht umgesetzt (Übersetzungsfehler bzw. offen):
- Tabellenkontrolle: Eine Spalte mit Klassenroutine ist ein Fehler (`... table control column ... is not supported yet`).
  Nicht durch Akzeptanzfall abgedeckt.
- Strukturkomponenten mit Klassenroutine: Nicht erfasst. Die Routine von Komponenten wird im Lowering nicht gelesen
  (wie in Stufe 1).
- Ungültige Eingabe, `OUTPUTLEN`, Klassenattribute: offen.
- Dynpro-Felder mit Klassenroutine müssen `c` oder `n` sein (sonst Fehler im Lowering).

Akzeptanzfälle (`ddic/` mit synthetischer Domäne `ZDO_GJAHR`, Datenelement `ZE_GJAHR` = `NUMC 4`, Klasse
`LCL_CONV_GJAHR`; die Methoden sind im Programm implementiert):

| Fall | Erwartung | Begründung |
|---|---|---|
| `m39_class_convexit_write`: `0042`, dann `0000` mit `WRITE / lv_jahr.` | `42  ` und `0   ` | Regel: führende Nullen weg, nur `0000` ergibt `0`, Auffüllung auf 4 |
| `m39_class_convexit_dynpro`: Dynpro mit `FIELD LV_JAHR`, Startwert `0000`, Eingabe `7` (ENTER), danach F3, `WRITE` | Anzeige `0`, dann `7`; Ausgabe `7   ` | Eingabe `7` wird links mit Nullen auf `0007` gebracht, Ausgabe zeigt `7` |
| `m39_error_class_missing`: `CONVEXIT` nennt `LCL_FEHLT`, kein Programm-Klasse | Übersetzungsfehler `no class LCL_FEHLT in the program` | Klasse fehlt |
| `m39_error_method_missing`: Klasse ohne `input` | `method 'input' is missing in class lcl_conv_gjahr` | Methode fehlt |
| `m39_error_method_not_static`: `METHODS output` statt `CLASS-METHODS` | `method 'output' must be static (CLASS-METHODS)` | nicht statisch |
| `m39_error_return_bare_c`: `RETURNING ... TYPE c` ohne `LENGTH` | `... RETURNING of c LENGTH 4` | Typ passt nicht zum Datenelement (siehe Annahme) |

Die Regel für die Ein- und Ausgabe steht in den Methoden der Fälle, nicht im Compiler. Die Fälle prüfen die Verdrahtung.
`expected.txt` ist aus der Regel hergeleitet. `expected_screen.txt` ist ein Lauf der Headless-Laufzeit, dessen Werte
(`0`, danach `7`) gegen die Regel geprüft wurden.

## 5g. Klassen und Interfaces aus dem Paket (FR-008, Stufe 1)

Umgesetzt: Globale Klassen (`CLAS`) und Interfaces (`INTF`) aus dem Paket werden als Definition gelesen, aus einem
ZIP-Export oder mit `--src <verzeichnis>` (abapGit-Dateien `<name>.clas.abap`, `<name>.intf.abap`; bei einer
einzelnen ABAP-Datei). Nur die Hauptdatei zählt; Rümpfe (IMPLEMENTATION) und `*.locals_def.abap` werden nicht gelesen.

- Ausgewählt werden nur die Definitionen, die das Programm über einen Namen erreicht, direkt oder über eine andere
  ausgewählte Definition. Sie stehen vor dem Programm, Oberklassen und Interfaces zuerst.
- Zyklische Verweise zwischen globalen Definitionen sind ein Fehler (`Cyclic reference ...`).
- Erlaubt: `TYPE zcl_x=>ty`, `zcl_x=>konstante`, `zcl_x=>statisches_attribut` (Wert wie deklariert, Anfangswert),
  `TYPE REF TO zcl_x`, `TYPE zif_x=>ty`, `INHERITING FROM zcl_x` (Attribute der Oberklasse), `CREATE OBJECT`
  einer Klasse ohne deklarierten Konstruktor und ohne Interface, Attributzugriff `ref->attr`.
- Stufe 1 (aufgehoben durch Stufe 2): Aufruf einer Methode und `CREATE OBJECT` mit Konstruktor waren Fehler.
- Die Definitionen der Systemklassen (`cl_`, `if_`, `cx_`, `trwbo_`) bleiben extern, wie in FR-010.
- Belegt durch: Akzeptanzfälle `m30_global_class_type`, `m30_global_class_constant`, `m30_global_class_ref_attr`,
  `m30_global_interface_type`, `m30_global_class_inherit`, `m30_global_class_static_attr` (Erwartung aus dem
  Standard: Typ, Konstante, Anfangswert 0 des Klassenattributs), Fehlerfälle `m30_error_global_class_missing`,
  `m30_error_global_method_call`, `m30_error_global_create_constructor`, `m30_error_global_cycle`,
  `m30_error_global_interface_missing`, `m30_error_unknown_superclass`. Unit-Tests in `project.rs`
  (`global_definition_tests`).
Mit FR-010 geändert: Ein unbekannter Kundenname in `INTERFACES` oder `INHERITING FROM` ist ein Übersetzungsfehler
(vorher still extern). Akzeptanzfälle: `m30_error_global_interface_missing`, `m30_error_unknown_superclass`.

### 5g, Stufe 2: Rümpfe globaler Klassen (FR-008)

Umgesetzt: Der Rumpf (`CLASS ... IMPLEMENTATION`) derselben Datei wird übersetzt. Das gilt für Instanz- und statische
Methoden, den Konstruktor und Interface-Methoden (`zif_x~meth`).

- Erlaubt: `zcl_x=>run( )`, `lv = zcl_x=>run( )`, `lo->run( )` über Klassen- oder Interface-Referenz,
  `CREATE OBJECT lo [TYPE zcl_x] [EXPORTING ...]` mit Konstruktor, `CLASS-DATA` lesen und schreiben
  (`zcl_x=>attr`). Im eigenen Rumpf ist ein statisches Attribut auch unqualifiziert sichtbar (gilt für lokale
  Klassen gleich; vorher `Field ... is not declared`).
- Reihenfolge: Erst die Definitionen aller Klassen und Interfaces (Kopf, Typen, Attribute, in Abhängigkeitsreihenfolge),
  danach die Rümpfe. Verweise aus Rümpfen verlangen keine Reihenfolge: gegenseitige Aufrufe zweier Klassen sind
  kein Zyklus. Zyklen über Typverweise zwischen Klassen: siehe Stufe 3 unten.
- Regel für nicht übersetzbare Methoden (Weg a): Ein Fehler in einem Rumpf betrifft nur diese Methode. Ebenso
  betrifft eine deklarierte Methode ohne Implementierung nur sich selbst. Der Fehler kommt erst, wenn ein Aufruf die
  Methode erreicht, an der Aufrufstelle, in englischer Meldung:
  `Method '<m>' of global class '<c>' is not supported: line <n>: <Grund>`. Ungenutzte Methoden erzeugen keinen Fehler.
  Eine Methode, die eine kaputte Methode aufruft, wird erst beim eigenen Aufruf abgewiesen.
- Aufruf über eine Interface-Referenz: Das Ziel ist zur Übersetzung unbekannt. Der Aufruf gilt deshalb als Benutzung
  aller Implementierungen dieser Methode. Ist eine davon nicht übersetzbar, weist der Aufruf ab.
- Fehler auf Klassenebene bleiben hart und brechen das Programm ab: Kopf, Deklarationen, Attribute, Anweisungen
  außerhalb von `METHOD` im Rumpf.
- Technik: Methoden globaler Klassen werden erzeugt, wenn ein Aufruf sie anfordert. Nicht angeforderte Methoden
  bekommen nur eine Funktion für die Methodentabelle. Sie ist nie erreichbar, weil jeder Interface-Aufruf die
  Implementierungen anfordert.
- Verhaltensänderung: `m30_error_global_method_call` und `m30_error_global_create_constructor` sind jetzt
  Erfolgsfälle (Erwartung `ok`, aus dem Standard: die Methode läuft).
- Akzeptanzfälle: `m33_global_static_call_value`, `m33_global_static_call_write`, `m33_global_instance_call`,
  `m33_global_create_constructor`, `m33_global_interface_ref`, `m33_global_static_attr`, `m33_global_mutual_calls`,
  `m33_global_unused_unsupported`, `m33_error_global_method_unsupported`, `m33_error_global_method_not_implemented`.
  Unit-Tests in `project.rs`: `implementation_of_the_same_file_is_attached_to_the_definition`,
  `method_bodies_that_call_each_other_are_no_cycle`.
- Nicht belegt: Ausgabebreite von `WRITE` für `TYPE i` (eine Quelle nennt 11 Zeichen, nicht am SAP-System geprüft).
  Die Tests vermeiden deshalb Zahlenausgaben und prüfen mit `IF`.

### 5g, Stufe 3: Zyklen über Typverweise (FR-008)

Umgesetzt: Globale Klassen und Interfaces dürfen sich über Typverweise gegenseitig nennen.

- Erlaubt (Verweis ohne Wertabhängigkeit): `TYPE REF TO zcl_x` und `TYPE REF TO zif_x`, auch in Attributen, Parametern,
  Typen und Methodensignaturen. Beispiel: `zcl_a` hat `DATA mo TYPE REF TO zcl_b`, `zcl_b` hat `DATA ma TYPE REF TO zcl_a`.
- Ablauf: Zuerst bekommen alle globalen Klassen und Interfaces ihren Index (`lower::Lowerer::reserve_global_slots`),
  danach wird Kopf, Typ, Attribut und Signatur je Definition eingetragen. Die Reihenfolge der Indizes ist die
  Abhängigkeitsreihenfolge der Wertverweise (`project::referenced_definitions`), damit Oberklassen kleinere Indizes
  haben als Unterklassen.
- Wertabhängigkeit (`zcl_x=>typ`, `zcl_x=>konstante`, `TYPE zcl_x` ohne REF, `INHERITING FROM`, `INTERFACES`) braucht
  die fertige Definition. Ein Zyklus über solche Verweise bleibt ein Fehler (`Cyclic reference between global
  definitions involving '<name>' ...`). Das betrifft:
  - Vererbungszyklus (A erbt von B, B von A): Fehler.
  - Selbstvererbung (`INHERITING FROM` der eigenen Klasse): Fehler (`cannot inherit from itself`).
  - Interface-Zyklus über `INTERFACES` (zif_a enthält zif_b, zif_b enthält zif_a): Fehler.
  - Strukturzyklus über Wertkomponenten (`b TYPE zcl_b=>ty_t` und `a TYPE zcl_a=>ty_s` in Strukturen): Fehler. Die
    Größe der Struktur wäre nicht bestimmbar.
- Ein Verweis, der nicht über `REF TO` läuft, bleibt also ein Zyklus, wenn er die Größe einer Struktur bestimmt.
- Selbstbezug ohne `REF TO` (B-8): Eine Klasse nennt sich in ihrer eigenen Definition nicht als Wert. `TYPE zcl_x`
  (ohne `REF TO`) in `zcl_x` ist ein Übersetzungsfehler mit Zeilenangabe, englische Meldung:
  `Class 'zcl_x' cannot contain itself by value`. Gilt für Attribute, Parameter, RETURNING, TYPES und
  Strukturkomponenten, bei globalen und lokalen Klassen. Die Prüfung sitzt in `ty_of` (`lower/decl.rs`,
  `reject_value_self`), nicht in der Zyklusprüfung `project::referenced_definitions`. Grund: Dort wirkt nur die
  Wortliste der Definition, und sie kann `zcl_x=>typ` nicht von `TYPE zcl_x` unterscheiden. Die Zyklusprüfung
  ignoriert Selbstkanten weiter, und die Meldung `Cyclic reference` passt nicht zu einem Fehler an einer einzigen
  Definition.
  - Nicht betroffen: `TYPE REF TO zcl_x` (gültig, Stufe 3) und `TYPE zcl_x=>typ`. Ein eigener TYPES-Eintrag wird
    an seiner Deklaration geprüft. Eine Struktur mit `REF TO`-Komponenten ist gültig. Eine Struktur mit
    `a TYPE zcl_x` als Komponente ist ungültig, denn die Prüfung läuft über `field`.
  - Belegt: Akzeptanzfälle `m35_error_self_by_value` (Fehler) und `m35_global_self_ref_ok` (Erfolg), Unit-Tests
    `lower::tests::self_*`. Der Standard ist nur über eine Drittquelle belegt (OO615: „References must be declared
    using 'TYPE REF TO'“, Ausschnitt, nicht im System geprüft). Der Wortlaut unserer Meldung ist eine eigene Formulierung.
  - Offen: Ein Klassenname ohne `REF TO` als Typ einer anderen Klasse (`TYPE zcl_other`) wird weiter still als
    Referenz übersetzt. Die Regel gilt nach dem Standard vermutlich auch dort (OO615). Das ist nicht Teil von B-8.
- Belegt durch die Akzeptanzfälle `m34_global_ref_cycle` (Attribut und Parameter, Ausgabe über Attribut),
  `m34_global_interface_ref_cycle` (Interface-Typ mit Verweis auf die implementierende Klasse),
  `m34_error_global_struct_cycle`, `m34_error_global_inherit_cycle`, `m34_error_global_self_inherit`,
  `m34_error_global_interface_cycle`. Unit-Tests in `project.rs`: `selection_allows_a_cycle_through_ref_to`,
  `selection_reports_a_cycle_between_value_references`, `selection_reports_an_inheritance_cycle`,
  `selection_reports_a_cycle_through_interface_and_value_type`.
- Erwartungsänderung: `m30_error_global_cycle` (zwei `TYPE REF TO` aufeinander) ist jetzt ein Erfolgsfall, Erwartung
  `ok`. Der Verzeichnisname behält das Präfix `error_` (wie bei Stufe 2).
- Belegt ist das Verhalten nur über Schlüsselwortdoku-Spiegel (siehe FR-008, Stufe 3). Ein SAP-System war nicht
  erreichbar. Die Erwartungen der m34-Fälle sind Annahmen, nicht am System geprüft.

## 5h. Mehrere Quellen für Typen, DDIC und Klassen (FR-009, Stufe 1)

Umgesetzt: `abapc` nimmt die Option `--source <zip-oder-verzeichnis>` mehrfach an. Jede Quelle liefert DDIC-Dateien
(TABL, DTEL, DOMA, TTYP) und globale Definitionen (CLAS, INTF), wie in 5g beschrieben. Bei ZIP-Eingabe ist der Export
die erste Quelle. `--ddic` und `--src` bleiben unverändert.

- Ein Name, der in zwei Quellen steht, ist ein Übersetzungsfehler. Die Meldung nennt beide Fundstellen
  (`DDIC file '<datei>' is defined in two sources: ...`, `Global object '<name>' is defined in two sources: ...`).
  Bei DDIC ist der Schlüssel der Dateiname (gleiche Art und gleicher Name), bei Klassen der Objektname.
- Innerhalb einer Quelle bleibt die bisherige Regel: globale Dubletten sind ein Fehler, DDIC-Dubletten werden still
  überschrieben.
- Die Festlegung zum Namensraum (gleicher Name, verschiedene DDIC-Arten, ist kein Fehler) ist Annahme und nicht gegen
  die SAP-Doku belegt.
- Belegt durch die Akzeptanzfälle `m31_source_second_dir_ddic`, `m31_source_second_dir_class`,
  `m31_error_source_duplicate_ddic`, `m31_error_source_duplicate_class`. Die Quellen liegen im Unterverzeichnis
  `sources/` des Falls, je Unterverzeichnis eine Quelle. Unit-Tests in `project.rs` (`source_merge_tests`), auch für
  ZIP-Quellen, weil der Runner kein ZIP kennt.
- Offen (Stufe 2): Bibliotheks-JSON als Quelle für Signaturen, siehe FR-009.

## 5i. Zeichenwert an eine flache Struktur (B-5)

Eine flache Struktur (alle Komponenten zeichenartig: `c`, `d` oder eine verschachtelte flache Struktur) ist
zeichenartig. Ein Zeichenwert wird linksbündig auf ihre volle Länge gebracht (gekürzt bzw. mit Leerzeichen
aufgefüllt) und danach von links nach rechts auf die Komponenten verteilt. Vorher wurde der Wert ohne Meldung
verworfen.

Belegt nur über Ausschnitte aus Suchtreffern der Keyword-Doku (Volltext nicht gelesen): Flache Strukturen zählen
als Typ `c` mit der Länge der Struktur, und Zeichenwerte werden linksbündig übertragen.

Annahme, nicht gegen SAP-Doku belegt: Die Einordnung einer `d`-Komponente als zeichenartig für die flache
Struktur. Die Verteilung auf `d` folgt der Zuweisung an `d` (FR-011).

Projektfestlegung (Übersetzungsfehler statt stillem Verwerfen):
- Komponente, die nicht zeichenartig ist (z. B. `i`, `string`, Tabelle): `Character value can only be assigned to a flat structure of character fields (not supported yet)`.
- `string`-Quelle an eine Struktur: `String cannot be assigned to a structure (not supported yet)`. Das Verhalten ist nicht belegt.

| Akzeptanzfall | Ausgabe bzw. Fehler | Quelle |
|---|---|---|
| `m32_char_to_flat_struct` | `a ok`, `b ok`, `short a`, `short b empty`, `k ok`, `date ok` | ABAP-Standard (Verteilung von links, Kürzen und Auffüllen). `d`-Komponente: Annahme, siehe oben |
| `m32_error_char_to_struct` | `Character value can only be assigned to a flat structure of character fields (not supported yet)` | Projektfestlegung für eine Struktur mit `i`-Komponente. Die Fehlerart der SAP-Regel ist nicht belegt |
| `m32_error_string_to_struct` | `String cannot be assigned to a structure (not supported yet)` | Projektfestlegung, Verhalten nicht belegt |

## 5j. Ausnahmen über Aufrufebenen (B-10)

Eine Ausnahme, die in einer FORM oder Methode ausgelöst wird (`RAISE EXCEPTION`, auch in einer aufgerufenen
Routine), beendet die Anweisung und den Rumpf an jeder Ebene, bis ein passendes `CATCH` sie fängt. Die Anweisungen
danach laufen nicht. Ein `CATCH`, das nicht passt, reicht die Ausnahme an den Aufrufer weiter. Eine Ausnahme ohne
Behandlung im Hauptprogramm oder in einem MODULE ist ein Laufzeitfehler mit Programmabbruch (Exit-Code 1).

Belegt über die Keyword-Doku (Ausschnitte, Volltext nicht gelesen): Unbehandelte Ausnahmen werden an den Aufrufer
weitergereicht, bis ein `CATCH` sie fängt oder ein Laufzeitfehler entsteht (abenexceptions_procedures,
abapraise_exception_class). Nicht belegt: Dass die Anweisungen nach dem Aufruf nicht laufen, folgt aus dem Abbruch;
der Wortlaut ist nicht geprüft.

Annahme, nicht belegt: Der Dump-Name `UNCAUGHT_EXCEPTION` stammt aus einer Community-Quelle, nicht aus der Doku
und nicht aus ST22. Die Meldung `Runtime error: uncaught exception (UNCAUGHT_EXCEPTION)` ist eine Projektfestlegung
für den Abbruch (Laufzeitfunktion `abap_rt_exception_unhandled`). Sie enthält nicht den Klassennamen.

| Akzeptanzfall | Ausgabe bzw. Fehler | Quelle |
|---|---|---|
| `m36_exception_two_levels` | `in B`, `caught in A`, `end` (Rest von B und die Anweisung nach dem TRY werden nicht ausgeführt) | Keyword-Doku (Propagation); Abbruch der Anweisungen nach dem Aufruf: Folgerung |
| `m36_exception_no_match_passes_up` | `caught in A` (das nicht passende CATCH in B fängt nicht, B wird verlassen) | Keyword-Doku (Propagation über nicht passendes CATCH) |
| `m36_error_exception_unhandled_method` | `before` auf stdout, Laufzeitfehler mit Exit 1 | Laufzeitfehler belegt; Dump-Name und Meldungswortlaut Projektfestlegung |

## 5k. DEC im Dynpro (B-9)

Ein Feld mit DEC-Typ (`p`) hat im Speicher die Bytezahl aus dem Typ (`INTLEN` oder `LENG / 2 + 1`). Die ABI
`abap_rt_screen_field` erhält die Länge in Bytes (`abap-rt/src/screen/abi.rs`, Kommentar zu `length`). Der Compiler
übergab vorher 2 × Bytes − 1 (Ziffern), wodurch die Laufzeit über das Feld hinaus las und mit
`invalid packed number` abbrach. Die Anzeige folgt Abschnitt 4.7 der Dynpro-Spezifikation: rechtsbündig mit
Nachkommastellen, Dezimaltrenner `.`.

| Akzeptanzfall | Ausgabe bzw. Anzeige | Quelle |
|---|---|---|
| `m36_dynpro_dec_field` | `haben ok`, `soll null`; Anzeige `0.00` (OUTPUT) und `12.00` (INPUT, per ENTER zurückgelesen), rechtsbündig | Dynpro-Spezifikation 4.7 (Anzeige); ABAP-Standard für die Zuweisung und den Vergleich mit Ganzzahl |

Befund 3 (Überschreiben im rechtsbündigen numerischen Feld): Vorher blieben Restzeichen des alten Wertes stehen
(`i` mit `-1234` über `12340` ergab `-123412340`), und ein `.` aus dem alten Wert blockierte die Eingabe im
DEC-Feld. Behoben in der Laufzeit (`abap-rt/src/screen/input.rs`): Ein `i`- oder `p`-Feld, das per Tab, `FIELD`
oder beim ersten Tastendruck betreten wird, ist markiert; das erste Zeichen ersetzt den Inhalt.

| Akzeptanzfall | Anzeige | Quelle |
|---|---|---|
| `m36_dynpro_numeric_overwrite` | nach ENTER `      1234-` (i, Vorzeichen hinten) und `123.45` (DEC), rechtsbündig; danach `7` und `1.00`; Ausgabe `int 7`, `dec 1` | Dynpro-Spezifikation 4.7 (Anzeige, Vorzeichen hinten bei `i`); Zuweisung und Vergleich mit Ganzzahl nach ABAP-Standard |

Annahme, nicht belegt: Die Markierung beim Betreten eines numerischen Feldes ist eine Projektfestlegung. Die
SAP-Standardregel für numerische Felder ist nicht belegt; das Markieren beim Tab-Eintritt ist in SAP GUI eine
optionale Einstellung (Quelle: SAP-Hilfe 4.6C, Cursor-Optionen). Zeichenfelder (`c`) sind nicht geändert und
überschreiben weiterhin ab dem Cursor.

## 5l. Tabellenkontrolle im Dynpro (FR-017, Stufe A)

Die Erwartungswerte der Akzeptanzfälle `m37_*` sind Projektvorgaben aus FR-017, nicht gegen das SAP-System geprüft
(`sap-adt` war nicht erreichbar). Die Laufzeit und die Prüfung folgen `doc/dynpro-spezifikation.md`, Abschnitt 12d.

ABAP-Seite: `CONTROLS tc TYPE TABLEVIEW USING SCREEN n.` legt die Steuerstruktur an (`top_line`, `current_line`,
`lines`, `left_col`, alle `i`). In der Ablauflogik gilt `LOOP AT tab INTO wa WITH CONTROL tc` in PBO und `LOOP AT tab`
in PAI. `SY-LOOPC` und `SY-STEPL` sind Systemfelder. Eine Zuweisung an `tc-current_line` ist ein Übersetzungsfehler.

Projektfestlegungen (nicht SAP-belegt):

| Thema | Festlegung |
|---|---|
| Blättern | Pfeil auf oder ab am Rand der Datenzeilen blättert um eine Zeile, der Cursor bleibt auf dem Rand. Bild auf und ab um `SY-LOOPC`. `TOP_LINE` bleibt zwischen 1 und `LINES - ROWS + 1`. |
| Ungesicherte Eingaben | Beim Blättern werden die Zellen aus der Tabelle neu angezeigt. Eingaben, die nicht im PAI angekommen sind, gehen verloren. |
| Tab | Nächste Eingabespalte; nach der letzten Spalte die erste Spalte der nächsten Zeile. Zellen ohne Tabelleneintrag werden übersprungen. |
| Leere Zeilen | Kein PBO-Modul, keine Übertragung, keine Prüfung. |
| Tabelle | Die Eingabe kommt je Zeile in den Arbeitsbereich der PBO-Schleife. Die Tabelle ändert sich nur durch `MODIFY`, und das ist im Compiler für interne Tabellen nicht umgesetzt. |

| Akzeptanzfall | Ergebnis | Quelle |
|---|---|---|
| `m37_tc_basic` | Gitterabzug: zwei gefüllte und zwei leere Zeilen, Kopfzeile, Taste `[ Sichern ]`; Ausgabe `1`, `2` (`TOP_LINE`, `LINES`) | FR-017 (Ausgabe, leere Zeilen, Gitterabzug) |
| `m37_tc_scroll` | Sechs Zeilen bei `ROWS 3`: Pfeil ab am Rand (zwei Schritte, dann Scroll), Bild ab, Pfeil auf am Rand, Bild auf; Ausgabe `SY-LOOPC` = 3, `TOP_LINE` 1, `LINES` 6 | FR-017 (Blättern, `SY-LOOPC`); Schrittfolge und Rand-Festlegung Projekt |
| `m37_tc_input` | Eingabe `XYZ` in Zeile 2 steht im Gitter; nach ENTER kommt die Zeile mit `XYZ02` in der PAI-Schleife an (Ausgabe `1`) | FR-017 (Eingabe je Zeile); Zurückschreiben nicht geprüft |

Übersetzungsfehler (`expected_error.txt`, Teil der Meldung): `m37_error_tc_no_pai_loop` (fehlende PAI-Schleife),
`m37_error_tc_no_pbo_loop`, `m37_error_tc_with_control_in_pai`, `m37_error_tc_foreign_workarea` (fremde Workarea),
`m37_error_tc_width_too_small`, `m37_error_tc_missing_width`, `m37_error_tc_string_column`,
`m37_error_tc_second_tablecontrol` und `m37_error_tc_second_controls` (zweite Tabellenkontrolle),
`m37_error_tc_field_in_loop` (`FIELD` in der Schleife nicht unterstützt), `m37_error_tc_current_line_write`.

## 5m. Funktionsbausteine (FR-021, Stufe 1)

ABAP-Seite: `FUNCTION name IMPORTING ... EXPORTING ... CHANGING ... EXCEPTIONS ... .` bis `ENDFUNCTION.` definiert
einen Baustein. `CALL FUNCTION 'NAME' EXPORTING ... IMPORTING ... CHANGING ... EXCEPTIONS fehler = n ...` ruft ihn auf.
`RAISE fehler` im Baustein beendet den Aufruf und setzt `SY-SUBRC` auf die Nummer aus der EXCEPTIONS-Liste.

Belegt durch die SAP-Keyword-Doku zu `CALL FUNCTION` (Parameter, EXCEPTIONS), Stand Abruf 2026-12-01:

- Die Rückgabenummer muss bei jeder Ausnahme explizit als `exc = n` angegeben werden. Die Kurzform ohne Nummer ist
  veraltet.
- Bei Erfolg setzt der Aufruf `SY-SUBRC` auf 0.
- Eine per `RAISE` ausgelöste Ausnahme ohne Rückgabewert beendet das Programm mit einem Laufzeitfehler.
- `OTHERS = n` steht am Ende der Liste und fängt alle nicht genannten Ausnahmen.
- Nicht optionale Eingabeparameter müssen mit `EXPORTING` übergeben werden, nicht optionale Ein- und
  Ausgabeparameter mit `CHANGING`.
- Nicht belegt: ob `EXPORTING`-Parameter im Baustein mit dem Initialwert beginnen. Die Doku-Seite sagt nur, dass
  ein Ausgabeparameter bei fehlerhaftem Ende nicht zurückkopiert wird.

Projektfestlegungen und Abweichungen:

| Thema | Festlegung |
|---|---|
| Ort der Bausteine | Nur in Funktionsgruppen (`*.fugr.*.abap`) eines ZIP-Exports oder eines Quellverzeichnisses (`--src`). Ein `FUNCTION` im Hauptprogramm ist ein Übersetzungsfehler (Abschnitt 5n). `--source` liefert keine Bausteine. |
| Sichtbarkeit | Ein Baustein sieht die Daten seiner Gruppe (TOP-Include, Abschnitt 5n) und die Programmdaten wie eine FORM. Nach ABAP sieht er nur seine Parameter und die Daten seiner Gruppe. Abweichung: die Programmdaten bleiben sichtbar. |
| Name | Ohne Unterschied zwischen Groß- und Kleinschreibung. Ein unbekannter Name ist ein Übersetzungsfehler `Function module '...' is not defined in the sources`, auch wenn der Aufruf vor dem Baustein steht. |
| Ausnahmenummer | Die Nummer aus dem Aufruf (`exc = n`) steht in `SY-SUBRC`. Abweichung von FR-021, Festlegung 4 (Listenposition): der Standard hat Vorrang, die Listenposition trifft nur zu, wenn sie gleich der Nummer ist. |
| Ausnahme nicht in der Liste | Laufzeitfehler `Runtime error: exception '...' raised by function module '...' is not handled`, Exit-Code 1. Ohne `OTHERS` gilt das auch dann, wenn die Liste fehlt. |
| Unbekannte Ausnahme im Baustein | Übersetzungsfehler (`Exception '...' is not declared in the EXCEPTIONS of function module '...'`). |
| Pflichtparameter | Ein nicht übergebener Parameter ohne `OPTIONAL` ist ein Übersetzungsfehler. Ausnahme: EXPORTING-Parameter sind immer optional (FR-027, Festlegung 1, Abschnitt 5p). |
| `OPTIONAL` | Ein nicht übergebener optionaler Parameter erhält den Initialwert, wie bei Methoden. Gilt für IMPORTING und CHANGING (FR-027, Abschnitt 5p). Ein nicht übergebener CHANGING-Parameter wird nicht zurückgeschrieben. |
| `DEFAULT` | Umgesetzt für Literale bei `IMPORTING` mit `OPTIONAL`, in der Altform und in der XML (FR-029, Abschnitt 5u). Konstanten und Namen sind Übersetzungsfehler. |
| Schreibschutz | Eine Zuweisung an einen `IMPORTING`-Parameter ist ein Übersetzungsfehler, wie bei Methoden (Abschnitt 7, Punkt 9). |
| Aktualparameter | `IMPORTING`- und `CHANGING`-Aktualparameter müssen Variablen sein. Typprüfung wie bei Methoden. |
| Ausgabe bei Ausnahme | Behoben für Bausteine mit `VALUE(x)` in der Altform (FR-028, Abschnitt 5s): Ein Ausgabeparameter mit `VALUE` wird bei `RAISE` nicht zurückkopiert. Ohne `VALUE` bleibt die Übergabe per Referenz, der Wert ist beim Aufrufer sichtbar. Seit FR-028 Stufe 2 (Abschnitt 5t) auch für Bausteine, deren Schnittstelle `VALUE(x)` im Kommentarblock trägt; ohne Angabe bleibt die Referenz (P1). |
| `RAISE` außerhalb eines Bausteins | Unverändert: Exit-Code 78 (`abap_rt_external_call`). Die Klassenform `RAISE EXCEPTION` ist davon getrennt. |

Akzeptanzfälle: `m40_function_basic` (Import, Export, Groß-/Kleinschreibung), `m40_function_exceptions` (Nummern aus
dem Aufruf, `OTHERS`, `SY-SUBRC` bei `RAISE`), `m40_function_changing` (Struktur und Skalar als `CHANGING`),
`m40_function_error_unhandled` (Laufzeitfehler ohne Zuordnung, `expected_runtime_error.txt`),
`m40_error_unknown_function` und `m40_error_wrong_parameter` (Übersetzungsfehler). Die Erwartungswerte sind
Projektvorgaben, nicht gegen das SAP-System geprüft (`sap-adt` war nicht erreichbar). Seit FR-024 liegen die
Bausteine dieser Fälle im Verzeichnis `src/` (Funktionsgruppe `zfg`), weil ein `FUNCTION` im Hauptprogramm ein
Übersetzungsfehler ist (Abschnitt 5n).

Nicht umgesetzt: Stufe 3 (mehrere Gruppen als Quelle), `DESTINATION` (FR-023). `TABLES` ist seit Stufe 2 umgesetzt (Abschnitt 5r).
Nicht umgesetzt weiter:
`STARTING NEW TASK`, `PERFORMING`, `CALLING`, `IN BACKGROUND TASK`, Update-Bausteine, `RAISING` mit
Ausnahmeklassen. Jede dieser Formen ergibt einen Übersetzungsfehler.

## 5n. Funktionsgruppe mit TOP-Include (FR-024, Stufe 1)

ABAP-Seite: Eine Funktionsgruppe hat ein TOP-Include (`L<gruppe>TOP`) mit gruppenweiten Daten. Alle Bausteine der
Gruppe sehen diese Daten unqualifiziert. Die Werte bleiben über die Programmlaufzeit erhalten. Bausteinnamen sind
systemweit eindeutig.

Nicht belegt: Die Sichtbarkeit und die Lebensdauer sind nicht gegen die Keyword-Doku oder ein SAP-System geprüft
(`sap-adt` war nicht erreichbar). Grundlage ist FR-024, Festlegungen 1 und 2 (vom Nutzer bestätigt).

Umsetzung: Die Gruppe ist intern eine Klasse ohne Methoden und ohne Instanzen. Ihre Attribute sind statische Attribute
wie `CLASS-DATA` (`klasse=>attr`), die Werte liegen für die gesamte Programmlaufzeit im Speicher.

Projektfestlegungen und Abweichungen:

| Thema | Festlegung |
|---|---|
| Zugehörigkeit | Die Gruppe ist das abapGit-Objekt der Datei `<gruppe>.fugr.<include>.abap` (ZIP und `--src`). Eine `FUNCTION-POOL <gruppe>.`-Anweisung in einer Datei der Gruppe muss denselben Namen nennen, sonst Fehler beim Laden. |
| TOP-Include | Datei `<gruppe>.fugr.l<gruppe>top.abap`. Ein zweites TOP-Include derselben Gruppe ist ein Fehler. Die übrigen Includes liefern nur ihre `FUNCTION`-Blöcke. Andere Anweisungen dort (z. B. `FORM`, `DATA` außerhalb des TOP-Includes) werden nicht übernommen. |
| Reihenfolge | Das TOP-Include wird vor den Bausteinköpfen übersetzt, unabhängig von der Reihenfolge der Dateien im Export. |
| Zulässige Anweisungen im TOP-Include | `DATA`, `TYPES`, `CONSTANTS` und die Zeile `FUNCTION-POOL <gruppe>.` (FR-026), auch mit `MESSAGE-ID <x>` (FR-027, Abschnitt 5p: die Angabe wird ignoriert). Andere Anweisungen sind Übersetzungsfehler, ebenso `DATA BEGIN OF` (nicht umgesetzt). |
| `VALUE` in `DATA` | Zulässig (FR-027, Abschnitt 5p). Der Startwert wird beim Start des Programms gesetzt. Ohne `VALUE` ist der Startwert der Initialwert des Typs (FR-020). Die frühere Abweichung (Übersetzungsfehler im TOP-Include, stille Auslassung im Hauptprogramm) ist behoben. |
| Attribute | Statisch, wie `klasse=>attr`, unter dem internen Namen `fugr:<gruppe>`. Der Name ist im Quelltext nicht ansprechbar; `zfg=>attr` ist ein Fehler. Startwert: Initialwert des Typs. |
| Sichtbarkeit im Baustein | Unqualifizierter Zugriff auf alle Attribute der eigenen Gruppe. Parameter und lokale Daten verdecken sie. |
| Sichtbarkeit im Hauptprogramm | Keine. Ein Zugriff ist ein Übersetzungsfehler (`Field 'x' is not declared`, Akzeptanzfall `m43_error_top_not_visible_in_program`). Zugriff auf fremde Gruppen: Stufe 2, nicht umgesetzt. |
| Typen und Konstanten des TOP-Includes | Gelten innerhalb der Gruppe, qualifiziert wie die Typen einer Klasse. Typen und Konstanten des Hauptprogramms bleiben in den Bausteinen sichtbar (bestehende Abweichung aus FR-021). |
| Bausteinnamen | Systemweit eindeutig. Ein doppelter Name über Gruppen hinweg ist ein Übersetzungsfehler: `Function module '...' is already defined in function group '...', again in '...'`. |
| Baustein ohne Gruppe | Übersetzungsfehler: `Function module '...' is not in a function group; FUNCTION is only allowed in a function group (*.fugr.*)`. Das gilt auch für ein Hauptprogramm mit `FUNCTION`. |
| Gruppe mit Fehler | Ein Fehler im TOP-Include lässt die Bausteine dieser Gruppe ungeprüft. Es gibt keinen Folgefehler je Baustein. |
| Quellverzeichnis | `--src` liefert zusätzlich die Funktionsgruppen des Verzeichnisses. `--source` liefert keine Bausteine. |

Akzeptanzfälle: `m43_fugr_top_shared` (zwei Bausteine teilen ein Attribut; der Wert bleibt zwischen den Aufrufen
erhalten), `m43_fugr_top_initial` (Startwerte aus dem Typ), `m43_error_duplicate_function_name` (Doppelung über zwei
Gruppen), `m43_error_function_without_group` (Baustein ohne Gruppe), `m43_error_top_not_visible_in_program`
(Attribut der Gruppe im Hauptprogramm). Unit-Tests: `abap-compiler/src/lower/function.rs` (Gruppe, TOP-Include,
`VALUE`, `FORM`, Doppelung), `abap-compiler/src/project.rs` (Modul `function_group_tests`: Zuordnung der Dateien,
`FUNCTION-POOL`, zweites TOP-Include, Namensraum, Quellverzeichnis). Der ZIP-Pfad wurde von Hand mit einem selbst
gebauten Export geprüft (Programm, `zfg.fugr.saplzfg`, `zfg.fugr.lzfgtop`, `zfg.fugr.zfg_fm`): Ausgabe
`zip zwei ok`, der Wert des TOP-Attributs bleibt über zwei Aufrufe erhalten. Kein Akzeptanzfall für den ZIP-Pfad,
weil die Akzeptanzläufe einzelne Dateien übersetzen.

Nicht umgesetzt: Zugriff auf Attribute fremder Gruppen (Stufe 2), `DATA BEGIN OF` im TOP-Include,
Dynamischer Aufruf von Bausteinen aus dem SAP-System (FR-023). (`VALUE` im TOP-Include ist seit FR-027 umgesetzt. Der
dynamische Aufruf von Bausteinen des Programms ist seit FR-025 umgesetzt, Abschnitt 5q. `TABLES` ist seit FR-021 Stufe 2
umgesetzt, Abschnitt 5r.)

---

## 5o. Schnittstelle aus der FUGR-XML (FR-026, Stufe 1)

ABAP-Seite: In einem abapGit-Export steht die Schnittstelle eines Bausteins in der Gruppen-Datei `<gruppe>.fugr.xml`
(Abschnitt `FUNCTIONS`). Die Bausteindatei `<gruppe>.fugr.<baustein>.abap` hat dann nur die Zeile `FUNCTION name .` und
den Rumpf.

Nicht belegt: Die Zuordnung der XML-Elemente (`IMPORT/RSIMP`, `EXPORT/RSEXP`, `CHANGING/RSCHA`, `TABLES/RSTBL`,
`EXCEPTION/RSEXC`) folgt dem Format, das `fugrgen` schreibt, und dem abapGit-Format. Kein SAP-System geprüft (`sap-adt`
war nicht erreichbar). Grundlage ist FR-026, Festlegungen 1 bis 7 (vom Nutzer bestätigt bzw. übernommen).

Quelle der Gruppen-Dateien: Die Ausgabe von `fugrgen` ist die Quelle für `<gruppe>.fugr.xml`, das TOP-Include und die
Bausteindateien (Werkzeug im Verzeichnis `fugrgen/`, Beschreibung in `fugrgen/README.md`). Die Akzeptanzfälle `m45_*`
nutzen diese Ausgabe; die Bausteinrümpfe sind von Hand ergänzt, wie der Entwickler es täte.

Umsetzung: `abap-compiler/src/fugr_xml.rs` liest die XML (eigener Leser, keine neue Abhängigkeit). Aus den Einträgen
entsteht eine Kopfzeile `FUNCTION name IMPORTING ... EXCEPTIONS ... .`, die der bestehende Kopfparser
(`parse_function_header`) übersetzt. Die Typen laufen durch dieselbe Auflösung wie in der FUNCTION-Zeile. Die Ladefunktionen
in `project.rs` (ZIP und `--src`) wenden die Schnittstellen an.

Regeln je Baustein:

| Fall | Verhalten |
|---|---|
| a) Kopfzeile ohne Parameter, Eintrag in der XML | Schnittstelle aus der XML |
| b) Kopfzeile mit Parametern, kein Eintrag | wie bisher (Altform; `m40_*` und `m43_*` unverändert) |
| c) Kopfzeile mit Parametern und Eintrag | Übersetzungsfehler: `Function module '...' has parameters in its FUNCTION line and an interface in the XML; keep only one of them` |
| d) weder noch | leere Schnittstelle wie bisher |
| e) Eintrag ohne Quelldatei des Bausteins | Übersetzungsfehler: `Function module '...' is in the XML, but function group '...' has no source for it` |
| `TABLES` in der XML | Seit FR-021 Stufe 2 umgesetzt (Abschnitt 5r). Ohne `DBSTRUCT` und `TYP`: `TABLES parameter '...' has neither DBSTRUCT nor TYP`. Mit beidem: `TABLES parameter '...' has both DBSTRUCT and TYP`. |
| keine XML | kein Fehler, alles wie bisher |
| XML ohne `FUNCTIONS` | gültig, keine Schnittstelle |
| zwei XML-Dateien für dieselbe Gruppe | Fehler |

Projektfestlegungen und Abweichungen:

| Thema | Festlegung |
|---|---|
| Fehler im XML | Ladefehler mit Datei und Zeile, z. B. `zfg.fugr.xml:3: Invalid type name 'I TYPE'`. Der Leser versteht Elemente, Text, Entities (`&amp; &lt; &gt; &quot; &apos;`, Zeichenreferenzen), Kommentare, Processing Instructions und ein BOM. `DOCTYPE` und `CDATA` sind nicht unterstützt. |
| Zeile der Kopfzeile | Die Meldungen der Übersetzung zeigen auf die FUNCTION-Zeile im Quelltext des Bausteins. |
| Namen | Buchstaben, Ziffern, `_` und `/`. Andere Zeichen sind ein Fehler im XML. |
| Unbekannte Elemente | Kurztexte und andere Elemente der Bausteine werden übergangen. `DEFAULT` mit einem Literal wird übernommen (FR-029, Abschnitt 5u); ein Name oder eine Konstante ist ein Fehler. `OPTIONAL` mit einem anderen Wert als `X` ist ein Fehler. `OPTIONAL` gilt für IMPORTING und CHANGING; bei EXPORTING ohne Wirkung (FR-027, Festlegung 1, Abschnitt 5p). |
| `REFERENCE` | Ohne Wirkung (Parameter werden ohnehin per Referenz übergeben). |
| Nur `EXCEPTIONS` in der FUNCTION-Zeile | Gilt als Altform (keine Parameter), wie in FR-026, Annahme A1. |
| `FUNCTION-POOL` im TOP-Include | Jetzt zulässig. abapGit und `fugrgen` schreiben die Zeile `FUNCTION-POOL <gruppe>.` in das TOP-Include. Bisher war sie ein Übersetzungsfehler (Abschnitt 5n). Der Name ist beim Laden geprüft wie bisher; die Zeile ist keine Deklaration. Mit `MESSAGE-ID <x>` (FR-027) ist sie ebenfalls zulässig; die Angabe wird ignoriert. Die `MESSAGE`-Anweisung bleibt unverändert: Sie wird übersetzt und bricht zur Laufzeit ab (Exit 78), kein Übersetzungsfehler. Befund B-15 in `doc/feature-requests/README.md`, Abschnitt 5p. |
| Reihenfolge der Parameter | Wie in der XML. Die Kopfzeile wiederholt das Schlüsselwort je Parameter. |

Akzeptanzfälle: `m45_fugr_xml_interface` (Import, Export, Changing, Ausnahme mit `RAISE` und `EXCEPTIONS`, Aufruf mit
Ausgabe; Erwartung aus dem Standard: Die Ausnahme setzt `SY-SUBRC` auf die Zahl der Liste, hier 4, Abschnitt 5m; nach der
Ausnahme wird kein Aktualparameter gelesen), `m45_error_fugr_xml_and_header` (Regel c), `m45_error_fugr_xml_tables`
(`TABLES` ohne Typ: Fehler `has neither DBSTRUCT nor TYP`; die frühere Regel 4 „TABLES ist ein Fehler“ ist mit FR-021
Stufe 2 aufgehoben, Abschnitt 5r). Die XML des Falls ist von Hand um eine `TABLES`-Zeile ergänzt, weil `fugrgen` keine
Tabellenparameter schreibt.

Unit-Tests: `abap-compiler/src/fugr_xml.rs` (Leser, Fehler mit Zeile, Kopfzeile, Regeln a bis e, `TABLES`, Zuordnung der
Dateien), `abap-compiler/src/project.rs` (Modul `function_group_tests`: Verzeichnis mit BOM, fehlerhafte XML mit Zeile),
`abap-compiler/src/lower/function.rs` (`function_pool_line_in_top_include_is_accepted_and_is_not_an_attribute`).

Geprüft: Der ZIP-Pfad mit einem Export aus denselben Dateien (Programm, `zfg.fugr.xml`, Gruppendateien im Wurzelverzeichnis)
liefert dieselbe Ausgabe wie der Lauf über `--src`. Kein Akzeptanzfall für den ZIP-Pfad, weil die Akzeptanzläufe mit `--src`
arbeiten.

Nicht umgesetzt: `LIKE` in der XML (`DEFAULT` mit Literal seit FR-029, Abschnitt 5u), Kurztexte und Dokumentation der Bausteine,
Zugriff auf Attribute fremder Gruppen (FR-024 Stufe 2).

---

## 5p. Festlegungen zu Funktionsgruppen, MESSAGE-ID, Deklarationen und Ladefehlern (FR-027, Stufe 1)

Grundlage: FR-027, Festlegungen 1 bis 5 (vom Nutzer festgelegt). Die ABAP-Belege stammen aus Suchtreffern der
Keyword-Doku (nicht vollständig gelesen, kein SAP-System abgefragt). Was dort nicht belegt ist, steht als Vermutung.

**OPTIONAL und EXPORTING (Festlegung 1).** Belegt: IMPORTING und CHANGING können als optional markiert werden, EXPORTING
ist immer optional (Doku zu Funktionsparametern, Version 7.31). Projektfestlegung: Die frühere Annahme aus FR-026
(OPTIONAL nur bei IMPORTING) ist falsch. Ein nicht übergebener optionaler CHANGING-Parameter wird beim Aufruf nicht
zurückgeschrieben; der Wortlaut dazu ist nicht belegt (indirekt aus der Doku). OPTIONAL bei EXPORTING wird übernommen und
hat keine Wirkung.

**FUNCTION-POOL mit MESSAGE-ID (Festlegung 2).** `FUNCTION-POOL <gruppe> MESSAGE-ID <x>.` im TOP-Include ist zulässig. Die
Angabe wird gespeichert oder ignoriert; hier ignoriert. Der Name wird wie bisher beim Laden geprüft. Projektfestlegung.
Die `MESSAGE`-Anweisung selbst: Sie wird übersetzt und bricht zur Laufzeit mit Exit 78 ab
(`external function module 'message' not implemented`), kein Übersetzungsfehler. Das ist Befund B-15 in
`doc/feature-requests/README.md`, Entscheidung des Nutzers offen.

**VALUE und LIKE (Festlegung 3).** Belegt (Doku zu `DATA`-Optionen und zu lokalen Daten in Unterprogrammen, siehe unten):

| Ort | Wann der Startwert gesetzt wird |
|---|---|
| Hauptprogramm | Beim Laden, vor dem ersten Statement. Die Doku sagt: `VALUE` wirkt, wenn das Datenobjekt vor `LOAD-OF-PROGRAM` angelegt wird. Die Lage innerhalb des Programms ist nicht im Detail belegt (Vermutung: unabhängig von der Position). |
| FORM, Funktionsbaustein, Methode | Bei jedem Aufruf neu (belegt: lokale Daten werden bei jedem Aufruf neu angelegt). |
| TOP-Include einer Funktionsgruppe | Beim Start des Programms. Vermutung, nicht in der Doku belegt. |
| `CLASS-DATA` | Beim Start des Programms. Belegt durch das Doku-Beispiel `CLASS-DATA text TYPE string VALUE 'Static data'`. |
| `DATA` im Klassenabschnitt (Instanz-Attribute) | Übersetzungsfehler `VALUE of instance attribute of class '...' is not supported yet; use CLASS-DATA`. Nicht belegt, ob ABAP das zulässt (Vermutung: nein). |

Der Wert wird wie eine Zuweisung übertragen (mit Konvertierung auf den Typ der Variablen). `LIKE` für Variablen war schon
umgesetzt; neu ist `LIKE` zusammen mit `VALUE`. `CONSTANTS ... VALUE` war schon umgesetzt.

Der Befund B-12 (`DATA lv TYPE i VALUE 5.` ergab `0`) ist behoben. Die frühere stille Auslassung für Instanz-Attribute ist
jetzt ein Übersetzungsfehler.

Offener Punkt zum Releasestand: Ein Auszug einer Quelle nennt Startwerte nur für `string` und `xstring`. Die Doku zu 7.54
beschreibt literale Werte für elementare Typen. Der Compiler folgt der 7.54-Lesart (Vermutung). Der Nutzer muss den
Releasestand festlegen.

**OCCURS (Festlegung 4).** `DATA itab TYPE typ OCCURS n` (ohne `WITH HEADER LINE`) ist eine interne Tabelle mit dem
Zeilentyp `typ`. `n` ist nur eine Initialgröße und wirkt nicht. Bei `TYPE TABLE OF typ OCCURS n` hat `OCCURS` keine
Wirkung. Übersetzungsfehler: `WITH HEADER LINE is not supported; use TYPE ... OCCURS n for an internal table without header
line`, `OCCURS` mit `LIKE`, `OCCURS` ohne Zahl, `OCCURS` vor `VALUE`. **Abweichung vom Standard (Projektfestlegung):** Der
Standard legt eine Kopfzeile an und setzt die Initialgröße. Die Kopfzeile fehlt hier. Akzeptanzfall `m46_occurs_tolerated`.

**Fehlendes UXX-Include (Festlegung 5).** SAP exportiert `L<gruppe>UXX` nicht. Ein fehlendes Include ist kein Fehler: Der
Loader prüft es nicht, weder für ZIP noch für `--src`. Abgedeckt durch Unit-Tests (`project::missing_uxx_tests`). Die
Anweisung `INCLUDE LZFGUXX.` in der `SAPL`-Datei wird nur von `fugrgen` geschrieben und hier nicht ausgewertet.

**EXCEPTIONS others = 0 (Zusatz).** `CALL FUNCTION 'X' EXCEPTIONS others = 0.` wird übersetzt. Die Zahl 0 wird wie jede
Rückgabenummer übernommen. Ist die Ausnahme aufgetreten, setzt der Compiler `SY-SUBRC` auf 0. Belegt ist nur, dass 0 bei
Erfolg gesetzt wird; ob 0 als Rückgabenummer einer Ausnahme zulässig ist, ist nicht belegt (Projektfestlegung, Vermutung).
Unit-Test: `lower::function::tests::others_with_return_code_zero_is_accepted_in_call_function`.

**EXPORTING-Parameter (Festlegung 1, Aufruf).** Ein nicht übergebener EXPORTING-Parameter ist kein Übersetzungsfehler mehr.
Vorher meldete der Compiler `Mandatory parameter '...' is not passed`. Pflicht bleibt bei IMPORTING und CHANGING ohne
`OPTIONAL`.

Akzeptanzfälle (Präfix `m46_`; Erwartungswerte aus dem Standard oder als Projektfestlegung, wie oben markiert):

| Fall | Prüft |
|---|---|
| `m46_fugr_optional_changing` | OPTIONAL bei CHANGING und fehlender Parameter (kein Rückschreiben), EXPORTING nicht übergeben, ohne UXX-Include. Projektfestlegung für die Ausgabe. |
| `m46_fugr_message_id` | TOP-Include mit `FUNCTION-POOL zfg MESSAGE-ID zz.`, Startwert 2 |
| `m46_top_value_like` | `VALUE` und `LIKE` im TOP-Include (5, `xy`, 9) |
| `m46_main_value` | `VALUE` im Hauptprogramm (5 und `ab`) |
| `m46_occurs_tolerated` | `OCCURS 0` als interne Tabelle, Anfügen und Lesen mit `LOOP AT` (4 und 7). Projektfestlegung (Kopfzeile fehlt). |
| `m46_error_with_header_line` | Übersetzungsfehler `WITH HEADER LINE is not supported` |

Die Ausgabe ganzer Zahlen ist 10 Stellen breit, rechtsbündig (Abschnitt 6, Projektfestlegung).

Nicht umgesetzt: Stufe 2 `VALUE(x)` mit Kopie-Semantik (offen, FR-027). `DATA BEGIN OF` und `TABLES` bleiben
Übersetzungsfehler. Zugriff auf Attribute fremder Gruppen (FR-024, Stufe 2). `READ TABLE` fehlt in der Laufzeit (B-13).
`IF ... IS SUPPLIED` ergibt einen LLVM-Fehler (B-14).

## 5q. Dynamischer Aufruf `CALL FUNCTION lv_name` (FR-025, Stufe 1)

Der Name steht in einem Zeichenfeld. Gesucht werden nur Bausteine des übersetzten Programms (geschlossene Welt,
FR-023 für SAP-Bausteine). Die Liste steht zur Übersetzungszeit fest; der Name wird erst zur Laufzeit geprüft.

| Thema | Verhalten |
|---|---|
| Name | Groß-/Kleinschreibung ohne Bedeutung. Nachgestellte Leerzeichen ohne Bedeutung (Zeichenfeld mit Länge 30). Führende Leerzeichen werden ebenfalls entfernt (Annahme aus FR-025, nicht gegen die SAP-Doku belegt). |
| Unbekannter Name | Laufzeitfehler, Exit-Code 1: `Runtime error: function module 'ZF_NICHT_DA' is not defined in the program (CALL_FUNCTION_NOT_FOUND)`. Der Name wird so ausgegeben, wie er im Feld steht. Projektfestlegung, Dump-Bezeichnung und Wortlaut sind nicht aus der SAP-Doku belegt. |
| Parameter | Name, Richtung, Typ und Länge werden zur Laufzeit gegen den Baustein geprüft. `EXPORTING` des Aufrufers gibt an `IMPORTING` des Bausteins weiter, wie beim statischen Aufruf. |
| Unbekannter Parameter | Laufzeitfehler: `parameter 'x' is unknown for function module 'zf' (CALL_FUNCTION_PARAM_NOT_FOUND)`. |
| Pflichtparameter fehlt | Laufzeitfehler: `mandatory parameter 'b' of function module 'zf' is not passed (CALL_FUNCTION_PARAM_MISSING)`. |
| Richtung falsch | Laufzeitfehler: `parameter 'a' ... is declared IMPORTING and cannot be passed with CHANGING (CALL_FUNCTION_PARAM_KIND)`. |
| Typ oder Länge | Laufzeitfehler: `type or length of parameter 'a' does not match function module 'zf' (CALL_FUNCTION_PARAM_TYPE)`. Zeichenfelder passen bei gleicher Länge unabhängig von `c`, `n` oder `t`; ein Datum `d` passt nicht zu `c` mit 8 Zeichen (wie zur Übersetzungszeit). |
| Doppelt übergeben | Laufzeitfehler: `(CALL_FUNCTION_PARAM_DOUBLE)`. |
| Typen zur Laufzeit | Ganzzahl, Zeichen, Datum und Struktur (Größe und Strukturtyp). Gepackte Zahlen, Referenzen und Tabellen haben keinen Typdeskriptor und passen zu nichts: ein solcher Parameter ergibt beim Aufruf den Typfehler. Ein Ausdruck dieser Typen als Aktualparameter ist ein Übersetzungsfehler. |
| `OPTIONAL` und `EXPORTING` | Ein fehlender optionaler Parameter erhält den Initialwert, wie beim statischen Aufruf. `EXPORTING` ist immer optional (FR-027). |
| `CHANGING` | Nur mit einer Variablen (Übersetzungsfehler sonst). Der Baustein schreibt in die Variable des Aufrufers zurück. |
| `EXCEPTIONS` | Nummern wie beim statischen Aufruf. `OTHERS` fängt die übrigen Ausnahmen. Die Laufzeit bildet den Ausnahmecode des Bausteins über den Namen auf die Nummer des Aufrufers ab. Ohne Eintrag und ohne `OTHERS` ist die Ausnahme ein Laufzeitfehler: `exception 'klein' raised by function module 'zf_check' is not handled ...` (wie bei FR-021). |
| Namen in der Liste, die der Baustein nicht kennt | Ohne Wirkung. Beim statischen Aufruf ist das ein Übersetzungsfehler. Projektfestlegung für Stufe 1, nicht gegen die SAP-Doku belegt. |
| Name als Zeichenkette (`string`) | Übersetzungsfehler (Stufe 1). |
| `SY-SUBRC` | Wie beim statischen Aufruf: 0 bei Erfolg, sonst die Nummer aus der EXCEPTIONS-Liste des Aufrufers. |
| `TABLES` | Unterstützt seit FR-021 Stufe 2 (Abschnitt 5r). Der Aktualparameter ist eine Variable. Die Richtung ist `TABLES` (Laufzeitrichtung 3). Der Deskriptor ist Art 100 + Art des Zeilentyps. Ein Zeilentyp, der nicht passt, ist ein Laufzeitfehler (`CALL_FUNCTION_PARAM_TYPE`). Ob der ABAP-Standard den dynamischen Aufruf mit `TABLES` vorsieht, ist nicht belegt (Festlegung 6 in 5r). |

Umsetzung: Je Baustein erzeugt der Compiler einen Wrapper (`abap_dyn_<name>`). Er ruft die Prüfung
`abap_rt_dyn_bind` (`abap-rt/src/function.rs`) auf, setzt fehlende optionale Parameter auf den Initialwert und ruft den
Baustein auf. Die Tabelle `abap_dyn_table` enthält alle Bausteine, sortiert nach Kleinschreibung. Die Laufzeit
(`abap_rt_dyn_call`) sucht den Namen binär und liefert SY-SUBRC.

Akzeptanzfälle: `m44_dyn_call_basic` (Name aus Variable, Import und Export), `m44_dyn_call_case_insensitive`
(Großbuchstaben und nachgestellte Leerzeichen), `m44_dyn_call_exceptions` (Nummern aus der Liste),
`m44_dyn_call_others` (`OTHERS` und unbekannte Ausnahmen), `m44_dyn_call_changing` (Struktur und Skalar als
`CHANGING`), `m44_dyn_call_no_parameters`, `m44_dyn_call_optional` (fehlender `OPTIONAL`-Parameter),
`m44_error_dyn_unknown_name`, `m44_error_dyn_type_mismatch`, `m44_error_dyn_param_missing`,
`m44_error_dyn_unhandled_exception` (Laufzeitfehler, `expected_runtime_error.txt`).

Erwartungswerte: Die Ausgaben folgen aus der ABAP-Semantik des Aufrufs (Ausnahmen, `SY-SUBRC`, `OPTIONAL`). Die
Laufzeitmeldungen sind Projektfestlegungen (siehe oben).

## 5r. Tabellenparameter bei Funktionsbausteinen (FR-021, Stufe 2)

Umfang: `TABLES` in der Kopfzeile (`FUNCTION name TABLES t TYPE ...`), in der FUGR-XML (`TABLES/RSTBL`) und im Aufruf
`CALL FUNCTION 'NAME' TABLES t = var`, auch dynamisch (`CALL FUNCTION lv_name TABLES t = var`). Code:
`abap-compiler/src/lower/function.rs`, `abap-compiler/src/codegen/function.rs`, `abap-compiler/src/fugr_xml.rs`,
`abap-rt/src/function.rs` (Richtung 3). Nicht umgesetzt: `CHANGING`-TABLES, `RETURNING` und andere Formen, die nicht zu
`TABLES` gehören.

Befund am abapGit-Export (nur Struktur gelesen, keine Inhalte übernommen): In drei Funktionsgruppen haben 9 Bausteine
zusammen 37 Einträge `TABLES/RSTBL`. Davon tragen 26 `DBSTRUCT` (DDIC-Struktur), 7 `TYP` (DDIC-Tabellentyp) und 4 keines
von beiden (`EXTRACT` und `TOTAL` in zwei generierten Tabellenpflege-Bausteinen). `OPTIONAL X` steht bei 6 Einträgen.
`TYP` kommt im Export nur als Tabellentyp vor, nicht als Zeilentyp. Die Einträge ohne Typ sind Übersetzungsfehler (P1).

Festlegungen des Projekts (P-Nummern, keine Festlegungen des Standards):

- **P1 Typ.** `DBSTRUCT` wird zur Standardtabelle des Zeilentyps (`STANDARD TABLE OF <struktur>`), `TYP` bleibt
  DDIC-Tabellentyp. Beides läuft durch die bestehende Typauflösung wie bei FORM (FR-002). Ein Typ, der keine interne
  Tabelle ist (Struktur, elementarer Typ), ist ein Übersetzungsfehler: `TABLES parameter '...' of function module '...'
  needs an internal table type`. In der XML fehlt beides: `TABLES parameter '...' has neither DBSTRUCT nor TYP`. Beides
  gesetzt: `has both DBSTRUCT and TYP`. Die Tabellenart prüft der DDIC-Lader: sortierte und Hash-Tabellentypen werden
  abgewiesen (Fall `m25_error_ttyp_sorted`). Für im Quelltext definierte Tabellentypen ist das nicht untersucht.
- **P2 Übergabe.** Per Referenz wie bei FORM (FR-002). Der Aktualparameter muss eine Variable sein. Ein Ausdruck, zum
  Beispiel ein Literal, ist ein Übersetzungsfehler: `TABLES parameter 't' of function module '...' expects a variable`.
  Der Zeilentyp muss gleich sein (wie in FR-002).
- **P3 OPTIONAL.** Fehlt ein optionaler TABLES-Parameter, ist er im Rumpf eine leere Tabelle. Ein Pflicht-TABLES ohne
  Angabe ist der bekannte Fehler `Mandatory parameter '...' ... is not passed`.
- **P4 Kopfzeile (Abweichung vom Standard).** TABLES-Parameter sind Tabellen **ohne Kopfzeile**. Der Standard
  legt für TABLES eine Kopfzeile fest (Teilbeleg, siehe unten). Hier greift der Rumpf nur über `APPEND`, `LOOP AT ...
  INTO`, `READ TABLE`, `DESCRIBE` zu. `WITH HEADER LINE` bleibt ein Übersetzungsfehler (FR-027).
- **P5 Aufruf.** Der Name muss in der Schnittstelle stehen: `Parameter 'x' is unknown for function module '...'`.
  Die Richtung muss `TABLES` sein. `Parameter 'a' of function module '...' is declared IMPORTING and cannot be passed
  with TABLES` ist der Fehler für die falsche Richtung. Damit ist eine Angabe `TABLES` nur bei einer Schnittstelle mit
  `TABLES` zulässig. Doppelte Angabe ist ein Fehler (`is specified twice`).
- **P6 Dynamischer Aufruf (FR-025).** Unterstützt. Die Laufzeitrichtung ist 3. Der Deskriptor einer Tabelle ist Art
  100 + Art des Zeilentyps, mit Länge und Struktur-Id des Zeilentyps. Ein Zeilentyp, der nicht passt, ist ein
  Laufzeitfehler (`CALL_FUNCTION_PARAM_TYPE`). Ob der ABAP-Standard den dynamischen Aufruf mit `TABLES` vorsieht, ist
  nicht belegt. Die Umsetzung folgt dem Auftrag (Festlegung 6).
- **P7 Keine Kopie.** Die Tabelle wird nicht kopiert, der Baustein ändert die Tabelle des Aufrufers.

Belege:

- Teilbelegt (sap-specialist, nur Suchtreffer und Zusammenfassungen, keine Seite vollständig gelesen): TABLES ist ein
  veraltetes Sprachelement. Der Formalparameter ist eine Standardtabelle mit Standardschlüssel und Kopfzeile. Ohne
  Kopfzeile am Aktualparameter legt das System eine lokale Kopfzeile an. Nur Standardtabellen sind zulässig. Die
  Übergabe ist per Referenz. Quellen: help.sap.com (Interne Tabellen als Schnittstellenparameter, CALL FUNCTION,
  Parameter) und die Spiegelseiten `eduardocopat.github.io/abap-docs` (7.31 bis 7.54). Die Spiegelseiten sind keine
  SAP-Quelle.
- Nicht belegt: Verträglichkeit der Zeilentypen zwischen Aktual- und Formaltabelle; Verhalten bei fehlendem optionalem
  TABLES-Parameter (nur ein Hinweis); dynamischer Aufruf mit TABLES. Ein Abgleich mit dem SAP-System (sap-adt) fand nicht
  statt, es wurde keine Destination ermittelt.
- Vorbestehend, nicht Teil dieses Auftrags: Eine lokale DATA-Variable im Rumpf mit dem Namen einer Programmvariablen
  meldet `Field '...' is already declared` (`codegen/decl.rs`, `check_new` prüft globale Namen). Aus dem Code abgeleitet,
  nicht als Akzeptanzfall geprüft. Die m47-Fälle umgehen es mit anderen Namen.

Akzeptanzfälle (Präfix `m47_`; Erwartungswerte aus der Semantik des Aufrufs, P-Festlegungen wirken nur über die Form):

| Fall | Prüft |
|---|---|
| `m47_fugr_tables_basic` | Altform: TABLES in der FUNCTION-Zeile, Baustein hängt per APPEND an, Aufrufer zählt und summiert (`two rows`, `sum ok`, `done`) |
| `m47_fugr_tables_xml` | Schnittstelle aus der FUGR-XML mit `DBSTRUCT` und `TYP` (`001`, `002`, `003`, `done`) |
| `m47_fugr_tables_optional` | OPTIONAL-TABLES fehlt beim ersten Aufruf (leer), wird beim zweiten übergeben (`optional empty`, `passed table`) |
| `m47_dyn_tables` | dynamischer Aufruf mit TABLES, Name aus Variable (`dyn sum ok`) |
| `m47_error_tables_unknown` | Übersetzungsfehler: unbekannter Parametername |
| `m47_error_tables_expression` | Übersetzungsfehler: Literal statt Variable |
| `m47_error_tables_wrong_kind` | Übersetzungsfehler: IMPORTING-Parameter mit TABLES übergeben |
| `m47_error_dyn_tables_type` | Laufzeitfehler: Zeilentyp passt nicht (`CALL_FUNCTION_PARAM_TYPE`) |
| `m45_error_fugr_xml_tables` | geändert: TABLES ohne Typ in der XML (`has neither DBSTRUCT nor TYP`) |

Unit-Tests: `lower::function::tests` (`tables_parameter_with_table_type_is_kept_as_table_with_optional_flag`,
`tables_parameter_with_elementary_type_is_a_translation_error`, `call_function_with_tables_keeps_the_section_kind`),
`fugr_xml::tests` (`tables_with_dbstruct_or_type_are_written_to_the_header_with_optional_flag`,
`tables_without_dbstruct_or_type_is_an_error_naming_the_parameter`, `tables_with_dbstruct_and_type_is_an_error`),
`abap-rt` (`function::tests::tables_argument_*`, `missing_mandatory_tables_parameter_is_reported`).

Offene Punkte:

1. Kopfzeile (P4): Der Standard ist nur teilweise belegt. Die Abweichung ist eine Festlegung des Projekts.
2. Tabellenart: geprüft nur über den DDIC-Lader. Im Quelltext definierte Tabellentypen sind nicht untersucht.
3. Die vier Einträge ohne Typ im Export machen die beiden Gruppen mit `EXTRACT`/`TOTAL` nicht ladbar. Ob diese Gruppen
   als Quelle gebraucht werden, ist mit dem Nutzer zu klären.
4. `fugrgen` schreibt keine TABLES-Parameter. Das Werkzeug ist nicht geändert.
5. Der dynamische Aufruf mit TABLES ist im Standard nicht belegt (P6).

## 5s. VALUE(x) und REFERENCE(x) (FR-028, Stufe 1)

Der Compiler übergab bisher alle Parameter per Referenz. Mit `VALUE(x)` arbeitet der Rumpf auf einer Kopie. Die Regeln
stammen aus dem ABAP-Standard. Belegt sind R1 bis R4 (Bericht des sap-specialist, Doku-Auszüge, Suchtreffer). R5 ist
nur teilweise belegt. Die Festlegungen P1 bis P4 sind Projektfestlegungen und nicht belegt.

**Belegte Regeln:**

| Regel | Inhalt |
|---|---|
| R1 | `VALUE` bei `EXPORTING` oder `CHANGING`: Kopie hinein. Zurückgeschrieben wird nur bei normalem Ende. Bei einer Ausnahme, die die Prozedur verlässt, bleibt der Aktualparameter unverändert. |
| R2 | `VALUE` bei `IMPORTING`: Kopie hinein. Wirkung nur für Schreibzugriff. `IMPORTING` ist im Rumpf nicht schreibbar. |
| R3 | Ohne `VALUE` bei Methoden: Übergabe per Referenz. `CHANGING` ohne `VALUE` wirkt sofort, auch bei Ausnahme. `IMPORTING` ohne `VALUE` darf im Rumpf nicht geschrieben werden. Festlegung des Nutzers: Schreibzugriff ist ein Übersetzungsfehler, keine Warnung. |
| R4 | `RETURNING` ist immer `VALUE`. `RETURNING` steht nicht zusammen mit `EXPORTING` oder `CHANGING`. Ein Konstruktor hat nur `IMPORTING`. |
| R5 | `TABLES`-Parameter in Bausteinen sind per Referenz. Für `VALUE` auf Tabellen gibt es keinen belegten Standard. |

**Festlegungen (Projekt, nicht belegt):**

- **P1: Funktionsbausteine ohne `VALUE` bleiben bei Referenz.** Festlegung des Nutzers (2026-12-01): Der Standard für
  Bausteine ist Referenz. Ein ausdrückliches `VALUE(x)` wird mit Kopie umgesetzt. Hat der Baustein einen Kommentarblock,
  gilt dafür der Block (Abschnitt 5t, Q3); ohne Block gilt die Altform in der Kopfzeile.
- **P2: `VALUE x` ohne Klammern ist ein Übersetzungsfehler** (`VALUE expects the form VALUE(name) TYPE type`). Der
  Standard kennt in der Parameterdefinition nur `VALUE(x)`. Das ist nicht gegen die Doku geprüft. Der Auftrag nannte beide
  Formen. Die Abweisung ist eine bewusste Abweichung vom Auftrag.
- **P3: Ausnahme eines Bausteins** (`RAISE` mit einer Ausnahme des Bausteins) gilt wie eine Ausnahme, die die Prozedur
  verlässt. Es wird nicht zurückgeschrieben.
- **P4: `VALUE` bei Tabellen und Strukturen in FORM und Methoden** ist eine Kopie der ganzen Größe wie bei einer
  Zuweisung. Nicht belegt, folgt aus R1 und R2. Der Fall `m48_form_value_table_struct` prüft die Rückkopie einer Tabelle
  und einer Struktur in einer FORM. Für Methoden und für die Verschachtelung mit Strings gibt es keinen Fall.
- **P5: `VALUE` bei `TABLES`** ist ein Übersetzungsfehler (R5), Meldung `VALUE is not supported for TABLES parameter
  '...' of function module '...'`.

**Umsetzung:**

- Parser (`lower/decl.rs`, `parse_params`): `VALUE(x)` in FORM, Methoden und der Altform von Bausteinen. Der Name `VALUE`
  mit `TYPE` oder `LIKE` dahinter bleibt ein gewöhnlicher Parameter (`!VALUE`). `RETURNING` mit `EXPORTING` oder
  `CHANGING` ist ein Übersetzungsfehler (R4).
- Codegen (`codegen/routines.rs`, `emit_routine`): Der Rumpf sieht den Parameter als lokale Variable. Am Eintritt wird
  aus dem Aktualparameter kopiert. Am normalen Ende (RETURN und Rumpfende) wird bei `EXPORTING` und `CHANGING`
  zurückkopiert. Die Ausnahme verlässt den Rumpf über einen eigenen Austritt (`exit_exception`) ohne Rückkopie. Das
  gilt auch für das `RAISE` eines Bausteins (`codegen/function.rs`).
- Schreibschutz (R2, R3): `importing_write` prüft `IMPORTING` mit und ohne `VALUE` für Methoden und Bausteine. Die
  Meldung ist `Importing parameter '...' is read-only and cannot be changed`.

**Abweichung von FR-021 (Abweichung 6, „Ausgabe bei Ausnahme“):** Für FORM und Methoden behoben. Für Bausteine
behoben, wenn der Parameter in der Altform `VALUE(x)` trägt. Sonst bleibt sie offen (Standardübergabe, P1).

**Akzeptanzfälle** (`tests/acceptance/m48_*`):

| Fall | Prüft |
|---|---|
| `m48_form_value_using` | FORM `USING VALUE(x)`: Änderung im Rumpf, Aktualparameter unverändert (R1) |
| `m48_form_value_changing` | FORM `CHANGING VALUE(x)`: Aktualparameter nach normalem Ende geändert (R1) |
| `m48_method_value_exception` | Methode mit `EXPORTING VALUE` und `CHANGING VALUE`, Ausnahme: Aufrufer sieht den alten Wert (R1) |
| `m48_method_reference_changing` | `CHANGING` ohne `VALUE`, Ausnahme: Aufrufer sieht die Änderung (R3) |
| `m48_method_importing_value_read` | `IMPORTING VALUE(x)`: Lesen im Rumpf (R2) |
| `m48_error_importing_write` | Schreibzugriff auf `IMPORTING` ohne `VALUE` (R3) |
| `m48_form_value_table_struct` | FORM `CHANGING VALUE` mit Tabelle und Struktur: Rückkopie beim normalen Ende (R1, P4) |
| `m48_error_importing_value_write` | Schreibzugriff auf `IMPORTING VALUE` (R2) |
| `m48_error_value_tables` | `VALUE` bei `TABLES` (R5, P5) |
| `m48_fm_value_header` | Baustein mit `VALUE(x)` in der Altform: Normales Ende kopiert zurück, `RAISE` nicht (P1, P3) |

Unit-Tests: `lower/mod.rs` (`form_value_parameters_are_copies_with_their_kind`,
`method_export_value_is_a_copy_and_bang_value_is_a_name`, `value_without_parentheses_is_a_translation_error`,
`returning_together_with_exporting_is_a_translation_error`), `lower/function.rs`
(`value_in_function_header_marks_the_parameter_as_copy`, `value_on_tables_parameter_of_function_is_a_translation_error`).

**Offen:**

- Standardübergabe von Funktionsbausteinen ohne `VALUE` (P1): entschieden, Referenz.
- Zielrelease: grob S/4HANA 2025 (Nutzer, nicht exakt). Verhalten gegen dieses Release nicht geprüft.
- Kommentarblöcke der Bausteine: seit Stufe 2 gelesen, siehe Abschnitt 5t. Die XML (FR-026) trägt keine `VALUE`-Angabe.
- Konstruktor nur mit `IMPORTING` (R4) ist nicht geprüft.

## 5t. Kommentarblock der Bausteine: `VALUE(x)` und `REFERENCE(x)` (FR-028, Stufe 2)

Der Kommentarblock der Schnittstelle (`*"`-Zeilen direkt nach der `FUNCTION`-Anweisung) ist die Quelle für die Übergabe
der Bausteinparameter. Das gilt für alle Bausteine, deren Schnittstelle im Block steht, also für die Quelldateien von
`fugrgen` und die Exporte. Die XML (FR-026) trägt keine `VALUE`-Angabe. Die Angabe in der Kopfzeile (Altform, Abschnitt 5s)
bleibt gültig.

Die Festlegungen Q1 bis Q8 sind Projektfestlegungen (Nutzer, 2026-12-01, und Annahmen). Sie sind nicht gegen ein
SAP-System geprüft. Die Regeln R1 bis R3 und P1, P3 stammen aus Abschnitt 5s.

- **Q1 (Quelle): Der Block ist die Quelle.** Eine Zeile, die in Spalte 1 mit `*"` beginnt und nach Leerzeichen mit
  `VALUE(` oder `REFERENCE(` anfängt, ist eine Angabe. Der Name in der Klammer gilt ohne Rücksicht auf Groß- und
  Kleinschreibung. Alle anderen Zeilen (Trennzeilen, `*"  IMPORTING`, `*"  EXCEPTIONS`, Ausnahmen) werden übergangen. Der
  Block gehört zur Anweisung direkt davor, die mit `.` endet. Eine Codezeile dazwischen beendet ihn.
- **Q2 (Übergabe):** `VALUE(x)` setzt die Kopie, `REFERENCE(x)` die Referenz. Die Kopie folgt R1 und R2 (Kopie hinein,
  bei `EXPORTING` und `CHANGING` Rückkopie nur am normalen Ende, bei `RAISE` keine Rückkopie, P3).
- **Q3 (Standard, Festlegung des Nutzers, 2026-12-01):** Hat der Baustein einen Block, ist der Block die Quelle. Ein
  Parameter ohne Angabe im Block ist Referenz (P1), auch wenn die Kopfzeile `VALUE(x)` trägt. Die Altform gilt nur ohne
  Block (keine `*"`-Zeile direkt nach der Anweisung). Ein Baustein mit Block ohne jede Angabe (nur `*"  EXPORTING`)
  hat deshalb nur Referenzen.
- **Q4 (Kopfzeile und Block):** `VALUE(x)` in der Kopfzeile und `VALUE(x)` im Block zugleich ist erlaubt. `VALUE(x)` in
  der Kopfzeile und `REFERENCE(x)` im Block ist ein Übersetzungsfehler. Ohne `VALUE` in der Kopfzeile und `VALUE(x)` im
  Block gilt die Kopie (der Block ist die Quelle).
- **Q5 (Fehler): Name ohne Parameter.** Eine Angabe für einen Namen, den die Schnittstelle nicht hat, ist ein
  Übersetzungsfehler an der Zeile des Blocks. Dasselbe gilt für zwei Angaben zum selben Parameter.
- **Q6 (Fehler): `TABLES`.** `VALUE` bei einem `TABLES`-Parameter ist ein Übersetzungsfehler (R5, P5). `REFERENCE` bei
  `TABLES` ist zulässig.
- **Q7 (Fehler): Form.** Eine Zeile `VALUE(` ohne `)` oder mit leerem Namen ist ein Fehler an der Zeile des Blocks.
- **Q8 (Annahme): Das Kennzeichen `REFERENCE` der XML bleibt ungelesen.** abapc wertet das Tag `<REFERENCE>` der
  FUGR-XML nicht aus. Die Übergabe folgt allein dem Block. Der Export hat in den XML-Dateien keine `<REFERENCE>`-Tags,
  aber `REFERENCE(...)`-Zeilen im Block (nur die Zählung gelesen, keine Inhalte übernommen).

Meldungen (englisch, fest im Code):

- `Interface comment names parameter '<name>', but function module '<fm>' has no such parameter` (Q5)
- `Parameter '<name>' is named twice in the interface comment of function module '<fm>'` (Q5)
- `Parameter '<name>' of function module '<fm>' has VALUE in its FUNCTION line but REFERENCE in its interface comment` (Q4)
- `VALUE is not supported for TABLES parameter '<name>' of function module '<fm>'` (Q6)
- `Interface comment of function module '<fm>' has no ')' after the parameter name` und `... has an empty parameter name` (Q7)

**Umsetzung:**

- Lesen (`inspect/abap/parser.rs`, `interface_marks`): je `FUNCTION` der Quelltext ab der Anweisung, bis die Zeilen `*"`
  enden. Ergebnis in `FunctionGroup::interface_marks`, gefüllt in `project.rs` (`collect_function_groups`) für alle
  Nicht-TOP-Includes. Das gilt für ZIP-Exporte und für `--src`.
- Lesen nur bei vorhandenem Block: `interface_marks` legt einen Eintrag nur an, wenn die Zeile direkt nach der
  Anweisung mit `*"` beginnt. Ein Block ohne Angabe ist ein Eintrag mit leerer Liste. Kein Block ist kein Eintrag.
- Anwendung (`lower/function.rs`, `apply_interface_marks`, aufgerufen aus `parse_function_header`): nach den Parametern
  des Kopfs. Mit Block (`Some`) setzt sie `FuncParam.value` für jeden Parameter neu (nur `VALUE(x)` im Block). Ohne
  Block (`None`) bleibt die Altform. Der Codegen ist unverändert, er kennt nur `FuncParam.value` (Stufe 1).
- `fugrgen`: schreibt `REFERENCE(...)` im Block, außer der Parameter ist in der Eingabe mit `VALUE` markiert
  (`fugrgen/README.md`).

**Akzeptanzfälle** (`tests/acceptance/m49_*`, Erwartungswerte aus R1 und R3, Festlegungen Q1 bis Q7):

| Fall | Prüft |
|---|---|
| `m49_fm_block_value_copy` | `EXPORTING VALUE(...)` im Block, ohne Altform-`VALUE`; Änderung im Rumpf ist nach dem normalen Ende beim Aufrufer sichtbar (Q2, R1) |
| `m49_fm_block_value_exception` | derselbe Baustein mit `RAISE`: der Aufrufer sieht den alten Wert (Q2, R1, P3) |
| `m49_fm_block_reference_default` | `EXPORTING` ohne Angabe im Block; Änderung ist nach `RAISE` sichtbar (Q3, R3) |
| `m49_fm_block_missing_is_reference` | Altform `EXPORTING VALUE(ev_x)`, der Block nennt `ev_x` nicht: Q3 macht `ev_x` zur Referenz. Änderung ist nach dem normalen Ende sichtbar (`ZF_SET_MISS`) und auch nach `RAISE` (`ZF_SET_MISS_EXC`). Bei Kopie wäre sie nach `RAISE` nicht sichtbar (Q3, R3) |
| `m49_error_block_unknown_param` | Block nennt `VALUE(IV_X)`, die Schnittstelle hat kein `IV_X` (Q5) |
| `m49_error_block_conflict` | Kopfzeile `EXPORTING VALUE(EV_X)`, Block `REFERENCE(EV_X)` (Q4) |

Die Bausteine der Fälle `m49_fm_*` stammen aus `fugrgen` (Eingabe mit `VALUE` oder ohne). Die Fehlerfälle sind von Hand
geschrieben, weil `fugrgen` keinen Widerspruch erzeugt. Die Fälle `m49_error_*` haben keine XML.

**Unit-Tests:** `inspect/abap/parser.rs` (`interface_marks_*`, `interface_mark_*`, `interface_statement_*`) und
`lower/function.rs` (`block_*`, `parameter_without_mark_*`). Für `fugrgen`: `value_*` und `kommentarblock_*`.

**Bestehende Fälle:** `m45_fugr_xml_interface` hat Blöcke mit `VALUE(...)`. Die Erwartung bleibt gleich. `ZF_ADD` schreibt
die Parameter erst nach der Prüfung, die `RAISE` auslösen kann, und `ZF_INC` nur am normalen Ende. Die Ausgabe ist
dieselbe.
Die Golden-Fixtures von `fugrgen` ändern sich, weil der Standard jetzt `REFERENCE` ist (siehe `fugrgen/README.md`).

**Offen:**

- Ob SAP den Block beim Speichern neu aus der Schnittstelle erzeugt und ihn als Quelle der Übergabe behandelt, ist nicht
  geprüft. Festlegung des Nutzers: der Block ist die Quelle.
- Zielrelease S/4HANA 2025 (grob, nicht exakt): nicht gegen dieses Release geprüft.
- Der Export ist nur strukturell gelesen (48 Zeilen `VALUE(...)`, 4 Zeilen `REFERENCE(...)`, fünf Bausteine mit
  `*"  TABLES`-Abschnitt im Block, keiner mit `VALUE`). Ob er ohne Fehler lädt, ist nicht geprüft. Dazu muss der Export übersetzt werden.

## 5u. DEFAULT bei Funktionsbausteinen (FR-029, Stufe 1)

Umfang: `DEFAULT literal` bei `IMPORTING`-Parametern mit `OPTIONAL`, in der Altform (FUNCTION-Zeile) und in der XML
(Element `DEFAULT`). Umgesetzt für Literale. Konstanten und Namen sind offen (unten).

| Thema | Festlegung | Beleg |
|---|---|---|
| Nicht übergebener optionaler Parameter ohne `DEFAULT` (F1) | Initialwert des Typs. Der Compiler tat das schon (statischer Aufruf und Wrapper von FR-025). | Doku sinngemäß (Suchschnipsel, sap-specialist): OPTIONAL initialisiert typgerecht. Wortlaut „Initialwert“ nicht belegt. |
| `DEFAULT literal` (F2) | Der Wert wird wie eine Zuweisung in den Typ übernommen. Im Rumpf ist der Parameter mit dem Literal belegt. Ganzzahlen wie im übrigen Ausdruck. | Doku sinngemäß: Literal wird in den Typ umgewandelt. Fremder Typ (z. B. `'X'` bei `i`) nicht belegt. |
| Konstante oder Name nach `DEFAULT` (F3) | Übersetzungsfehler, die Meldung nennt den Namen. Projektfestlegung. | Doku: „beliebiges sichtbares Datenobjekt“. Konstanten nicht ausdrücklich belegt. |
| `DEFAULT` ohne `OPTIONAL` (F4) | Übersetzungsfehler. **Projektfestlegung des Nutzers, nicht belegt.** Die Doku-Syntax `[OPTIONAL\|DEFAULT ...]` spricht für Alternativen; dann wäre die Festlegung falsch. Offen. | Syntax-Schnipsel METHODS und Funktionsbausteine. |
| `CHANGING`, `TABLES`, `EXPORTING` (F5) | Übersetzungsfehler, nur `IMPORTING` ist erlaubt. `CHANGING`/`TABLES` nach Festlegung des Nutzers, `EXPORTING` als eigene Ausweitung. | Projektfestlegung. |
| Typen (F6) | Nur `c`, `string`, `i`, gepackte Zahl, `d`. Andere Typen: Übersetzungsfehler. | Projektfestlegung. |
| XML (F7) | Der Text des Elements `DEFAULT` ist ein ABAP-Literal nach der XML-Dekodierung: `&apos;X&apos;` wird `'X'`. Namen werden abgelehnt. Die Kopfzeile trägt `OPTIONAL DEFAULT <literal>`. | Export (Zählung der Formen, siehe FR-029). |
| Widerspruch Altform und XML (F8) | Gibt es Parameter in der Kopfzeile und einen XML-Eintrag, ist es nach FR-026, Regel c ein Fehler. Eine zweite Prüfung entfällt. | FR-026, Regel c. |

Die Zählung der Formen im Export (sample-archives, 16 Gruppen, 81 `DEFAULT`-Zeilen): 60 als `&apos;`-Literal (davon 24
mit einem Leerzeichen zwischen den Literalen, 36 mit Inhalt), 20 als Name oder Ziffer, eine sonstige Form. Nur Zahlen, keine
Inhalte.

Akzeptanzfälle (Präfix `m50_`): `m50_fm_default_literal` (Literal, Rumpf zeigt `X`), `m50_fm_default_initial` (Initialwert
ohne `DEFAULT`, Ausgabe `c initial` und `i zero`), `m50_fm_default_given` (Wert überschreibt `DEFAULT`),
`m50_fm_default_dynamic` (dynamischer Aufruf, Wrapper), `m50_fm_default_xml` (XML mit `'X'`, `0` und Leerzeichen),
`m50_error_default_constant` (`abap_false`), `m50_error_default_not_optional` (F4), `m50_error_default_changing` (F5),
`m50_error_default_xml_constant` (Name in der XML, F3, F7).

Unit-Tests: `abap-compiler/src/lower/function.rs` (`default_*`), `abap-compiler/src/fugr_xml.rs`
(`default_name_is_an_error_with_the_name`, `default_character_literal_is_kept_decoded`, `default_digits_are_kept_as_number`,
`parameter_without_default_has_empty_default`).

Offene Punkte: Konstanten und Namen als Operand (F3, Stufe 2, Auswertung offen); F4 gegen den vollständigen Text der Doku
prüfen und vom Nutzer entscheiden lassen; Umwandlung eines nicht passenden Literals (Übersetzungs- oder Laufzeitfehler);
`fugrgen` schreibt kein `DEFAULT` (eigenes Eingabeformat, nicht geändert). `parse_params` überspringt `DEFAULT` bei FORM
still (`abap-compiler/src/lower/decl.rs`), nicht geändert.

## 5v. Remote Function Calls `CALL FUNCTION … DESTINATION` (FR-023, Stufen 1 und 2)

Umfang: Parsen, Prüfung der Schnittstelle zur Übersetzungszeit, Codegen und Laufzeitaufruf über den Wrapper
`librfc-rust` (Feature `rfc` von `abap-compiler`, standardmäßig aus). Der Aufruf ist nicht gegen ein SAP-System
gelaufen (keine Destination verfügbar).

| Thema | Festlegung | Beleg |
|---|---|---|
| Syntax: `DESTINATION` direkt nach dem Namen (R1) | `CALL FUNCTION 'NAME' DESTINATION 'DEST' [EXPORTING …] [IMPORTING …] [CHANGING …] [EXCEPTIONS …]`. | **Belegt** durch die ABAP-Doku (`abapcall_function_destination_para`, 7.50 und 7.51). |
| Destination nur als Zeichenliteral (R2) | Variable nach `DESTINATION` ist ein Übersetzungsfehler. | Projektannahme, nicht belegt. Offen. |
| Name case-insensitive (R3) | `'rfc_ping'` und `'RFC_PING'` sind gleich. Der Name geht groß an das Zielsystem. | FR-023, Festlegung. |
| Verbindung über `sapnwrfc.ini` (R4) | Destinationen stehen in der `sapnwrfc.ini`, der Pfad kommt über `RFC_INI`. | Wrapper-Quelle (`src/connection.rs`) belegt. |
| Schnittstelle zur Übersetzungszeit (R5) | Name, Richtung, Typ und Länge jedes Aktualparameters gegen `Function::parameters()` (`abap-compiler/src/rfc.rs`, `check_argument`). Fehlender Parameter, falsche Richtung, nicht unterstützter Typ und Längenabweichung sind Übersetzungsfehler mit dem Parameternamen. | Projektfestlegung nach FR-023. |
| Nicht prüfbar zur Übersetzungszeit (R5a) | Pflichtangabe (`optional`) und die Ausnahmenliste des Bausteins sind im Wrapper nicht öffentlich. Strukturkomponenten werden nur ABAP-seitig geprüft (nur CHAR). | Wrapper-Quelle: `ParameterDescription` ohne `optional`, keine Ausnahmen. |
| Richtungen (R5b) | ABAP `EXPORTING` = Baustein-IMPORTING (`Import`), ABAP `IMPORTING` = Baustein-EXPORTING (`Export`), `CHANGING` = `Changing`, `TABLES` = `Table` (Stufe 2). | Belegt: Kommentare zu `RFC_IMPORT` und `RFC_EXPORT` in `sapnwrfc.h` (Richtungen aus Sicht des Bausteins). |
| Typen Stufe 1 (R5c) | CHAR und DATS in beide Richtungen; NUM und TIMS nur als Eingabe; INT4 nur als Ausgabe; Struktur mit CHAR-Komponenten. DEC, STRING, XSTRING: Übersetzungsfehler mit dem SAP-Typnamen. Tabellen (`TABLES`): Zeilen mit CHAR- und NUM-Komponenten (R20, R23). | Wrapper-Abdeckung: `Function::set` (Zeichenketten), `Function::get` (CHAR, DATE, INT, STRING, XSTRING, STRUCTURE, TABLE, BYTE), `set_parameters` (Strukturfelder CHAR, STRING, XSTRING). RFCTYPE-Codes aus den generierten Bindings des Wrappers. |
| Destination nicht erreichbar (R6) | Übersetzungsfehler `Destination '<name>' is not reachable: <Grund>`. Ohne Feature `rfc` lautet der Grund „this abapc build has no RFC support“. | Festlegung FR-023. Fall `m42_error_rfc_unreachable`. |
| Baustein nicht lesbar (R7) | Übersetzungsfehler `Function module '<name>' cannot be read in destination '<dest>': <Grund>`. | FR-023. Unterscheidung „unbekannt“ gegen anderen Fehler nicht getestet. |
| Verbindung je Destination (R9) | Übersetzungslauf und Laufzeit: je Destination einmal aufgebaut, im Thread gecacht. Nach Verbindungsfehler wird die Verbindung beim nächsten Aufruf neu aufgebaut. | Projektfestlegung. Nicht mit System getestet. |
| Fehler auf Laufzeit (R10) | `RFC_COMMUNICATION_FAILURE`, `RFC_LOGON_FAILURE`, `RFC_CLOSED`, `RFC_TIMEOUT` → Ausnahme `COMMUNICATION_FAILURE`. `RFC_ABAP_RUNTIME_FAILURE`, `RFC_EXTERNAL_FAILURE` → `SYSTEM_FAILURE`. `RFC_ABAP_EXCEPTION` → Name der Ausnahme aus dem Schlüssel. Passende Ausnahme aus EXCEPTIONS setzt SY-SUBRC auf ihre Nummer, sonst `OTHERS`, sonst Laufzeitfehler (Exit-Code 1). Andere RFC-Codes: Laufzeitfehler mit dem Code. | Codes belegt (`_RFC_RC_*` in den Bindings). **Zuordnung Code → Ausnahme ist Projektfestlegung.** |
| SY-SUBRC bei Systemausnahmen (R11) | Die Nummern kommen aus der EXCEPTIONS-Liste des Programms, nicht aus einer festen Zahl. | **Nicht belegt**, siehe sap-specialist: keine festen SY-SUBRC-Werte in der Doku gefunden. Ohne Nennung in EXCEPTIONS vermutet die Doku `CALL_FUNCTION_REMOTE_ERROR` (nur Sekundärquelle). Die Akzeptanzfälle prüfen keine Systemausnahme. |
| Ausnahme des Bausteins (R12) | Die Ausnahme wird über den Namen gefunden, SY-SUBRC bekommt die Nummer aus EXCEPTIONS. | Vermutet, nicht im Volltext belegt. |
| Linken (R13) | Mit Feature `rfc` bindet `abapc` `sapnwrfc.lib` aus dem Verzeichnis, das beim Bau in `SAPNWRFCSDK` steht. `abapc` kopiert die fünf Laufzeit-DLLs des SDK (`sapnwrfc.dll`, `icudt57.dll`, `icuin57.dll`, `icuuc57.dll`, `libsapucum.dll`) aus `SAPNWRFCSDK\lib` neben das erzeugte Programm. Ein PATH-Eintrag ist dann nicht nötig. | Projektfestlegung. `RFC_PING` gegen die Destination `h20` lief lesend erfolgreich. |
| Diagnose (R14) | Ist die Umgebungsvariable `ABAPC_RFC_TRACE` gesetzt, schreibt das Programm bei jedem fehlgeschlagenen Aufruf eine Zeile auf stderr: Baustein, Schritt (connect, function, set input, execute, get output), SDK-Code, Gruppe, Schlüssel, Meldungstext, ABAP-Meldung und das Ergebnis (SY-SUBRC bzw. Laufzeitfehler). Der Destination-Name steht nicht in der Zeile. Ohne die Variable ändert sich nichts. | Projektfestlegung. Probe gegen `h20`: siehe R15. |
| Baustein nicht remote aufrufbar (R15) | Auf `h20` ist `DATE_CHECK_PLAUSIBILITY` nicht per RFC aufrufbar. Der Wrapper meldet im Schritt `execute` SDK-Code 3 (RFC_ABAP_RUNTIME_FAILURE), Gruppe 2 (ABAP_RUNTIME_FAILURE), Schlüssel `CALL_FUNCTION_NOT_REMOTE`, Meldung „cannot be called 'remotely'“. Die Parameterübergabe (Schritt `set input`) lief ohne Fehler. Nach R10 wird das SYSTEM_FAILURE, ohne Eintrag in EXCEPTIONS also SY-SUBRC 2 (OTHERS). | **Belegt** durch `ABAPC_RFC_TRACE`-Ausgabe der Probe. Ob der ABAP-Standard für diesen Fall SYSTEM_FAILURE liefert, ist **nicht belegt**. |
| Standardbaustein `RFC_SYSTEM_INFO` (R16) | Auf `h20` remote aufrufbar. Export-Parameter `RFCSI_EXPORT` (ABAP `IMPORTING`), Typ STRUCTURE; die Komponente `RFCSYSID` wird befüllt übernommen. Der Übersetzer prüft nur die Komponentenart (CHAR), nicht die Länge gegen das System. Die Laufzeit schreibt in die lokale Länge (Kürzung). | **Belegt** durch Übersetzungsproben und einen Lauf gegen `h20` (Fall `m42_rfc_scalar`). Länge der Komponente im System **nicht belegt** (ADT ohne Destination). Ausnahmenliste ungeprüft, daher OTHERS. |
| TABLES (R17, Stufe 2 umgesetzt) | `TABLES` bei `CALL FUNCTION … DESTINATION` ist umgesetzt, Regeln R20 bis R22. Die frühere Ablehnung „not supported yet“ entfällt. Der Baustein `RFC_FUNCTION_SEARCH` liefert seine Treffer über `FUNCTIONS` (Zeilentyp `RFC_FUNINT`). | **Belegt** durch den Akzeptanzlauf mit Feature `rfc` gegen die Destination aus `ABAPC_RFC_DESTINATION` (422 von 422 Fällen). |
| Länge von Zeichenparametern (R18) | `ucLength` des Wrappers ist die Länge in Bytes bei zwei Bytes je Zeichen. Die Zeichenzahl ist `ucLength / 2`. ABAP `CHAR 30` für `FUNCNAME` passt, `CHAR 60` gibt „has length 30 in SAP and 60 in ABAP“. | **Belegt**: SDK-Header (`RFC_PARAMETER_DESC`, `ucLength` in Bytes) und Übersetzungsprobe gegen `h20` (Ausgabe 60 vor der Korrektur, Fall `m42_rfc_length`). Vorher war die Prüfung um den Faktor 2 falsch. |
| Ausnahme `NO_FUNCTION_FOUND` (R19) | Ein nicht vorhandener Name in `RFC_FUNCTION_SEARCH` wirft `NO_FUNCTION_FOUND` (SDK-Schlüssel, Gruppe 1). Mit `EXCEPTIONS no_function_found = 2` setzt das SY-SUBRC auf 2. Ein vorhandener Name (`RFC_PING`) wirft keine Ausnahme. Die Tabelle `FUNCTIONS` hat dann keine Zeilen. | **Belegt** durch Läufe gegen die Destination aus `ABAPC_RFC_DESTINATION` mit `ABAPC_RFC_TRACE`. Der Ausnahmenname kommt aus dem SDK-Schlüssel, nicht aus der Ausnahmenliste des Bausteins (nicht öffentlich). Der Auftrag hatte eine leere Tabelle ohne Ausnahme erwartet; das ist nicht eingetreten. |
| TABLES: Zeilentyp und Abgleich (R20) | Der Zeilentyp kommt aus `ParameterDescription::fields()` des Wrappers. Die lokale Zeile (Struktur des Aufrufers) muss dieselben Komponenten haben: Namen ohne Unterschied zwischen Groß und Klein, gleich lang in Zeichen (`ucLength / 2`). CHAR verlangt lokal `c`, NUM lokal `c` oder `n` (R23). Fehlende oder zusätzliche Komponenten, andere Typen und falsche Längen sind Übersetzungsfehler mit dem Komponentennamen. Fehlt eine Komponente, listet die Meldung die SAP-Komponenten. Der Aktualparameter ist eine Variable mit interner Tabelle, deren Zeile eine Struktur ist. Ein Ausdruck ist ein Übersetzungsfehler. CHAR und NUM werden umgesetzt; DEC, DATS, TIMS, INT4 sind Übersetzungsfehler (siehe Probe). | **Belegt**: Probe gegen das System. Der Zeilentyp von `RFC_FUNINT` (Tabelle `FUNCTIONS`) hat nur CHAR-Komponenten: `FUNCNAME` CHAR 30, `GROUPNAME` CHAR 26, `APPL` CHAR 1, `HOST` CHAR 32, `STEXT` CHAR 74. Fälle `m42_rfc_table_found` und `m42_error_rfc_table_row`. Der Zeilentyp `DFIES` (`DDIF_FIELDINFO_GET`) hat 37 CHAR- und 12 NUM-Komponenten (FR-030, Fall `m42_rfc_ddic_row`). |
| Zeilen beim Aufruf (R21) | Eingabe: die Zeilen der lokalen Tabelle gehen als Array von Objekten an den Aufruf. Ausgabe: das Ergebnis ersetzt den Inhalt der lokalen Tabelle; ohne Zeilen ist sie danach leer. Bei Ausnahme wird nicht zurückgeschrieben, die Tabelle bleibt unverändert (wie bei Skalaren). Die Ausgabe wird erst nach erfolgreichem Aufruf in den ABAP-Speicher geschrieben (`Store` in `abap-rt/src/rfc_sap.rs`). | **Belegt** durch die Probe: Eine vorab angehängte Zeile `OLD` wird bei Treffer ersetzt (`m42_rfc_table_found`), bei Ausnahme nicht verändert (`m42_rfc_table_exception_keeps_rows`). Die Regel „bei Ausnahme unverändert“ ist eine Projektfestlegung; der ABAP-Standard ist nicht im Volltext belegt (offen). |
| Zuordnung der Komponenten (R22) | Die Komponenten werden über den Namen zugeordnet, die Reihenfolge in der lokalen Zeile ist frei. | **Annahme**: der Wrapper setzt Felder über den Namen (`fill_structure`). Gegen den ABAP-Standard nicht belegt. Ein Fall mit abweichender Reihenfolge fehlt. |
| NUM in Zeilen (R23) | Eine NUM-Komponente einer Remote-Zeile ist zulässig, wenn die lokale Komponente vom Typ `n` mit gleicher Stellenzahl ist oder vom Typ `c` mit gleicher Länge. Die Stellenzahl ist `ucLength / 2`. Andere lokale Typen (`i`, `d`, `p`, `t`) sind Übersetzungsfehler mit dem Komponentennamen und dem SAP-Typ `NUM`. Die Übersetzung scheitert bei falscher Stellenzahl mit „length … in SAP and … in ABAP“. Scalare NUM-Parameter (Ausgabe) bleiben abgelehnt (siehe offene Punkte). | **Festlegung** (Auftrag, 2026-12-03). Die Stellenzahl ist **belegt**: `POSITION` NUM 4 hat `ucLength` 8 (Meldung des Übersetzers gegen `h20`, FR-030). Fall `m42_rfc_ddic_row` mit Feature `rfc` gegen die Destination, Unit-Tests in `abap-compiler/src/rfc.rs` (`tables_row_num_*`). |
| NUM-Werte in der Laufzeit (R24) | Eingabe: der Text einer lokalen `n`-Komponente geht unverändert an den Wrapper. Ausgabe: der Text des Wrappers wird links mit Nullen auf die Stellenzahl gebracht (`num_bytes`); ein leerer Text ergibt 0...0. Ein Text, der keine Ziffernfolge ist oder mehr Stellen hat als die Komponente, ist ein Laufzeitfehler mit dem Komponentennamen. Er wird nicht gekürzt. | **Belegt** durch die Probe: `POSITION` der ersten Zeile von `DDIF_FIELDINFO_GET` ist `0001` (Fall `m42_rfc_ddic_row`). Das Schreiben mit führenden Nullen ist **Annahme**: der ABAP-Initialwert von `n` (0...0) und das Verhalten bei zu langen Werten sind nicht im Volltext belegt. Unit-Tests in `abap-rt/src/rfc.rs` (`num_bytes_*`, `encode_row_*`). |

Akzeptanzfälle (Präfix `m42_`): `m42_error_rfc_unreachable` (ohne System, Übersetzungsfehler). `m42_rfc_scalar`
(Baustein `RFC_SYSTEM_INFO`), `m42_rfc_exception` (Baustein `RFC_FUNCTION_SEARCH`, Ausnahme) und `m42_rfc_length`
(Übersetzungsfehler gegen das System, R18) laufen nur mit Feature `rfc` und gesetzter Umgebungsvariable
`ABAPC_RFC_DESTINATION`; die Destination wird über den Platzhalter `@ABAPC_RFC_DESTINATION@` eingesetzt. Ohne beides
werden sie übersprungen (`requires.txt`). `m42_rfc_scalar` gibt auf `h20` `system info ok` aus (gemessen; Erwartung aus
der ABAP-Semantik: Struktur gefüllt, SY-SUBRC 0). `m42_rfc_exception` gibt „not found“ aus (gemessen, R19; SY-SUBRC 2, Zeilenzahl 0). Der Zweig „found“ über die Tabelle
`FUNCTIONS` ist in `m42_rfc_table_found` gemessen (R20, R21). Weitere TABLES-Fälle: `m42_rfc_table_exception_keeps_rows`
(Ausnahme, Zeile bleibt, R21) und `m42_error_rfc_table_row` (fehlende Komponente, Übersetzungsfehler, R20).
`m42_rfc_ddic_row` ruft `DDIF_FIELDINFO_GET` mit `TABNAME` `VBAK` auf; der Zeilentyp hat alle 49 Komponenten von `DFIES`
(37 CHAR, 12 NUM). Gemessen gegen die Destination: Rückgabe 0, 226 Zeilen, erste Zeile `VBAK`, `MANDT`, Position `0001`
(R23, R24). Die Festlegungen stehen in `zu-pruefen.txt`.

Unit-Tests: `abap-compiler/src/rfc.rs` (Prüfregeln, Meldungen, TABLES-Abgleich der Komponenten, Prüfung der Variable),
`abap-compiler/src/lower/function.rs` (`call_function_destination_*`), `abap-rt/src/rfc.rs` (Fehlerzuordnung, Textfelder
UTF-16, Zeilenabbildung je Feld und Versatz).

Offene Punkte: Pflichtparameter und Ausnahmenliste zur Übersetzungszeit (Wrapper); TABLES-Zeilen mit anderen Typen als
CHAR (DEC, DATS, TIMS, INT4); Strukturen mit Nicht-CHAR-Komponenten; NUM als Ausgabe eines Skalars (`check_argument`
lehnt sie ab, der Wrapper liest sie als Text, FR-030; Änderung nicht im Umfang von R23); Längenprüfung bei Literalen: ein Literal
`'RFC_PING'` gegen `CHAR 30` wird als Längenabweichung abgelehnt (vermutet: ABAP füllt auf, nicht belegt); R2 gegen die
Doku belegen; R11, R12 und R21 (Ausnahme bei TABLES) im Volltext belegen; R22 belegen.

## 5w. Schnittstelle von Remote-Bausteinen aus dem DDIC-Ordner (FR-030, Stufe 1)

Umfang: `CALL FUNCTION … DESTINATION` wird ohne Verbindung zum System übersetzt, wenn die Schnittstelle des Bausteins
im DDIC-Ordner des Projekts liegt. Die Prüfregeln (R5 bis R24, 5v) gelten unverändert. Hier geht es nur um die Quelle
der Schnittstelle. Ist keine Datei vorhanden, bleibt es beim Lesen über die Destination.

| Thema | Festlegung | Beleg |
|---|---|---|
| Ablage (W1) | Die Schnittstelle steht in `<gruppe>.fugr.xml` im DDIC-Ordner (`--ddic <ordner>`), unmittelbar in diesem Ordner. Eine `--source` (Verzeichnis oder ZIP) liefert keine Schnittstellen, weil dort die Funktionsgruppen des Exports liegen (`src/zfg.fugr.xml`). | Festlegung (Auftrag, FR-030 Stufe 1). Test `remote_interface_file_of_the_ddic_folder_is_read_into_the_ddic` (`project.rs`). |
| Format (W2) | abapGit-FUGR-XML mit dem Abschnitt `FUNCTIONS`, wie `fugrgen` ihn schreibt. Der Quelltext ist nicht nötig, und der Leser übergeht die übrigen Abschnitte. Gelesen wird mit `fugr_xml::read_functions`, ohne eigenen Leser. | Festlegung. Der bestehende Leser liest nur `FUNCTIONS` und braucht keinen Quelltext (`fugr_xml.rs`). |
| Suche (W3) | Der Baustein wird über `FUNCNAME` gesucht, nicht über den Dateinamen. Ein Baustein, der in zwei Dateien steht (auch im selben Verzeichnis), ist ein Fehler mit beiden Fundstellen. | Festlegung. Unit-Test `remote_function_in_two_sources_is_an_error_naming_both` (`project.rs`). |
| Vorrang und Fallback (W4) | Liegt der Baustein im Ordner, gilt nur diese Schnittstelle, ohne Verbindung. Liegt er nicht im Ordner, liest der Übersetzer sie über die Destination wie bisher (R5, R6). | Festlegung (Auftrag). Unverändert: Fall `m42_error_rfc_unreachable` (kein Ordner). |
| Typen (W5) | Skalar: Datenelement (`DTEL`) mit Art und Länge, direkt oder über die Domäne. Ist kein Datenelement da, eine Struktur (`TABL`, RFC-Typ STRUCTURE). TABLES: `DBSTRUCT` ist die Zeilenstruktur, `TYP` ein Tabellentyp (`TTYP`, Zeilenart Struktur). | Festlegung. Abbildung in `wire_type` (`rfc.rs`) auf den Typ des Katalogs (FR-031): CHAR 0, DATS 1, DEC 2, TIMS 3, NUM 6, INT4 8, STRING 29. |
| Länge (W6) | `ucLength` wie in R18: zwei Bytes je Zeichen. CHAR und NUMC sind `2 · LENG`, TIMS 12, DATS 16. Bei den übrigen Typen ist die Länge 0 und wird nicht geprüft. | Festlegung. Belegt durch den SDK-Header (R18). |
| Fehlender Typ (W7) | Fehlt ein Typ im Ordner, ist es ein Übersetzungsfehler am Aufruf. Die Meldung nennt den Typ und die Datei, die fehlt: `DDIC type 'DFIES' of TABLES parameter 'DFIES_TAB' in function module '…' is not in the DDIC folder of the project (expected file dfies.tabl.xml)`. | Festlegung (Auftrag). Fall `m52_error_remote_ddic_row_missing`. |
| Nicht abbildbarer Typ (W8) | Ein Typ wie RAW oder FLTP macht die Schnittstelle dieses Bausteins unbrauchbar. Der Fehler kommt beim Aufruf dieses Bausteins, mit dem Grund aus `ddic.rs`. Andere Bausteine sind nicht betroffen. | Festlegung. Unit-Test `interface_from_ddic_reports_an_unsupported_type_with_its_reason`. Der Fehler gilt für den ganzen Baustein, nicht für den einzelnen Parameter (offen). |
| Unbekannter Parameter (W9) | Wie R5: Ein Name, den die Ordner-Schnittstelle nicht kennt, ist ein Übersetzungsfehler. | Fall `m52_error_remote_param_unknown`. |
| Zeilenprüfung (W10) | Der Abgleich der Zeile folgt R20 bis R24, nur mit der Struktur aus dem Ordner. Die Zeile `DFIES` hat 49 Komponenten (37 CHAR, 12 NUMC). | Fall `m52_remote_ddic_offline` (Zeile vollständig). Fall `m52_error_remote_ddic_row_extra_component` (Komponente `ZUSATZ` gibt es nicht). |
| Ohne Verbindung (W11) | Die Übersetzung mit Ordner-Schnittstelle öffnet keine Verbindung. Der Akzeptanzfall läuft ohne Feature `rfc` und ohne `ABAPC_RFC_DESTINATION`. Der Aufruf steht in einem Zweig `IF 1 = 2`, damit der Lauf keinen Aufruf braucht. | Belegt: `m52_remote_ddic_offline` ist im Standardlauf grün. Die Ausgabe `translated without a system` ist eine eigene Vorgabe des Falls (der Zweig läuft nie, die Zeile wird nach dem `ENDIF` geschrieben). |
| Testdateien (W12) | `m52_*/ddic/ddif_fieldinfo.fugr.xml` (DDIF_FIELDINFO_GET) und `dfies.tabl.xml` (DFIES) sind aus der Messung in FR-030 erzeugt. Die Feldliste von DFIES (49 Komponenten) steht in der Meldung des Übersetzers gegen die Destination und ist vollständig übernommen. Die Typnamen der Parameter (`ZRFC_*`) sind Testnamen und nicht gemessen. `UCLEN` (BYTE), `LINES_DESCR` (TABLE) und `FIXED_VALUES` (TABLES) fehlen, weil ihr Typ nicht abbildbar oder nicht gemessen ist. | Belegt: Feldliste und Schnittstelle in FR-030 (Messung Schritt 1). Nicht belegt: Typnamen und vollständige Parameterliste. Gegen das System nicht nachgeprüft (siehe offen). |
| Ausnahmen (W13) | Die Ausnahmen des Bausteins stehen in der Datei. Die Namen werden nicht gegen `EXCEPTIONS` geprüft, wie in 5v. | Festlegung, unverändert gegenüber R10 bis R12. |
| Pflichtangabe (W14) | `OPTIONAL` steht in der Datei, wird aber nicht geprüft (wie R5a). | 5v, R5a. |
| Quelle der Typen (W15) | Die Typen der Schnittstelle löst der Typ-Katalog (`types/`, FR-031 Stufe 2) auf, aus den DDIC-Daten, die der Projektlader schon gelesen hat. Meldungen und Prüfregeln bleiben gleich. Steht ein Name als Datenelement und als Struktur im Ordner, nimmt der Katalog die Struktur; der bisherige Skalarweg nahm das Datenelement. Der Fall ist offen (FR-031, O4). | Festlegung (Auftrag, FR-031 Stufe 2). Die Akzeptanzfälle `m52_*` und die übrigen `m42_*`, `m45_*`, `m47_*` bleiben unverändert grün. |

Akzeptanzfälle (Präfix `m52_`): `m52_remote_ddic_offline` (Übersetzung ohne System, Lauf gibt den Text aus),
`m52_error_remote_ddic_row_missing` (W7, Zeilentyp fehlt), `m52_error_remote_ddic_row_extra_component` (W10, Komponente
unbekannt), `m52_error_remote_param_unknown` (W9). Unit-Tests: `rfc.rs` (`interface_from_ddic_*`), `project.rs`
(`remote_*`, `fugr_files_are_not_ddic_files_*`), `lower/function.rs` (`call_function_destination_takes_the_interface_from_the_ddic_folder`,
`call_function_destination_without_an_interface_in_the_folder_asks_the_system`,
`call_function_destination_reports_a_missing_type_of_the_folder_interface_at_the_call`).

Offen: Kontrolle der Feldliste und der Parameterliste gegen das System (die Destination war in dieser Umgebung nicht
erreichbar, siehe FR-030). Die echten Typnamen der Parameter. `UCLEN`, `LINES_DESCR` und `FIXED_VALUES`. Struktur mit
NUM-Komponenten als Argument (`DFIES_WA`): Strukturen mit Nicht-CHAR-Komponenten bleiben abgelehnt (R5c). Erzeugung der
Ordner-Dateien aus dem System (FR-030 Stufe 2) und dynamische Typen zur Laufzeit (Stufe 3).

## 5x. `CREATE DATA` mit Typname (FR-032)

Umfang: `DATA dref TYPE REF TO data`, `CREATE DATA dref TYPE (name)` und `TYPE name`, `ASSIGN dref->* TO <fs>`,
`ASSIGN COMPONENT` mit Name oder Position aus einer Variablen. Festlegung des Nutzers: voll dynamisch (Speicher und
Beschreibung entstehen zur Laufzeit) und fangbare Ausnahme bei unbekanntem Namen.

| Thema | Festlegung | Beleg |
|---|---|---|
| Typquelle (D1) | Eingebaute Typen `c`, `n` (Länge 1), `d`, `t`, `i`, `p` (15 Stellen, 0 Nachkommastellen), `string`. Danach die Typinformation der Laufzeit: eingebettete Typtabelle, dann der DDIC-Ordner aus `[ddic]` der Konfiguration (FR-030, Stufe 3b). Ein Typ muss zur Übersetzungszeit nicht bekannt sein. | Festlegung (FR-032). Fälle `m54_create_data_builtin`, `m54_create_data_ddic`, Test `create_data_tests.rs` (Typen nur im Ordner). |
| Name (D2) | Ohne Rücksicht auf Groß- und Kleinschreibung, nachgestellte Leerzeichen zählen nicht. Literal, `c`-Feld oder `string`. | Annahme A1, nicht gegen SAP geprüft. Fall `m54_create_data_builtin` (`'string'` klein). |
| Unbekannter Name (D3) | Ausnahme `CX_SY_CREATE_DATA_ERROR` (Oberklasse `CX_SY_CREATE_ERROR`, darüber extern `CX_DYNAMIC_CHECK`). Die Referenz bleibt unverändert. Ungefangen: `UNCAUGHT_EXCEPTION`. Die Klassen legt der Übersetzer nur an, wenn das Programm `CREATE DATA` enthält und sie nicht selbst definiert. | Festlegung des Nutzers. Fälle `m54_create_data_builtin` (gefangen, `dref` unverändert), `m54_create_data_uncaught`. |
| Nicht anlegbar (D4) | INT1/INT2/INT8 aus dem Ordner, Fehler der Typquelle: Laufzeitfehler `CREATE DATA for type '…' failed: …`. Statisch (`TYPE name`): ein unbekannter Name ist ein Übersetzungsfehler `Type '…' is not defined`. Tabellentypen siehe D14, Programmtypen D17. | Festlegung. Fall `m54_error_create_data_unknown_type`. |
| Speicher (D5) | Wie im Codegen: Zeichen 2 Bytes, `i` 4 Bytes, `p` `Stellen / 2 + 1` Bytes, `string` ein Handle, Strukturen gepackt. Initialwert wie bei der Deklaration (FR-020). | Unit-Tests `layout_is_packed_like_the_codegen`, `initial_values_are_the_ones_of_the_codegen` (`abap-rt/src/dynamic.rs`). |
| `ASSIGN dref->*` (D6) | An ein Feldsymbol ohne Typ: Zeiger und Laufzeit-Tag. An ein typisiertes Feldsymbol: Prüfung des Aufbaus zur Laufzeit, sonst Laufzeitfehler `CASTING`. Initiale Referenz: `SY-SUBRC` 4, das Feldsymbol bleibt. | Annahme A2 für die initiale Referenz. Fälle `m54_create_data_deref_initial`, `m54_create_data_casting`, `m54_create_data_ddic` (`<head> TYPE zt_head`). |
| Anweisungen (D7) | Für Daten mit Laufzeit-Tag wählt das Programm den Zweig eines Typs mit gleichem Aufbau (eingebaute Typen, deklarierte Typen, DDIC-Typen des Projekts, Komponenten). Es gelten die Umwandlungsregeln des Codegens. `WRITE <fs>` und `CLEAR <fs>` gehen auch ohne gleichen Typ. Ohne gleichen Typ, oder wenn der Codegen die Anweisung für den gleichen Typ nicht übersetzt: Regeln der Laufzeit (D10 bis D13). | Festlegung. Test `create_data_tests.rs` (`CHAR 37`, `NUMC 6`, `DEC 9,3`). |
| Zweig ohne Übersetzung (D8) | Ist eine Anweisung mit Feldsymbol ohne Typ für einen Typ der Typwelt nicht übersetzbar (zum Beispiel Text an `i`), endet dieser Zweig zur Laufzeit mit einem Fehler. Ist sie für keinen Typ übersetzbar, bleibt es beim Übersetzungsfehler. Das gilt auch für Feldsymbole ohne `CREATE DATA` (vorher war jeder solche Zweig ein Übersetzungsfehler). | Unit-Tests `statement_invalid_for_one_type_of_the_field_symbol_compiles`, `statement_invalid_for_every_type_stays_a_compile_error` (`codegen/create_data.rs`). Fall `m54_create_data_component`. |
| `ASSIGN COMPONENT` (D9) | Name (ohne Rücksicht auf Groß- und Kleinschreibung) oder Position aus Literal oder Variable. Position 0 ist die ganze Struktur. Nicht gefunden: `SY-SUBRC` 4. Mit Laufzeit-Struktur über die Laufzeit, mit fester Struktur über den Codegen. Ein Feldsymbol ohne Typ bekommt den Typ der Komponente. | Annahme A3 für Position 0. Fälle `m54_create_data_component`, `m54_create_data_ddic`. |
| Lesen ohne gleichen Typ (D10) | Das Feldsymbol wird zu Beginn der Anweisung gelesen: `i` als ganze Zahl, `p` als Zahl, `c`, `n`, `d`, `t`, `string` als String (`c` ohne nachgestellte Leerzeichen). Ist die Anweisung damit nicht übersetzbar (zum Beispiel `<c> + 1`), wird Text als Zahl gelesen; Text, der keine Zahl ist, ergibt den Laufzeitfehler `'…' cannot be interpreted as a number`. Eine Anweisung im Rumpf von `IF` oder `CASE` liest neu. `WHILE` und `LOOP` mit einem solchen Feldsymbol: Laufzeitfehler `statement not supported for data of type … created by CREATE DATA`. | Festlegung (FR-032, Stufe 2). Test `create_data_tests.rs`. |
| Zuweisung ohne gleichen Typ (D11) | `<fs> = wert` schreibt über die Umwandlungsregeln der Laufzeit (`abap-rt/src/dyn_convert.rs`). Quelle `i`, `p`, Text; Ziel `c`, `n`, `d`, `t`, `i`, `p`, `string`. Text nach `c`, `d`, `t`: linksbündig, gekürzt oder mit Leerzeichen aufgefüllt. Nach `n`: nur die Ziffern (aus Zahlen der Betrag, `p` gerundet), rechtsbündig, links mit Nullen aufgefüllt oder abgeschnitten. Nach `i` und `p`: kaufmännisch gerundet; Text mit Vorzeichen vor oder nach den Ziffern, nur Leerzeichen ist 0. `i` nach `c`: Regel aus FR-004. `i` nach `t`: Sekunden seit Mitternacht. Zahl nach `d`, Datum oder Zeit nach Zahl: Laufzeitfehler (nicht umgesetzt). Überlauf: Laufzeitfehler. | ABAP-Umwandlungsregeln; Annahmen A4 bis A6 in FR-032. Unit-Tests in `abap-rt/src/dyn_convert.rs`. |
| Zahl nach `c` (D12) | `p` nach `c`: rechtsbündig mit Dezimalpunkt, letzte Stelle `-` oder Leerzeichen. Reicht die Länge nicht, werden Nachkommastellen kaufmännisch gerundet, danach Überlauf. | Annahme A4 in FR-032. Unit-Test `char_target`. |
| Zahl nach `string` (D13) | `i` und `p` nach `string`: ohne führende Leerzeichen, letzte Stelle `-` oder Leerzeichen (`5` ergibt `'5 '`). Gilt auch, wenn der Codegen die Zuweisung für `string` nicht übersetzt. | Annahme A5 in FR-032. Fall `m54_create_data_convert`. |
| Tabellen (D14) | `CREATE DATA dref TYPE [STANDARD] TABLE OF name` und `TYPE [STANDARD] TABLE OF (name)` legen eine Standardtabelle mit dem Zeilentyp `name` an; ein DDIC-Tabellentyp als Name ebenso (statisch und dynamisch). Unbekannter Zeilentyp: `CX_SY_CREATE_DATA_ERROR`. Speicher: ein Handle wie bei `DATA ... TYPE TABLE OF`. | Festlegung (FR-032, Stufe 2). Fall `m54_create_data_table`. |
| Tabelle im Feldsymbol (D15) | `LOOP AT <t> ASSIGNING <r>` und `READ TABLE <t> INDEX i ASSIGNING <r>` geben `<r>` das Laufzeit-Tag des Zeilentyps (`READ`: nicht gefunden `SY-SUBRC` 4). `LOOP AT <t> INTO wa`: `wa` muss den Aufbau der Zeile haben, sonst Laufzeitfehler `CASTING`. `APPEND wert TO <t>` und `APPEND INITIAL LINE TO <t>`: Struktur gleichen Aufbaus als Ganzes, elementare Werte nach D11. `DESCRIBE TABLE <t> LINES n`, `lines( <t> )`, `CLEAR <t>` (Zeilen entfernen). `LOOP ... WHERE` auf solche Tabellen: Übersetzungsfehler (nicht umgesetzt). | Festlegung (FR-032, Stufe 2). Fall `m54_create_data_table`. |
| Feldsymbol ohne Typ als Zeile (D16) | `LOOP AT itab ASSIGNING <r>` und `READ TABLE itab ... ASSIGNING <r>` mit festem Tabellentyp und `<r>` ohne Typ: `<r>` bekommt den Zeilentyp (vorher Übersetzungsfehler). Der Verteiler sucht Feldsymbole ohne Typ bei Anweisungen mit Rumpf (`IF`, `CASE`, `DO`, `WHILE`, `LOOP`, `TRY`) nur im Kopf; die Anweisungen im Rumpf werden einzeln verteilt. | Festlegung (FR-032, Stufe 2). Unit-Tests `loop_and_read_into_an_untyped_field_symbol_compile`, `loop_over_a_dynamic_table_with_other_field_symbols_in_the_body_compiles`. |

| Programmtypen (D17) | `CREATE DATA dref TYPE ty` mit einem Typ aus `TYPES` und `CREATE DATA dref LIKE dobj`: Typ zur Übersetzungszeit, die Laufzeit baut das Datenobjekt aus seiner Beschreibung. Dynamisch (`TYPE (name)`) findet die Laufzeit Programmtypen vor DDIC-Typen; Namen ohne Rücksicht auf Groß- und Kleinschreibung, Typen von Klassen als `KLASSE=>TYP`. Klassen und Interfaces selbst sind keine Typnamen für `CREATE DATA`. | Festlegung (FR-032, Stufe 2). Fall `m54_create_data_program_types`. |
| `LENGTH` und `DECIMALS` (D18) | `TYPE c|n|p LENGTH len [DECIMALS dec]` und `TYPE (name) LENGTH len ...`: Länge und Nachkommastellen dürfen Variablen sein und werden zur Laufzeit ausgewertet. `c`, `n`: Länge 1 bis 262143; `p`: 1 bis 16 Bytes (Stellen `2 × Länge − 1`), Nachkommastellen höchstens so viele wie Stellen. Ohne `LENGTH` gilt die Standardlänge (`c`, `n` 1, `p` 8). Andere Typen mit `LENGTH`/`DECIMALS` oder ungültige Werte: `CX_SY_CREATE_DATA_ERROR`. `TABLE OF` mit `LENGTH`: Übersetzungsfehler (nicht umgesetzt). | ABAP-Regeln für generische eingebaute Typen; Fall `m54_create_data_program_types`, Unit-Test `sized_builtin_types`. |
| `TYPE REF TO` (D19) | `CREATE DATA dref TYPE REF TO klasse|interface|data` legt eine initiale Referenz an. Über ein Feldsymbol (typisiert oder ohne Typ) lässt sie sich setzen und lesen. | Festlegung (FR-032, Stufe 2). Fall `m54_create_data_program_types`. |

| Zugriff über Datenreferenzen (D20) | `dref->*` und `dref->komp` (auch `dref->a-b`) sind in jeder Anweisung als Operand und als Ziel erlaubt, `<fs>-komp` auch bei Feldsymbolen ohne Typ. Der Zugriff wird vor der Anweisung aufgelöst und lässt `SY-SUBRC` unverändert. Im Kopf von `IF`, `LOOP`, `WHILE`, `CASE` gilt die Auflösung einmal vor dem Block; bei `WHILE` wird eine im Rumpf neu gesetzte Referenz also nicht gesehen. In `ELSEIF` ist der Zugriff ein Übersetzungsfehler. In String-Templates ist er nicht umgesetzt. | Festlegung (FR-032, Stufe 2, Teil 4). Fall `m54_create_data_dref`. |
| Initiale Datenreferenz (D21) | Zugriff `dref->*` oder `dref->komp` mit initialer Referenz: Laufzeitfehler `data reference is not set (DATREF_NOT_ASSIGNED)`. `ASSIGN dref->* TO <fs>` bleibt bei `SY-SUBRC` 4 (A2). | Im System geprüft: ST22 zeigt für ein Programm mit `dref->*` auf eine initiale Referenz den Laufzeitfehler `DATREF_NOT_ASSIGNED` (Programm `ZPJL_LANG_TEST`, 03.12.2026). Der Text der Meldung unserer Laufzeit folgt dem Namen. Fall `m54_runtime_dref_initial`. |
| Fehlende Komponente (D22) | `dref->komp` oder `<fs>-komp` (Feldsymbol ohne Typ), wenn das Datenobjekt die Komponente nicht hat: Laufzeitfehler `component does not exist in the referenced data object`. | Festlegung. In ABAP ist der Zugriff auf Komponenten bei generischem Typ ein Syntaxfehler; hier wird er zur Laufzeit geprüft. Fall `m54_runtime_dref_component`. |
| Referenzen setzen (D23) | `GET REFERENCE OF dobj INTO dref` und `dref = REF #( dobj )` (auch `REF data( dobj )`) mit `dref TYPE REF TO data`: Referenz auf `dobj` mit dessen Typ; `dobj` ist ein Name (Variable, Komponente, Feldsymbol). `dref2 = dref` kopiert die Referenz, `CLEAR dref` macht sie initial. `IS BOUND` und `IS INITIAL` prüfen, ob die Referenz gesetzt ist. Eine Referenz auf lokale Daten einer Routine gilt nach deren Ende nicht mehr; das wird nicht geprüft. Andere Ziele bei `GET REFERENCE` bleiben externe Operation. | Festlegung (FR-032, Stufe 2, Teil 4). Fall `m54_create_data_dref`. |
| `CATCH cx_root` (D24) | `CX_ROOT` fängt jede Ausnahme, auch die eingebauten (`CX_SY_CREATE_DATA_ERROR`). | ABAP: Wurzel aller Ausnahmeklassen. Fall `m54_create_data_dref`. |
| `p` in `DATA` und `TYPES` (D26) | `p`, `p LENGTH n`, `p DECIMALS d` und `p LENGTH n DECIMALS d` sind gepackte Zahlen. Länge in Bytes (1 bis 16, Standard 8), Stellen `2 · Länge − 1`, Nachkommastellen höchstens so viele wie Stellen (Standard 0). Vorher wurde `p` als `i` übersetzt. Text an ein gepacktes Feld ist weiter ein Übersetzungsfehler. | ABAP-Standard für `p` und die Stellenregel des DDIC-Typs DEC; Fall `m54_create_data_packed_decl`. |
| Mehrere Feldsymbole ohne Typ (D25) | Eine Anweisung darf mehrere Feldsymbole ohne Typ enthalten (vorher Übersetzungsfehler „multiple dynamic field symbols“). Der Typ wird eines nach dem anderen festgelegt, das Ziel einer Zuweisung zuletzt. Der Code wächst mit dem Produkt der Typzahlen. | Festlegung (FR-032, Stufe 2, Teil 4). Fall `m54_create_data_dref` (`x = dref->a * dref->a`, `<r>-a = <r>-a + 1`). |

## 5y. Kommandozeilenargumente (`SY-ARGC`, `SY-ARG0` bis `SY-ARG9`)

- `SY-ARGC` (`TYPE i`) ist die Anzahl der Argumente nach dem Programmnamen. Ohne Argumente ist es 0.
- `SY-ARG0` bis `SY-ARG9` (`TYPE c LENGTH 255`) enthalten das Argument mit der Nummer 0 bis 9. Argument 0 ist das
  erste Argument nach dem Programmnamen. Fehlt ein Argument, ist das Feld leer (Leerzeichen).
- Ein Argument, das länger als 255 Zeichen ist, wird abgeschnitten. Mit mehr als zehn Argumenten zählt `SY-ARGC` alle,
  die Felder erreichen nur die ersten zehn.
- Die Argumente werden als UTF-16 übergeben, eine Einheit je Zeichen. Ungültige Bytes im Betriebssystem ersetzt die
  Laufzeit.
- Der Prolog von `main` füllt die Felder, bevor das Programm läuft (`abap_rt::args`).

| Fall | Erwartung | Beleg |
|------|-----------|-------|
| Ohne Argumente | `SY-ARGC` 0, `SY-ARG0` und `SY-ARG9` leer | `m55_sy_args_default` |
| Werte mit Argumenten | Wert, abgeschnitten und aufgefüllt, Umlaute | Unit-Tests in `abap-rt/src/args.rs` |

**Festlegung des Projekts**: Die Felder `SY-ARGC` und `SY-ARG0` bis `SY-ARG9` gibt es im SAP-Standard nicht in dieser
Form. Die Namen und die Länge sind eine Vorgabe des Projekts. Die Zuordnung (Argument 0 ist das erste Argument nach dem
Programmnamen) ist eine Festlegung und nicht aus dem Standard belegt.

## 5z. Ganzzahlen INT1, INT2, INT8 und Rechnung in 64 Bit (FR-012, Stufe 1)

Die Typen `TYPE int1`, `TYPE int2` und `TYPE int8` sind im Programm nutzbar. Die Rechnung folgt einer Festlegung des
Projekts, die vom ABAP-Standard abweicht. Der Nutzer hat sie ausdrücklich zugelassen: Die ABAP-Kompatibilität muss nicht
vollständig sein, sinnvolle Erweiterungen sind gewollt.

| Thema | Festlegung | Beleg |
|-------|------------|-------|
| Rechnung | Alle Ganzzahl-Ausdrücke rechnen in 64 Bit. Auch Zwischenergebnisse über den Bereich von `TYPE i` hinaus sind erlaubt. | `m60c_int_intermediate_64`: `100000 * 100000 / 100000` ergibt `100000` |
| Überlauf der Rechnung | Überlauf bei Addition, Subtraktion, Multiplikation und Negation der 64-Bit-Rechnung bricht mit `arithmetic overflow` ab. Dasselbe gilt für `MIN / -1`. | Laufzeitfehler, nicht still |
| Bereichsprüfung beim Speichern | Vor dem Schreiben in ein Ziel prüft das Programm den Bereich des Ziels. `TYPE i`: -2147483648 bis 2147483647. `INT1`: 0 bis 255. `INT2`: -32768 bis 32767. `INT8`: volle 64-Bit-Spanne (ohne Prüfung). Außerhalb des Bereichs bricht das Programm mit `arithmetic overflow` ab. | `m10_int_overflow`, `m60b_int1_overflow` |
| Speicherbreite | `INT1` 1 Byte, `INT2` 2 Bytes, `INT8` 8 Bytes. Beim Lesen ist `INT1` vorzeichenlos, `INT2` und `INT8` haben ein Vorzeichen. | `m60_int_widths` |
| Division | Kaufmännische Rundung (Hälfte von Null weg) wie bisher, auch im 64-Bit-Bereich ohne Verdopplung, die überlaufen könnte. Die Division ganzzahlig (`DIV`) schneidet zur Null hin ab. `MOD` mit `-1` ergibt `0`. | `m10b_int_division_zero`, `m60c_int_intermediate_64` |
| DO-Anzahl | Die Anzahl von `DO n TIMES` muss in `TYPE i` passen. Größere Werte brechen ab. | `m2_nested_do` |

**Noch nicht umgesetzt**:

- Ausgabe mit `WRITE` für `INT1`, `INT2` und `INT8`: Das Format ist offen. Die Ausgabe von `TYPE i` gilt bisher. Ein
  Zwischenwert über den Bereich von `TYPE i` hinaus wird vollständig ausgegeben (`WRITE / 100000 * 100000.` druckt
  `10000000000`). Ob das dem Standard entspricht, ist nicht gegen SAP geprüft. Die Probe auf dem System `h20`
  (`scratchpad/probe/zprobe_int_raw.abap`) ist ausstehend.
- Ausnahmeklasse beim Überlauf: Der Laufzeitfehler ist ein Abbruch, keine ABAP-Ausnahme. Die Klasse
  `CX_SY_CONVERSION_OVERFLOW` wäre die Entsprechung im Standard. Das ist nicht umgesetzt und nicht belegt.
- DDIC-Komponenten `INT1`, `INT2` und `INT8` haben im Layout die Länge 3, 5 und 19 Stellen (DDIC-LENG, auf `h20` über
  DD04L gemessen; FR-031, O8). Das Programm kann einen solchen Typ noch nicht führen, deshalb bleibt ein Feld dieses Typs
  im Programm abgewiesen (`m25_error_int2_component`). Der Initialwert als Text ist wie bei `INT4` nicht definiert. RFC
  übergibt diese Typen nicht (Abweisung in `rfc.rs`).
- Die Ausgabe eines Zwischenwerts als Zeichenfeld (`n`, `c`) und die Umwandlung nach DEC nutzen die 64-Bit-Werte. Das
  ist nicht gegen SAP geprüft.

## 5z-2. Bytetypen `x` und `xstring` (FR-014, Stufe 1)

Im Programm gibt es `TYPE x` (1 Byte), `TYPE x LENGTH n` und `TYPE xstring`, sowie das Byteliteral `X'FF01'`. Die
Festlegungen stehen hier. Sie sind nicht gegen ein SAP-System gemessen, außer wo „belegt“ steht.

| Thema | Festlegung | Beleg |
|-------|------------|-------|
| Initialwert `x` | Nullbytes über die ganze Länge. | `m61_bytes_basic` (`IS INITIAL`, `CLEAR`) |
| Initialwert `xstring` | leer; `IS INITIAL` ist wahr, wenn die Länge 0 ist. | `m61_bytes_basic` |
| Literal | `X'…'` mit Hexziffern in Paaren, Groß- oder Kleinbuchstaben. Ungerade Anzahl ist ein Übersetzungsfehler. | `m61c_error_bad_hex_literal` |
| Zuweisung `x` ← `x` oder `xstring` | Rechts abschneiden, rechts mit `X'00'` auffüllen. | `m61_bytes_basic` (`X'FF01'` → `FF010000` → `AABB`) |
| Zuweisung `xstring` ← `x` | Die Bytes des Bytefelds werden vollständig übernommen, ohne Auffüllung. | `m61_bytes_basic` |
| Vergleich | Die kürzere Seite wird rechts mit `X'00'` aufgefüllt, dann byteweise. Gilt für `x` und `xstring` gleich. | `m61_bytes_basic` (`X'AABB'` = `AABB`) |
| Ausgabe `WRITE` | Je Byte zwei Großbuchstaben, ohne Trennzeichen. | `m61_bytes_basic` |
| `xstrlen( x )` | Länge in Bytes, für `x` die feste Länge. | `m61_bytes_basic` |
| Zeichen ↔ Bytes | Abgewiesen, Übersetzungsfehler „not supported yet“. Die Regel der Konvertierung ist nicht belegt; die Probe auf `h20` (`zprobe_int_raw.abap`) hat sie noch nicht beantwortet. | `m61b_error_byte_from_char` |
| Zahl ↔ Bytes, String ↔ Bytes | Abgewiesen, „not supported yet“. | Codegen, Zuweisung |

### Stufe 2: DDIC-Typ `RAW n`

| Thema | Festlegung | Beleg |
|-------|------------|-------|
| DDIC-Abbildung | `DATATYPE RAW` mit `LENG` in Bytes; Abbild `AbapType::Raw(n)`, im Programm `Ty::Bytes(n)` wie `x LENGTH n`. | `DATATYPE RAW`, `LENG 000016` am Datenelement GUID_16 auf `h20` (`ddic-fetch`); Test `m61d_ddic_raw` |
| Länge in der flachen Struktur | Ein Byte zählt wie ein Zeichen. Festlegung für das Layout, nicht gegen die Datenbank gemessen. | `raw_element_resolves_to_bytes_with_its_length` |
| Initialwert | `n` Nullbytes. | `m61d_ddic_raw` (`IS INITIAL`, `CLEAR`) |
| Dynpro | Kein Dynpro-Typ. Im Dynpro gilt `FieldType::Other`, wie bei fehlender Zuordnung. Bytefelder im Dynpro sind offen. | Festlegung, nicht belegt |
| Dynamische Beschreibung (`TypeDesc`) | Nicht abgebildet (wie INT1, INT2, INT8). | Code in `typeinfo.rs` |
| Remote-Parameter und Strukturkomponenten | Abgewiesen: „has type RAW(n), which is not supported yet“. Der Byte-Transfer ist in FR-023 nicht umgesetzt. | `interface_from_ddic_reports_an_unsupported_type_with_its_reason` |

**Nicht belegt, bleibt abgewiesen**: `XSTRING` und `RAWSTRING` als DDIC-Typ. Auf `h20` schlug die Abfrage der
Funktionsschnittstelle für `GUID_CREATE` mit `Number:000` fehl. Für `SCMS_XSTRING_TO_BINARY` und
`SCMS_BINARY_TO_XSTRING` kam ein Abbruch im System (`DO 410 XSTRING`). Die Ursache ist nicht geklärt. Der DDIC-Typ
für variable Bytes heißt in SAP `RAWSTRING`. Sein Kürzel in `DD04V` ist nicht auf `h20` gemessen.

**Noch nicht umgesetzt**: `RAWSTRING` und `XSTRING` als DDIC-Typ. Ebenso die Datenbankabbildung (Datei-Adapter und
SQLite) und die Konvertierung zwischen Zeichen und Bytes. Bytetypen in Dynpros sind nicht festgelegt.

## 6. Ausgabe

- `WRITE` schreibt Felder hintereinander auf dieselbe Zeile. `/` beginnt eine neue Zeile
  (`m7_write_appends_same_line`, `m7_write_slash_*`). Ein Ende ohne Zeilenumbruch ist in
  `m7_write_no_trailing_for_empty` festgelegt.
- Ganze Zahlen werden rechtsbündig in 10 Stellen ausgegeben (`abap-rt/src/lib.rs`, `abap_rt_write_int`;
  belegt: `m1_write_int`). Negative Zahlen haben das Minuszeichen danach und damit 11 Zeichen. Das
  Alignment zwischen Feldern kommt über die Tabs (Abschnitt 7, Punkt 2).
  Die Breite 10 ist eine Projektfestlegung (Abschnitt 7, Punkt 2).
- Die Zuweisung einer ganzen Zahl (`TYPE i`) an ein Zeichenfeld ist keine Ausgabe mit `WRITE`. Sie bildet das
  Verhalten des SAP-Systems nach (S/4HANA 2025, Kernel 916): Ziffern rechtsbündig, Vorzeichen am Ende
  (Leerzeichen oder `-`), bei Überlauf `*` vorne. Kein Fehler, kein Laufzeitabbruch. Die Regel mit allen Beispielen
  steht in FR-004.
- Zeichenfelder werden mit ihrer vollen Länge ausgegeben, inklusive Auffüllung. Strings ohne Auffüllung
  (`m3_write_string_no_pad`).
- `m7_write_chain_slash` erwartet bei `WRITE: 'a', 'b', / 'c'.` eine Ausgabe mit Tabulatoren zwischen
  den Feldern. Das ist eine Projektfestlegung (Abschnitt 7, Punkt 3), kein ABAP-Standard.

## 7. Eigene Festlegungen, die nicht unbedingt mit dem SAP Standard übereinstimmen
1. **Breite der Ganzzahl-Ausgabe**: `WRITE` gibt eine ganze Zahl (`TYPE i`) rechtsbündig in 10 Stellen aus.
   Negative Zahlen bekommen das Minuszeichen danach, dadurch sind sie 11 Zeichen breit. Positive Zahlen
   bleiben bei 10 Zeichen. Nach Angabe des Nutzers entspricht das der Ausgabe im SAP-System.
2. **Tabulatoren bei `WRITE`**: Zwischen zwei Feldern steht die Folge Tabulator, Leerzeichen, Tabulator.
3. **Ganzzahl-Überlauf und Division durch 0**: Der Compiler bricht mit Exit-Code 1 ab und schreibt eine
   Meldung auf stderr (`m10_int_overflow`, `m10b_int_division_zero`). ABAP würde hier einen Laufzeitfehler
   mit Ausnahmeklasse auslösen. Die Meldung ist eine Vereinfachung und keine Nachbildung des Dumps.
4. Dynpros sind umgesetzt: `.dynp`-Layout, PBO/PAI, Wertehilfe `PROCESS ON VALUE-REQUEST`, Modalfenster
  (Akzeptanzfälle `m11_dynpro_*` bis `m15_dynpro_*`). Die Terminal-Simulation läuft mit `crossterm` in
  `abap-rt`. Die Spezifikation steht in `doc/dynpro-spezifikation.md`.
5. **FORM-Tabellenparameter** (`FORM f USING it TYPE TABLE OF ...`) sind aktiv. Der Parser für FORM und Methoden
   ist derselbe. Der Auftrag nannte nur Methodenparameter (`m18_table_form_param`).
6. **Tabellenargument nur als Variable**: Ein Ausdruck wie `o->get( )` als Tabellenargument wird mit
   `Internal table argument must be a variable (not supported yet)` abgewiesen, weil der Zeilentyp eines
   Ausdrucks nicht geprüft werden kann.
7. **Typprüfung der Tabellen nur über den Zeilentyp**: Der Zeilentyp muss gleich sein (sonst
   `Type does not match formal parameter`). Die Tabellenart (`STANDARD`, `SORTED`, `HASHED`) und die
   Schlüsselangaben werden nicht geprüft. Nach der Doku wäre `STANDARD` an `SORTED` ein Syntaxfehler.
   Das ist nicht umgesetzt.
8. **EXPORTING-Tabellen werden beim Aufruf nicht geleert**: Der Aktualparameter wird per Referenz übergeben
   und behält seinen Inhalt. Die Doku-Auskunft stützt das nur teilweise (Forum, Blog und ein Ausschnitt).
   Kein Akzeptanzfall hängt daran.
9. **Schreibschutz für IMPORTING**: Eine Zuweisung an einen IMPORTING-Parameter (Skalar oder Tabelle) ist ein
   Übersetzungsfehler. Erkannt werden Zuweisungen, `CLEAR`, `APPEND`, `READ TABLE ... INTO`, `LOOP ... INTO`,
   `DESCRIBE`, `SELECT`-Ziele, `CREATE OBJECT`, `RECEIVING` und `CHANGING`-Argumente. Ein Schreiben über ein
   Feldsymbol (`LOOP ... ASSIGNING`) wird nicht erkannt. Ob der Speicher beim Aliasing (globale Variable und
   IMPORTING zeigen auf dasselbe Objekt) geschützt sein müsste, ist nicht belegt und nicht geprüft.

**Lücken:**

- Die Semantik der Anweisungen ohne Akzeptanzfall (Abschnitt 5) ist nicht festgelegt.
- Für Ausnahmen gibt es kein Verhalten für nicht gefangene Ausnahmen, das über den Abbruch hinausgeht.
  Das ist nicht belegt.
