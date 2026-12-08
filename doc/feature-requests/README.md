# Feature-Requests an den Compiler

Stand: 2026-12-03. Hier stehen Funktionen, die echtes ABAP hat und `abapc` noch fehlen. Ein Request
entsteht, wenn ein Beispiel (poc-crm, poc-finance) an einer Lücke hängt. Die Umsetzung entscheidet der
Nutzer. Der Compiler wird nicht still erweitert.

## Index

| Nr                                                            | Titel                                                                                  | Beispiel                              | Status                                                                           |
| ------------------------------------------------------------- | -------------------------------------------------------------------------------------- | ------------------------------------- | -------------------------------------------------------------------------------- |
| [FR-001](FR-001-interfaces-und-factory.md)                    | Interfaces als Referenztyp, `CREATE OBJECT ... TYPE`, Factory für DAOs                 | poc-crm                               | umgesetzt (Stufe 1 Compiler, Stufe 2 Factory im Beispiel)                        |
| [FR-002](FR-002-tabellen-als-parameter.md)                    | Interne Tabellen als Methodenparameter und Klassenattribute                            | poc-crm                               | umgesetzt (Stufen 1 bis 3; Einschränkungen siehe FR-002)                         |
| [FR-003](FR-003-verkettete-aufrufe-und-komponentenzugriff.md) | Verkettete Methodenaufrufe, Komponentenzugriff auf Objektattribute                     | poc-crm                               | umgesetzt (Einschränkungen siehe FR-003)                                         |
| [FR-004](FR-004-zahl-in-zeichenfeld.md)                       | Zuweisung einer Zahl an ein Zeichenfeld (eigene Regel nach SAP-Testlauf, kein `WRITE`) | poc-crm                               | umgesetzt (Offenes siehe FR-004; Beispiel poc-crm nicht geändert)                |
| [FR-005](FR-005-konvertierungsroutinen.md)                    | Konvertierungsroutinen für Ausgabe und Eingabe (Domäne)                                | offen, Beispiel noch nicht untersucht | umgesetzt (Stufe 1: `ALPHA` bei `WRITE`; Stufe 2: Klasse mit statischen Methoden `output`/`input` bei `WRITE` und Dynpro, Fälle `m39_*`); offen: `RETURNING`-Typ belegen, Tabellenkontrolle, Strukturkomponenten; siehe FR-005 |

| [FR-006](FR-006-append-auf-objektattribut.md) | `APPEND` auf ein Tabellenattribut eines Objekts (stiller Laufzeitabbruch, Exit 78) | keines direkt (Mock-Prüfung) | umgesetzt (Fehlerfälle für Zeilentyp sind Projektfestlegung; siehe FR-006) |
| [FR-007](FR-007-ddic-typen-vollstaendig.md) | DDIC-Typen aus dem Paket vollständig als TYPE nutzen (Basistypen, INCLUDE, Tabellentypen) | keines direkt | umgesetzt (Stufen 1 und 2, Dynpro für Datenelemente; Einschränkungen siehe FR-007) |
| [FR-008](FR-008-typen-und-klassen-aus-dem-paket.md) | Typen, Konstanten und Klassen anderer Objekte des Pakets nutzen | keines direkt | Stufe 1 (Definitionen), Stufe 2 (Rümpfe, Methodenaufrufe, CREATE mit Konstruktor) und Stufe 3 (Zyklen über `TYPE REF TO`; Wertzyklen bleiben Fehler) umgesetzt |
| [FR-009](FR-009-mehrere-pakete-als-quelle.md) | Mehrere Pakete als Quelle für Typen und Klassen | keines direkt | Stufe 1 umgesetzt (`--source`, DDIC und Klassendefinitionen); Stufe 2 (Bibliotheks-JSON) offen |
| [FR-010](FR-010-unbekannte-typnamen-melden.md) | Unbekannte Typnamen als Übersetzungsfehler melden (stiller Fehler) | keines direkt | umgesetzt |
| [FR-012](FR-012-ganzzahlen-int1-int2-int8.md) | Ganzzahltypen INT1, INT2, INT8 (und B-6: Programmtypen `int1`, `int2`, `int8` nicht mehr still als `i`) | keines direkt | offen |
| [FR-013](FR-013-gleitkomma-fltp.md) | Gleitkommatyp FLTP | keines direkt | offen |
| [FR-014](FR-014-bytetypen-raw-rawstring-xstring.md) | Bytetypen RAW, RAWSTRING, XSTRING | keines direkt | offen |
| [FR-015](FR-015-waehrung-und-menge-curr-quan.md) | Währungs- und Mengenfelder CURR und QUAN (Referenzfeld) | keines direkt | offen |
| [FR-016](FR-016-dec-in-text.md) | Gepackte Zahlen (DEC, `p`) in Zeichenketten umwandeln (String-Template, WRITE TO, Zuweisung an `c`) | poc-finance | offen |
| [FR-018](FR-018-aggregate-in-open-sql.md) | Aggregatfunktionen (SUM, COUNT, MIN, MAX) in Open SQL | cbam | offen (Beleg aus der Doku noch nicht geprüft) |
| [FR-019](FR-019-konstanten-mit-typ.md) | Konstanten übernehmen den deklarierten Typ (`CONSTANTS ... TYPE p ... VALUE '50.000'`) | cbam | offen (Beleg aus der Doku noch nicht geprüft) |
| [FR-020](FR-020-initialwerte-je-datentyp.md) | Initialwerte je Datentyp: `IS INITIAL` und Initialisierung nicht nur Leerzeichen (z. B. `n` mit `0000`) | cbam | umgesetzt (`n` `0`, `t` `000000`, `IS INITIAL` je Typ; offene Punkte siehe FR-020) |
| [FR-017](FR-017-dynpro-tabellenkontrolle.md) | Tabellenkontrolle im Dynpro (`CONTROLS ... TYPE TABLEVIEW`, `LOOP AT ... WITH CONTROL`), Stufe A | keines direkt (Dynpro, Phase 3) | umgesetzt (Stufe A; Fehler je Zeile und Stufe B offen, siehe FR-017) |
| [FR-011](FR-011-datum-initialwert.md) | Initialwert des Datumstyps `d` (DATS) wie in ABAP (`00000000` bei der Deklaration, nicht erst nach `CLEAR`) | poc-crm (`abschluss`) | umgesetzt |
| [FR-021](FR-021-funktionsbausteine.md) | Funktionsbausteine definieren und lokal aufrufen (`FUNCTION`/`ENDFUNCTION`, `CALL FUNCTION`, `EXCEPTIONS`) | keines direkt | umgesetzt (Stufe 1 und 2 `TABLES`, Abschnitt 5r; Stufe 3 offen) |
| [FR-022](FR-022-sql-dateiadapter.md) | SQL-Dateiadapter mit fester Satzdefinition aus `TABL` (UTF-8, LF, nur `SELECT` und `INSERT`) | keines direkt | umgesetzt (Stufe 1 und 2, Stand 2026-12-01); Stufe 3 offen |
| [FR-023](FR-023-remote-function-calls.md) | Remote Function Calls (`CALL FUNCTION … DESTINATION`) über den Wrapper `sapnwrfcsdk-rust` | keines direkt | Stufe 1 teilweise (Parsen, Prüfung von Destination und Baustein zur Übersetzungszeit mit Feature `rfc`); Blocker: Parameterbeschreibung nicht öffentlich im Wrapper; Laufzeit offen (Stand 2026-12-01, siehe FR-023) |
| [FR-024](FR-024-funktionsgruppe-als-klasse.md) | Funktionsgruppe wie eine Klasse mit statischen Methoden; TOP-Daten für alle Bausteine der Gruppe | keines direkt | umgesetzt (Stufe 1; schließt Abweichung 7 aus FR-021; Stufe 2 offen) |
| [FR-025](FR-025-dynamischer-funktionsaufruf.md) | Dynamischer Funktionsaufruf `CALL FUNCTION lv_name` (geschlossene Welt, Laufzeitfehler bei unbekanntem Namen) | keines direkt | umgesetzt (Stufe 1 und 2 mit TABLES; Abweichungen siehe FR-025; Abschnitte 5q und 5r) |
| [FR-026](FR-026-fugr-xml-schnittstelle.md) | Schnittstelle der Funktionsbausteine aus der FUGR-XML (`<gruppe>.fugr.xml`, Ausgabe von `fugrgen`) | keines direkt | umgesetzt (Stufe 1; `TABLES` seit FR-021 Stufe 2 übernommen, Regel 4 aufgehoben; A2 korrigiert durch FR-027) |
| [FR-027](FR-027-fugr-schnittstelle-und-deklarationen.md) | Festlegungen: OPTIONAL bei CHANGING, `MESSAGE-ID` im TOP-Include, `VALUE`/`LIKE`/`OCCURS` in Deklarationen, fehlendes UXX-Include, `others = 0` | keines direkt | umgesetzt (Stufe 1; Stufe 2 `VALUE(x)` mit Kopie-Semantik umgesetzt in FR-028) |
| [FR-028](FR-028-value-kopie-semantik.md) | Kopie-Semantik von `VALUE(x)` bei FORM, Methoden und Funktionsbausteinen (Kopie hinein, Zurückschreiben nur bei normalem Ende) | keines direkt | umgesetzt (Stufe 1 und 2, Abschnitte 5s und 5t; Festlegungen Q1 bis Q8 nicht gegen SAP geprüft) |
| [FR-029](FR-029-default-bei-funktionsbausteinen.md) | `DEFAULT` bei Parametern von Funktionsbausteinen (Altform und XML) | keines direkt | umgesetzt (Stufe 1, Literale, Abschnitt 5u; Konstanten und Namen offen; F4 `DEFAULT` ohne `OPTIONAL` ist Projektfestlegung, offen) |
| [FR-030](FR-030-ddic-xml-als-quelle.md) | DDIC-XML (abapGit) als einzige Typquelle, Erzeugung aus einem Zielsystem bei Bedarf | alle mit DDIC-Ordner | offen (Plan; DDIC-Daten werden eingecheckt, im bestehenden DDIC-Ordner) |
| [FR-031](FR-031-zentrales-typmodul.md) | Zentrales Typ-Modul im Compiler (`TypeSource`, Katalog mit Cache, Layout, Semantik), zunächst ohne Verdrahtung | keines direkt (Grundlage für FR-030) | Stufe 1 umgesetzt (losgelöst, `abap-compiler/src/types/`); Verdrahtung und Laufzeit offen (siehe FR-031) |
| [FR-032](FR-032-create-data-dynamisch.md) | `CREATE DATA dref TYPE (name)` voll dynamisch, `ASSIGN dref->*`, `ASSIGN COMPONENT` mit Variable, `CX_SY_CREATE_DATA_ERROR` | keines direkt | Stufe 1 umgesetzt (Abschnitt 5x, Fälle `m54_*`); Stufe 2 umgesetzt (Laufzeittypen ohne Gegenstück, Tabellen, Programmtypen und Zusätze, Datenreferenzen) |
| [FR-033](FR-033-interne-tabellen-aendern.md) | Interne Tabellen ändern, löschen, einfügen und gezielt lesen (`DELETE/INSERT/MODIFY ... INDEX`, `READ TABLE ... INDEX INTO`), `sy-tabix` in der PAI der Tabellenkontrolle | cbam (Listen mit Tabellenkontrolle) | teilweise umgesetzt: Index-Operationen und `READ ... INDEX INTO` (Fall `065_table_index_ops`); offen: `TRANSPORTING`, `sy-tabix` in der PAI, `WHERE`/Schlüsselformen |

Reihenfolge der Umsetzung (festgelegt vom Nutzer, 2026-11-28): FR-002, FR-003, FR-001, FR-004, FR-005.
FR-006 ist noch nicht eingeordnet; die Reihenfolge entscheidet der Nutzer.

## Beobachtete Fehler

Keine Funktionen, sondern Fehlverhalten des Compilers. Sie gehören nicht in die Feature-Liste, werden aber
hier festgehalten, bis sie behoben sind.

- **B-1 (stiller Absturz)**: `SELECT ... INTO TABLE <param>` mit einem `EXPORTING`-Tabellenparameter wird ohne
  Fehler übersetzt. Das Programm bricht zur Laufzeit mit `0xC0000005` ab. Reproduktion: Methode mit
  `EXPORTING et TYPE TABLE OF zkunde` und `SELECT * FROM zkunde INTO TABLE et ...`. Gehört zu FR-002.
  Status: behoben. Der Absturz tritt nicht mehr auf, weil FR-002 Stufe 2 `SELECT ... INTO TABLE` in
  Tabellenparameter unterstützt (Akzeptanzfall `m18_table_param_select`). Zuerst war der Fehler eine
  Abweisung (siehe FR-002). Die früheren Fehlerfälle `m17_error_table_*` sind durch die `m18_*`-Fälle ersetzt
  (Details in FR-002 und `doc/sprache.md`, Abschnitt 5b). FR-002 ist umgesetzt.
- **B-2 (LLVM-Fehler)**: `Basic Block in function 'abap_module_pai_...' does not have terminator` bei einer
  `IF`-Bedingung mit Methodenaufruf (`IF obj->methode( ) = 'X'.`) im Zweig eines `CASE` in einem Modul.
  Beobachtet in `m16_crm` beim Umbau, nicht isoliert. Der Workaround ist, den Rückgabewert vorher in eine
  Variable zu schreiben.
  Status: behoben (Fix-Art: Codegen-Fehlerbehandlung in `codegen/stmt.rs` und `codegen/mod.rs`. Ein Fehler in
  einer Bedingung lässt die Blöcke von `IF`/`CASE` nicht mehr offen, und der LLVM-Prüfer läuft nur ohne
  gemeldete Fehler). Testfälle: `m17_if_method_in_case` (Mechanismus, Ausgabe), `m17_error_if_condition_in_case`,
  Unit-Test `codegen::stmt::tests::failed_call_in_if_condition_inside_case_reports_only_the_source_error`.
  Die Ursache im ursprünglichen poc-crm-Stand ist nicht eindeutig belegt; der Auslöser ist im Repo nicht erhalten.
- **B-3 (unklare Meldung)**: Ein Parameter mit dem Typ `sy-ucomm` (Systemfeld) führt zu
  `Type does not match formal parameter: 'ok_code'`. Die Meldung nennt den Variablennamen, nicht den
  Parameter. Der Workaround ist `TYPE c LENGTH 70`.
  Status: behoben (Fix-Art: `TYPE sy-...` und `LIKE sy-...` ergeben denselben festen Typ wie die Systemfelder,
  `sy-ucomm` ist `CHAR 70`; `lower/decl.rs`). Testfälle: `m17_sy_ucomm_parameter`, Unit-Test
  `lower::tests::system_field_type_is_the_same_for_parameter_and_declaration`.
- **B-4 (stiller Laufzeitabbruch)**: `APPEND INITIAL LINE TO t.` auf eine lokale interne Tabelle wird ohne
  Übersetzungsfehler übersetzt. Das Programm bricht zur Laufzeit ab mit
  `abapc runtime: external function module 'append_initial_line' not implemented`, Exit 78. Reproduziert am
  2026-11-28 mit `DATA t TYPE TABLE OF i. APPEND INITIAL LINE TO t.`. Stelle: ExternalOperation
  `append_initial_line` (`abap-compiler/src/lower/stmt.rs`). Gleiche Art wie FR-006, dort für Tabellenattribute
  behoben und mit Übersetzungsfehler für `APPEND INITIAL LINE` auf Attribute. Für lokale Tabellen offen.
  Status: behoben. Fix-Art: Umsetzung. `APPEND INITIAL LINE TO tab` hängt eine Zeile mit den Initialwerten des
  Zeilentyps an (`Stmt::Append` mit `value: None`, Codegen über `init_value`). Testfall: `m32_append_initial_line`,
  Unit-Tests `lower::tests::append_initial_line_to_local_table_has_no_value` und
  `append_initial_line_with_extra_tokens_is_a_translation_error`. Auf Attribute bleibt der Übersetzungsfehler aus FR-006.
- **B-5 (stiller Datenverlust)**: Eine Zuweisung eines Zeichenwerts an eine flache Struktur verwirft den Wert
  ohne Meldung. Reproduziert am 2026-11-28: `TYPES: BEGIN OF ts, a TYPE c LENGTH 3, b TYPE c LENGTH 2, END OF ts.`
  `DATA ls TYPE ts.` `ls = 'abcde'.` ergibt `ls-a` und `ls-b` leer. Stelle: `store`, Zweig `Dest::Mem`
  (`abap-compiler/src/codegen/`). Erwartung nach ABAP-Standard (Vermutung, zu belegen): Ein zeichenartiger Wert wird
  von links auf die Komponenten einer flachen Struktur verteilt, `ls-a` = `abc`, `ls-b` = `de`.
  Status: behoben. Fix-Art: Umsetzung für flache Strukturen (`c`, `d`, verschachtelte flache Strukturen):
  Der Wert wird auf die Länge der Struktur gebracht und von links verteilt (`store`, `Dest::Mem` in
  `codegen/stmt.rs`, `store_chars_to_struct`). Nicht zeichenartige Komponenten und `string`-Quellen sind
  Übersetzungsfehler. Die `d`-Komponente ist eine Annahme, nicht gegen SAP-Doku belegt (siehe `doc/sprache.md`,
  Abschnitt 5i). Testfälle: `m32_char_to_flat_struct` (Verteilung), `m32_error_char_to_struct`,
  `m32_error_string_to_struct`.

- **B-6 (stiller Typfehler, Programm)**: Die Schlüsselwörter `int1`, `int2`, `int8`, `f` und `p` ohne Länge werden
  in `elem_of` (`abap-compiler/src/lower/decl.rs`) still auf `i` (`Ty::Int`, 4 Byte) abgebildet. Bereich und Typ sind
  dann falsch, ohne Meldung. Beim Lesen des Quelltextes gefunden, nicht ausgeführt. Nicht Teil von FR-007 (dort geht
  es um DDIC-Typen), daher nicht geändert. Status: offen. Fix-Art offen: wie FR-007 (Abweisung) oder Breitenstufen.
  Zusatz 2026-11-29 (Probe): `DATA x TYPE p LENGTH 8 DECIMALS 2.` wird ebenfalls als `i` übersetzt (`1250.` ergibt
  `1250`, Zuweisung von Text meldet `Text cannot be assigned to an integer field`). Die DDIC-Form `ze_betrag` (`DEC`)
  ist dagegen echtes `p`. Der Standard kennt `TYPE p DECIMALS 2` (Spiegelseite, Beispiel `abenstring_template_number_abexa`).
- **B-7 (unklare Ablehnung)**: Eine lokale Variable in einer Methode mit dem Namen einer globalen Variable wird mit
  `Field 'ls' is already declared` abgelehnt. In ABAP verdeckt die lokale Variable die globale. Beobachtet am
  2026-11-28 bei `tests/acceptance/m25_ttyp_param_attr` (Erstfassung). Status: offen.
- **B-8 (stiller Fehler, Selbstbezug)**: In der Definition von `zcl_x` übersetzt `DATA x TYPE zcl_x.` (Wert,
  ohne `REF TO`) still als Referenz. Der Standard lässt das nicht zu. Befund vom Nutzer bestätigt am 2026-11-28.
  Status: behoben. Fix-Art: Übersetzungsfehler `Class 'zcl_x' cannot contain itself by value` in
  `ty_of` (`abap-compiler/src/lower/decl.rs`, Prüfung `reject_value_self`). Gilt für Attribute, Parameter,
  RETURNING, TYPES und Strukturkomponenten. `TYPE REF TO zcl_x` und `TYPE zcl_x=>typ` bleiben gültig. Testfälle:
  `m35_error_self_by_value` (Fehler), `m35_global_self_ref_ok` (Erfolg), Unit-Tests
  `lower::tests::self_attribute_by_value_without_ref_to_is_a_translation_error`,
  `self_parameter_by_value_without_ref_to_is_a_translation_error`, `self_reference_with_ref_to_is_allowed`.
  Annahme: Die Regel stammt aus dem Standard (Drittquelle OO615, nicht im System geprüft). Zum Wortlaut der
  Meldung siehe `doc/sprache.md`, Abschnitt 5g.
- **B-9 (Laufzeitfehler, Dynpro mit DEC)**: Ein Dynpro-Feld mit DEC-Typ (DDIC `ze_betrag`) bricht zur Laufzeit mit
  `Runtime error: invalid packed number` ab. Das gilt auch bei Wert 0 und auch als `INPUT`. Ein Feld vom Typ `i` im selben
  Dynpro läuft. Reproduziert am 2026-11-29 mit `DATA fsoll TYPE ze_betrag.` und `FIELD FSOLL 2 24 OUTPUT` in einem
  Dynpro 0100 (Minimalfall, Anzeige eines Wertes, Zurück mit F3). `doc/dynpro-spezifikation.md`, Abschnitt 4.7, sieht DEC
  im Dynpro vor. Stelle: Übertragung des Dynpro-Feldes in der Laufzeit (`abap-rt`, Screen) oder im Codegen (vermutet, nicht
  eingegrenzt). Status: umgesetzt, Fall `m36_dynpro_dec_field`. Workaround in `poc-finance` entfernt (Beträge wieder als DEC im Dynpro).
- **B-10 (stille Ausnahme, Abbruch fehlt)**: Eine Ausnahme wird nur in der Methode mit dem `TRY`-Block sauber beendet.
  Wird sie zwei Aufrufebenen tiefer ausgelöst (`TRY` in A, Aufruf von B, B ruft C auf, C führt `RAISE EXCEPTION` aus),
  führt B die Anweisungen nach dem Aufruf von C noch aus. Reproduziert am 2026-11-29: Eine Probe mit `WRITE` in B nach
  dem Aufruf erscheint trotz Ausnahme in der Ausgabe. Im Beispiel `poc-finance` hat dadurch der Service eine Buchung
  trotz der Fehlermeldung (Soll = Haben) geschrieben. Zweiter Teil: Eine nicht gefangene Ausnahme (ohne `TRY`) bricht das
  Programm nicht ab, sondern läuft weiter. Die Doku sagt: Der Aufrufer endet sofort (`abapraise_exception`, Spiegelseite),
  und nicht behandelte Ausnahmen führen zu einem Laufzeitfehler (`abenabap_exceptions`, Spiegelseite). Status: umgesetzt, Fälle `m36_exception_two_levels`, `m36_exception_no_match_passes_up`,
  `m36_error_exception_unhandled_method`.
  Workaround in `poc-finance` entfernt (Prüfung wieder im Service).
- **B-11 (Laufzeitabbruch bei übersetzter Anweisung)**: `WRITE lv_p TO lv_c.` wird übersetzt. Zur Laufzeit bricht das
  Programm mit `abapc runtime: external function module 'write_to' not implemented` ab, Exit 78. Gleiche Art wie B-4.
  Reproduziert am 2026-11-29 mit einem `DEC`-Feld. Status: offen. Gehört zur Lücke in FR-016.
- **B-12 (stiller Fehler, Startwert)**: `VALUE` bei `DATA` im Hauptprogramm wird ohne Meldung ignoriert.
  `DATA lv TYPE i VALUE 5.` und `WRITE / lv.` ergeben `0`, erwartet ist `5`. Gleiches galt für `VALUE` in einer FORM.
  Reproduziert am 2026-12-01. Stelle: `abap-compiler/src/lower/stmt.rs` (Zweig `DATA`). Status: umgesetzt (FR-027,
  Festlegung 3). Fix-Art: `Stmt::Data` trägt den Startwert, die Codegen-Stelle setzt ihn am Eintritt in den Rumpf.
  Testfälle: `m46_main_value` (Ausgabe 5), `m46_top_value_like`, `m46_occurs_tolerated`. Unit-Tests in
  `lower::decl::tests` (`value_is_split_off_the_declaration`, `variable_named_value_is_a_name_and_not_the_keyword`).
  Zusatz: Instanz-Attribute mit `VALUE` sind jetzt ein Übersetzungsfehler (Annahme A2 in FR-027); vorher still ignoriert.
- **B-13 (Laufzeitabbruch bei übersetzter Anweisung)**: `READ TABLE itab INDEX 2 INTO lv.` wird übersetzt. Zur Laufzeit
  bricht das Programm mit `abapc runtime: external function module 'read_table' not implemented` ab, Exit 78. Gleiche Art
  wie B-4 und B-11. Reproduziert am 2026-12-01 mit einer lokalen Tabelle `DATA itab TYPE i OCCURS 0.`. Status: offen.
  Der Akzeptanzfall `m46_occurs_tolerated` verwendet `LOOP AT`, weil `READ TABLE` fehlt.
- **B-14 (LLVM-Fehler)**: `IF x IS SUPPLIED.` in einem Programm ergibt `LLVM error: Branch condition is not 'i1' type!` und
  bricht die Übersetzung ab. Reproduziert am 2026-12-01 mit `DATA x TYPE i.` und `IF x IS SUPPLIED.`. Die Ausgabe ist
  eine Compilerfehlermeldung, kein Laufzeitfehler. Status: offen. Ähnlich wie B-2 (LLVM-Fehler bei Bedingungen), andere Ursache nicht geprüft.
- **B-15 (Laufzeitabbruch statt Übersetzungsfehler, MESSAGE)**: `MESSAGE e001(zz).` wird übersetzt. Zur Laufzeit bricht das
  Programm mit `abapc runtime: external function module 'message' not implemented` ab, Exit 78. Der Auftrag zu FR-027 nahm
  einen Übersetzungsfehler an (Festlegung 2: „wie bisher“); das ist nicht der Stand. Reproduziert am 2026-12-01. Status: offen.
  Entscheidung des Nutzers: Übersetzungsfehler oder Umsetzung. Gehört zu FR-027, Annahme A7.

## Vorlage

Datei: `FR-NNN-kurzer-slug.md`, NNN fortlaufend.

```markdown
# FR-NNN: <Titel in einem Satz>

Status: offen | in Arbeit | umgesetzt | verworfen
Beispiel: poc-crm | poc-finance
Stelle im Beispiel: <Datei:Zeile>, Workaround-Marker: `* WORKAROUND FR-NNN`

## Problem
Was das Beispiel braucht und warum der Workaround nicht reicht.

## Echtes ABAP
Wie das Verhalten im SAP-Standard aussieht, mit Beleg (Doku-URL oder Quelltextstelle).
Nicht belegte Angaben als Vermutung kennzeichnen.

## Vorschlag für abapc
Welche Sprachfunktion, welche Syntax, welche Semantik. Abgrenzung: was bewusst nicht gehört.

## Auswirkung
Betroffene Dateien im Compiler (grob), Akzeptanzfälle, die dazukommen würden.
```
