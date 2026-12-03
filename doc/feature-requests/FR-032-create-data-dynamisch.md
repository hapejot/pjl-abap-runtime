# FR-032: `CREATE DATA` mit Typname (voll dynamisch)

Status: Stufe 1 umgesetzt (2026-12-03), Stufe 2 umgesetzt (2026-12-03): Teile 1 bis 4 (Laufzeittypen ohne
Gegenstück, Tabellen, Programmtypen und Zusätze, Datenreferenzen). Siehe
„Umsetzung Stufe 1“, „Umsetzung Stufe 2“ und `doc/sprache.md`, Abschnitt 5x.
Beispiel: keines direkt.
Stelle im Beispiel: keine.
Voraussetzung: FR-030 Stufe 3a und 3b (Typinformation nach Name zur Laufzeit, eingebettete Tabelle und Ordner-Quelle),
FR-031 (Typ-Katalog in `abap-rt`).

## Festlegungen des Nutzers (2026-12-03, verbindlich)

1. **Voll dynamisch.** `CREATE DATA dref TYPE (name)` legt Speicher und Typbeschreibung zur Laufzeit aus der
   Typinformation an (`abap_rt::typeinfo`, eingebettete Tabelle und DDIC-Ordner). Ein Typ muss zur Übersetzungszeit
   nicht bekannt sein. Abgelehnt: geschlossene Welt (nur übersetzte Typen) und Annahme nur über Strukturgleichheit.
2. **Fangbare Ausnahme.** Ein unbekannter Typname löst `CX_SY_CREATE_DATA_ERROR` aus. Sie ist mit `TRY ... CATCH`
   fangbar. Ungefangen endet das Programm mit dem Laufzeitfehler für nicht behandelte Ausnahmen.

## Echtes ABAP

- `DATA dref TYPE REF TO data.` ist eine generische Datenreferenz.
- `CREATE DATA dref TYPE (name).` legt ein anonymes Datenobjekt an. `name` ist ein zeichenartiges Feld oder Literal mit
  dem Typnamen: eingebauter Typ (`I`, `STRING`, `C`, ...), DDIC-Typ oder Programmtyp. Die generischen eingebauten
  Typen `c`, `n` und `p` bekommen ohne `LENGTH` die Standardlänge (`c` 1, `n` 1, `p` 8 Bytes).
- Ein unbekannter Name löst `CX_SY_CREATE_DATA_ERROR` aus (Oberklasse `CX_SY_CREATE_ERROR`, darüber
  `CX_DYNAMIC_CHECK`).
- `ASSIGN dref->* TO <fs>.` setzt das Feldsymbol auf das Datenobjekt.
- `ASSIGN COMPONENT comp OF STRUCTURE <fs> TO <f>.` mit Name oder Position der Komponente, auch aus einer Variablen.
  `SY-SUBRC` ist 0 oder 4.

Nicht gegen ein SAP-System geprüft (Zugriff `sap-adt` war in dieser Sitzung getrennt):

- A1: Groß- und Kleinschreibung des Namens zählt nicht, nachgestellte Leerzeichen zählen nicht.
- A2: `ASSIGN dref->* TO <fs>` mit initialer Referenz setzt `SY-SUBRC` auf 4 und lässt das Feldsymbol unverändert.
- A3: `ASSIGN COMPONENT 0 OF STRUCTURE s` weist die ganze Struktur zu.
- A4 (Stufe 2): `p` nach `c`: rechtsbündig, Vorzeichenstelle am Ende (`-` oder Leerzeichen). Ist das Ziel zu kurz,
  werden Nachkommastellen kaufmännisch gerundet, reicht es auch ohne sie nicht: Überlauf.
- A5 (Stufe 2): `i` und `p` nach `string`: ohne führende Leerzeichen, Vorzeichenstelle am Ende (`5` ergibt `'5 '`,
  `-17` ergibt `'17-'`).
- A6 (Stufe 2): Text nach Zahl: Leerzeichen am Rand, Vorzeichen vor oder nach den Ziffern, `.` als Dezimaltrennzeichen,
  nur Leerzeichen ergibt 0. Andere Schreibweisen (Exponent, Tausendertrenner) sind ein Laufzeitfehler.

## Entwurf

### Grundgedanke

Der Codegen kennt untypisierte Feldsymbole bereits (`Ty::Dynamic`). Jede Anweisung mit einem solchen Feldsymbol wird je
Typ der Typwelt einmal übersetzt, zur Laufzeit wählt ein Typ-Tag den Zweig. Die Umwandlungsregeln (Zahl in Zeichenfeld,
`n`, `p`, Datum) liegen im Codegen und nicht in der Laufzeit.

`CREATE DATA` erweitert das so:

- **Laufzeit:** Die Laufzeit baut aus der `TypeDesc` eine Laufzeitbeschreibung (`RtDesc`) und den Speicher. Die
  Speicheranordnung ist dieselbe wie im Codegen: Strukturen sind gepackt (Summe der Komponenten), Zeichen 2 Bytes,
  `i` 4 Bytes, `p` `packed_bytes(Stellen)`, `string` ein Handle. Der Initialwert ist derselbe wie im Codegen.
- **Tag:** Das Feldsymbol bekommt die `RtDesc` als Tag. Ein Laufzeit-Tag ist nie gleich einem Tag des Codegens. Die
  Laufzeit erkennt ihn an der Art im ersten Feld (ab 100).
- **Typgleichheit zur Laufzeit:** Nach den Zweigen der Typwelt prüft ein weiterer Zweig je bekanntem Typ des Programms,
  ob der Laufzeit-Tag denselben Aufbau hat (`abap_rt_dyn_matches`, Vergleich mit der JSON-Beschreibung des Typs). Bei
  Gleichheit läuft der übersetzte Zweig auf dem Laufzeitspeicher. Damit gelten die Umwandlungsregeln des Codegens auch für
  dynamisch angelegte Daten. (Stufe 1. Ab Stufe 2 gelten ohne gleichen Typ die Regeln der Laufzeit, siehe unten.)
- **Generisch in der Laufzeit:** `WRITE` und `CLEAR` des ganzen Feldsymbols und `ASSIGN COMPONENT` arbeiten für jeden
  Laufzeittyp, auch ohne gleichen Typ im Programm.

### Typwelt für den Vergleich

Nur wenn das Programm `CREATE DATA` enthält (`Ir::create_data`), sonst bleibt der erzeugte Code wie bisher:

- eingebaute Typen: `i`, `string`, `d`, `t`, `c` (1), `n` (1), `p` (15 Stellen, 0 Nachkommastellen),
- alle Typen von Variablen, Feldsymbolen und Strukturkomponenten des Programms,
- alle DDIC-Typen des Projekts, die der Compiler abbildet (Elemente und Strukturen).

### Stufe 1 (dieser Schritt)

- `DATA dref TYPE REF TO data` (bleibt intern ein externer Typ mit dem Namen `data`).
- `CREATE DATA dref TYPE (name)` mit Literal oder zeichenartiger Variable (`c`, `string`).
- `CREATE DATA dref TYPE name` statisch, für eingebaute Typen und DDIC-Typen. Ein Programmtyp (`TYPES`) ist ein
  Übersetzungsfehler („not supported yet“).
- Eingebaute Klassen `CX_SY_CREATE_ERROR` (Oberklasse extern `CX_DYNAMIC_CHECK`) und `CX_SY_CREATE_DATA_ERROR`. Sie werden
  nur angelegt, wenn das Programm `CREATE DATA` enthält und die Klasse nicht selbst definiert.
- `ASSIGN dref->* TO <fs>` an ein untypisiertes oder typisiertes Feldsymbol. Typisiert: Prüfung zur Laufzeit, Fehler wie
  bei `ASSIGN` mit falschem Typ (`CASTING`).
- `ASSIGN COMPONENT` mit Name oder Position aus Literal oder Variable, auf statische Strukturen und auf Laufzeit-Strukturen.
- Operationen auf `<fs>` mit Laufzeit-Tag: alle Anweisungen über die Typgleichheit (siehe oben). `WRITE <fs>` und
  `CLEAR <fs>` generisch für jeden Laufzeittyp.

Fehler zur Laufzeit (Laufzeitfehler, keine Ausnahme):

- Tabellentyp als Typ von `CREATE DATA` (Stufe 2).
- Ein Typ, den die Laufzeit nicht beschreibt (INT1, INT2, INT8 im Ordner), oder ein Fehler der Ordner-Quelle.
- Eine andere Anweisung als `WRITE`, `CLEAR` oder `ASSIGN` auf Daten, deren Typ es im Programm nicht gibt (zum Beispiel
  ein Datenelement `CHAR 37` nur im Ordner).

### Stufe 2

Festlegung des Nutzers (2026-12-03): alle vier Teile, in dieser Reihenfolge, je Teil ein Commit. Umwandlung:
**Regeln in der Laufzeit** (eigene Tabelle der Umwandlungen, zweite Umsetzung neben dem Codegen).

- Teil 1 (umgesetzt): Anweisungen auf Laufzeittypen ohne gleichen Typ im Programm (Zuweisung, Vergleich, Rechnung).
- Teil 2 (umgesetzt): `CREATE DATA ... TYPE TABLE OF (name)`, Tabellentypen, `LOOP`/`APPEND`/`READ` über ein
  Feldsymbol.
- Teil 3 (umgesetzt): `LIKE`, `TYPE REF TO`, `LENGTH`, `DECIMALS`; Programmtypen (`TYPES`) als Name, auch dynamisch.
- Teil 4 (umgesetzt): `dref->*` direkt in Ausdrücken, `dref->komp`, Zuweisung von Datenreferenzen, `GET REFERENCE`, `REF #( )`.
- `CATCH cx_root` fängt `CX_SY_CREATE_DATA_ERROR` (umgesetzt in Teil 4).

## C-ABI (Stufe 1)

| Funktion | Signatur | Bedeutung |
|---|---|---|
| `abap_rt_data_create` | `(name: *const u16, len: u64) -> *mut DataObject` | null: Name unbekannt |
| `abap_rt_dyn_kind` | `(tag: *const u8) -> i32` | Art eines Laufzeit-Tags, sonst -1 |
| `abap_rt_dyn_matches` | `(tag: *const u8, json: *const u8, len: u64) -> i32` | 1: gleicher Aufbau |
| `abap_rt_dyn_component` | `(data, tag, name: *const u16, len: u64, index: i64, out_data, out_tag) -> i32` | 0 gefunden, 4 nicht gefunden, 8 keine Laufzeit-Struktur |
| `abap_rt_dyn_write` | `(data: *const u8, tag: *const u8)` | `WRITE` |
| `abap_rt_dyn_clear` | `(data: *mut u8, tag: *const u8)` | `CLEAR` |
| `abap_rt_dyn_unsupported` | `(tag: *const u8) -> !` | Laufzeitfehler |

`DataObject` ist `#[repr(C)] { data: *mut u8, tag: *const RtDesc }`. Die Referenz `dref` zeigt darauf.

Dazu drei Hilfen: `abap_rt_data_create_str(name: *const RtStr)` (Name in einem String),
`abap_rt_dyn_name_eq(name, len, component, component_len) -> i32` (Komponentenname ohne Rücksicht auf Groß- und
Kleinschreibung, für `ASSIGN COMPONENT` auf feste Strukturen) und `abap_rt_str_units(h, out_len) -> *const u16`
(Zeichen eines Strings).

## Umsetzung Stufe 1 (2026-12-03)

- **Laufzeit:** `abap-rt/src/dynamic.rs` (Beschreibung `RtDesc`, Speicher, Initialwerte, Komponenten, Vergleich des
  Aufbaus, `WRITE`, `CLEAR`, Laufzeitfehler). Die Typinformation kommt aus `typeinfo::describe`; eingebaute Namen gehen
  vor. Beschreibungen werden je Name gespeichert.
- **Lowering:** `abap-compiler/src/lower/create_data.rs` (Parsen, eingebaute Klassen, Typwelt `Ir::dyn_candidates`).
  Neue Anweisungen `Stmt::CreateData`, `Stmt::AssignDeref`, `Stmt::AssignComponentDyn`. Andere Formen von `CREATE DATA`
  bleiben eine externe Operation wie vorher. `ASSIGN COMPONENT` in ein Feldsymbol ohne Typ trägt die Komponententypen in
  die Typwelt der Feldsymbole ein (`note_dynamic_type`, gleiche Regel wie `ASSIGN`).
- **Codegen:** `abap-compiler/src/codegen/create_data.rs`. Der Typvergleich nutzt je Typ eine JSON-Konstante
  (`abap_shape_*`) und `abap_rt_dyn_matches`. Jeder Zweig wird fehlertolerant übersetzt (`emit_typed_branch`): Ist die
  Anweisung für einen Typ nicht übersetzbar, wird der Zweig zurückgenommen und endet zur Laufzeit mit einem Fehler.
  Scheitert sie für jeden Typ, bleibt der Übersetzungsfehler. Das gilt auch für die bisherigen Zweige der Feldsymbole.
- **Unverändert ohne `CREATE DATA`:** Keine Typwelt, keine eingebauten Klassen, kein zusätzlicher Code. Geändert ist nur
  D8 (Zweige, die für einen Typ nicht übersetzbar sind) und `ASSIGN COMPONENT` in ein Feldsymbol ohne Typ.
- **Tests:** Unit-Tests in `abap-rt/src/dynamic.rs`, `lower/create_data.rs` und `codegen/create_data.rs`.
  Akzeptanzfälle `m54_*` (sieben). Integrationstest `abap-compiler/tests/create_data_tests.rs` (Typen nur im Ordner,
  `CHAR 37` ohne gleichen Typ).
- **Beobachtung (nicht Teil von FR-032):** Die Zuweisung einer Ganzzahl an ein `n`-Feld ergibt ` 42 ` statt `0042`
  (statisch wie dynamisch gleich, `DATA n TYPE n LENGTH 4. n = 42.`). Das sieht nach einem bestehenden Fehler der
  Umwandlung aus. Der Fall `m54_create_data_ddic` weist deshalb ein Zeichenliteral zu.
- **Größe des Codes:** Jede Anweisung mit einem Feldsymbol ohne Typ entsteht je Typ der Typwelt einmal. Mit vielen
  DDIC-Typen wächst das Programm entsprechend. Nicht gemessen.

## Umsetzung Stufe 2

### Teil 1: Laufzeittypen ohne Gegenstück (2026-12-03)

- **Laufzeit:** `abap-rt/src/dyn_convert.rs` mit den Umwandlungsregeln (Quelle `i`, `p`, Text; Ziel `c`, `n`, `d`,
  `t`, `i`, `p`, `string`), kaufmännischem Runden und dem Lesen von Zahlen aus Text. Neue Funktionen in
  `abap-rt/src/dynamic.rs`:

  | Funktion | Signatur | Bedeutung |
  |---|---|---|
  | `abap_rt_dyn_to_str` | `(data, tag) -> *mut RtStr` | Wert als String (Regel für das Ziel `string`) |
  | `abap_rt_dyn_to_dec` | `(data, tag) -> *mut Dec` | Wert als Zahl, Text muss eine Zahl sein |
  | `abap_rt_dyn_store_int` | `(data, tag, value: i32)` | Zuweisung einer ganzen Zahl |
  | `abap_rt_dyn_store_dec` | `(data, tag, value: *const Dec)` | Zuweisung einer Zahl |
  | `abap_rt_dyn_store_chars` | `(data, tag, ptr: *const u16, len: u64)` | Zuweisung eines `c`-Werts |
  | `abap_rt_dyn_store_str` | `(data, tag, h: *const RtStr)` | Zuweisung eines Strings |

- **Codegen:** `emit_runtime_fallback` hat nach den Typen gleichen Aufbaus einen allgemeinen Teil
  (`emit_generic_branches`). Je Art des Laufzeit-Tags wird die Anweisung mit einer Lesart übersetzt: Der Wert des
  Feldsymbols steht in `fs_values`, `eval` nimmt ihn statt eines Speicherzugriffs; eine Zuweisung an das Feldsymbol geht
  an `abap_rt_dyn_store_*`. Die Lesarten werden zur Übersetzungszeit der Reihe nach versucht (Text erst als String,
  dann als Zahl). Scheitert der Zweig eines Typs gleichen Aufbaus, geht es zur Laufzeit im allgemeinen Teil weiter statt
  mit einem Laufzeitfehler (Beispiel: `string` aus `CREATE DATA`, `<s> = 5`).
- **Grenzen:** `WHILE`, `LOOP` und `SELECT`-Schleifen mit einem solchen Feldsymbol bleiben ein Laufzeitfehler (der vorab
  gelesene Wert wäre in der wiederholten Bedingung veraltet). Andere Schreibziele als das ganze Feldsymbol (Teilfeld,
  `CONCATENATE ... INTO <fs>`) gehen nicht. `p` nach `i` rundet hier kaufmännisch, der Codegen schneidet ab (bestehende
  Abweichung, nicht Teil von FR-032).
- **Tests:** Unit-Tests in `abap-rt/src/dyn_convert.rs`. Integrationstest `create_data_tests.rs`
  (`types_without_counterpart_convert_by_the_runtime_rules`: `CHAR 37`, `NUMC 6`, `DEC 9,3`). Akzeptanzfall
  `m54_create_data_convert`.

### Teil 2: Tabellen (2026-12-03)

- **Laufzeit:** `RtDesc` beschreibt auch Tabellen (Art `KIND_TABLE` 109, Zeilentyp `row`). Der Speicher ist ein Handle
  auf `RtTable` wie im Codegen, der Initialwert eine leere Tabelle mit der Zeilengröße des Zeilentyps. `CLEAR` entfernt
  die Zeilen und behält das Handle. `same_shape` vergleicht Tabellen über ihre Zeilen. DDIC-Tabellentypen aus der
  Typinformation sind damit anlegbar. Neue Funktionen:

  | Funktion | Signatur | Bedeutung |
  |---|---|---|
  | `abap_rt_data_create_table` | `(name: *const u16, len: u64) -> *mut DataObject` | `TYPE TABLE OF (name)`; null: Zeilentyp unbekannt |
  | `abap_rt_data_create_table_str` | `(name: *const RtStr) -> *mut DataObject` | dasselbe, Name in einem String |
  | `abap_rt_dyn_row_tag` | `(tag) -> *const u8` | Laufzeit-Tag des Zeilentyps, null bei anderen Tags |
  | `abap_rt_dyn_table_append_initial` | `(data, tag) -> *mut u8` | neue Zeile mit Initialwert, ihr Speicher |

- **Lowering:** `Stmt::CreateData` hat `table: bool` für `TYPE [STANDARD] TABLE OF`. DDIC-Tabellentypen sind als
  statischer Name erlaubt. Tabellen gehören zur Typwelt von `CREATE DATA`, wenn ihr Zeilentyp vergleichbar ist.
  `LOOP AT itab ASSIGNING <r>` mit `<r>` ohne Typ trägt den Zeilentyp in die Typwelt der Feldsymbole ein.
- **Codegen:** `LOOP` und `READ TABLE` auf ein Feldsymbol mit Laufzeit-Tabelle gehen immer über die Laufzeit
  (`emit_table_branch`), damit die Zeile ein Laufzeit-Tag bekommt. Die Zeilenschleife ist aus `emit_loop` herausgelöst
  (`emit_row_loop`) und dient beiden Wegen. `APPEND`, `DESCRIBE` und `lines( )` haben einen Laufzeitweg; `APPEND` geht
  auch über eine Tabelle gleichen Aufbaus im Programm. `LOOP`/`READ TABLE` mit festem Tabellentyp in ein Feldsymbol ohne
  Typ setzen das Typ-Tag des Zeilentyps.
- **Verteiler:** Bei Anweisungen mit Rumpf zählt nur der Kopf (`header_text`). Vorher führte `LOOP AT <t> ASSIGNING <r>`
  mit weiteren Feldsymbolen im Rumpf zum Fehler „multiple dynamic field symbols in one statement“.
- **Grenzen:** `LOOP ... WHERE` auf Laufzeit-Tabellen, `READ TABLE ... WITH KEY`, `INSERT`, `DELETE`, `MODIFY`, `SORT`
  und Tabellenzuweisungen (`itab = <t>`) sind nicht umgesetzt. `LOOP AT <t> INTO wa` verlangt gleichen Aufbau (keine
  Umwandlung der Zeile).
- **Tests:** Unit-Tests `table_rows_are_appended_with_the_initial_value`, `table_shapes_compare_their_rows`
  (`abap-rt/src/dynamic.rs`), `table_of_static_and_dynamic_names`, `tables_with_comparable_rows_are_candidates`
  (`lower/create_data.rs`), `loop_and_read_into_an_untyped_field_symbol_compile`,
  `loop_over_a_dynamic_table_with_other_field_symbols_in_the_body_compiles` (`codegen/create_data.rs`). Akzeptanzfall
  `m54_create_data_table` (eingebauter Zeilentyp, DDIC-Struktur als Zeile, DDIC-Tabellentyp).

### Teil 3: Programmtypen und Zusätze (2026-12-03)

- **Lowering:** `Stmt::CreateData` hat `shape: Option<Ty>` (Typ zur Übersetzungszeit) sowie `length` und `decimals`
  (Ausdrücke zur Laufzeit). `LIKE dobj` geht über `ty_of_like`. Statische Typangaben, die weder ein eingebauter noch
  ein DDIC-Typ sind (Programmtyp, `REF TO`, Tabelle eines Programmtyps), gehen über `ty_of`, also dieselbe Auflösung
  wie bei `DATA`. Eingebaute Typen mit `LENGTH`/`DECIMALS` gehen immer über die Laufzeit, auch mit Zahlen: `ty_of`
  bildet `p` mit Nachkommastellen nicht ab (siehe Beobachtung). `TYPE HANDLE` bleibt eine externe Operation.
  `Ir::program_types` enthält die Typnamen des Programms ohne DDIC-Typen, Klassen und Interfaces.
- **Laufzeit:** `TypeDesc::Ref { target }` (Referenz, nur für Typen des Programms; 8 Bytes, initial null, Art
  `KIND_REF` 110). Neue Funktionen:

  | Funktion | Signatur | Bedeutung |
  |---|---|---|
  | `abap_rt_data_create_shape` | `(json: *const u8, len: u64) -> *mut DataObject` | Datenobjekt aus der Beschreibung des Codegens |
  | `abap_rt_data_create_sized` | `(name, len, length: i64, decimals: i64) -> *mut DataObject` | `c`/`n`/`p` mit Länge zur Laufzeit; -1: nicht angegeben; null: ungültig |

- **Codegen:** Die Programmtypen kommen als eigene Typtabelle (`abap_program_types`) in den Prolog, registriert vor der
  Typtabelle des Projekts. Damit findet `CREATE DATA ... TYPE (name)` lokale Typen vor dem DDIC. `shape_of` beschreibt
  Objekt- und Datenreferenzen. Objektreferenzen gehören zur Typwelt, wenn sie deklariert sind (nicht jede Klasse).
- **Akzeptanzfälle:** `m54_create_data_program_types` (neu). `m54_error_create_data_program_type` ist umbenannt in
  `m54_error_create_data_unknown_type`: Ein Programmtyp ist kein Fehler mehr, ein unbekannter statischer Name schon.
- **Beobachtung (behoben, 2026-12-04):** `DATA x TYPE p LENGTH 6 DECIMALS 2` wurde als `i` abgebildet. Jetzt ist es eine
  gepackte Zahl (`Elem::Packed`, Stellen `2 · Länge − 1`), auch `TYPES` und `p` ohne Zusatz (8 Bytes, 15 Stellen,
  0 Nachkommastellen). Fall `m54_create_data_packed_decl`. Offen: Text an ein gepacktes Feld (`x = '12.34'`) ist weiter
  ein Übersetzungsfehler, wie bei DEC allgemein; und `p`-Zuweisung an weniger Nachkommastellen schneidet ab, ABAP rundet
  kaufmännisch (siehe `rescale`).
- **Grenzen:** `TABLE OF` mit `LENGTH`/`DECIMALS`, `TYPE HANDLE`, Typaliase auf Referenzen (`TYPES r TYPE REF TO x`)
  als dynamischer Name.

### Teil 4: Datenreferenzen (2026-12-03)

- **Lowering (`lower/dref.rs`):** Vor jeder Anweisung (und vor dem Kopf eines Blocks) werden `dref->*`, `dref->komp`
  und `<fs>-komp` (Feldsymbol ohne Typ) in verborgene Feldsymbole ohne Typ (`<%dN>`) aufgelöst: `ASSIGN dref->*` und je
  Komponente `ASSIGN COMPONENT`, jeweils in `Stmt::Guarded`. Die Anweisung selbst sieht nur das Feldsymbol. Nicht
  umgeschrieben werden Deklarationen, `CREATE`, `GET`, `UNASSIGN` und bei `ASSIGN` alles außer `dref->*` in der Quelle.
  `ELSEIF` mit einem solchen Zugriff ist ein Übersetzungsfehler. `GET REFERENCE OF x INTO dref` und `dref = REF #( x )`
  ergeben `Stmt::GetReference`, wenn `dref` vom Typ `REF TO data` ist; sonst bleibt `GET REFERENCE` extern. Die
  Komponententypen der Strukturen in der Typwelt der Feldsymbole kommen am Ende dazu (`note_component_types`).
- **Parser:** `GET REFERENCE`, `GET TIME`, `GET PARAMETER` und weitere `GET`-Anweisungen galten als Ereignis
  `GET <knoten>` („Unsupported event/routine: GET“). Jetzt ist nur `GET` mit einem anderen Wort ein Ereignis.
- **Codegen:** `Stmt::Guarded` merkt sich `SY-SUBRC`, übersetzt das innere `ASSIGN` und ruft bei `SY-SUBRC` ungleich 0
  `abap_rt_dyn_access_error` auf; sonst bekommt `SY-SUBRC` den alten Wert. Zuweisung an eine Datenreferenz kopiert den
  Zeiger (nur von einer Datenreferenz), `CLEAR` setzt null, `IS BOUND`/`IS INITIAL` prüfen auf null. `CATCH cx_root`
  fängt alle Klassen. Der Verteiler legt mehrere Feldsymbole ohne Typ in einer Anweisung nacheinander fest (Ziel einer
  Zuweisung zuletzt); in den Zweigen geht die Anweisung wieder durch den Verteiler. Als festgelegt gilt ein Feldsymbol
  mit Typ des Codegens, gelesenem Wert oder Laufzeit-Tabelle (`fs_resolved`).
- **Laufzeit:**

  | Funktion | Signatur | Bedeutung |
  |---|---|---|
  | `abap_rt_data_wrap` | `(data: *mut u8, json: *const u8, len: u64) -> *mut DataObject` | Referenz auf vorhandene Daten mit Typbeschreibung des Codegens |
  | `abap_rt_data_wrap_tag` | `(data: *mut u8, tag: *const u8) -> *mut DataObject` | dasselbe mit dem Tag eines Feldsymbols ohne Typ |
  | `abap_rt_dyn_access_error` | `(kind: i32) -> !` | Laufzeitfehler: 0 initiale Referenz, 1 Komponente fehlt |

- **Akzeptanzfälle:** `m54_create_data_dref`, `m54_runtime_dref_initial`, `m54_runtime_dref_component`. Unit-Tests in
  `lower/dref.rs`.
- **Beobachtung (nicht Teil von FR-032):** `dref->nr = 12` mit einer NUMC-4-Komponente aus dem DDIC ergab ` 12 ` statt
  `0012` (Fehler int → NUMC im Codegen). Behoben mit FR-004 T5 (2026-12-03); der Akzeptanzfall prüft jetzt auch `nr`.
- **Grenzen:** Zugriffe in String-Templates und in `ELSEIF`, typisierte Datenreferenzen (`TYPE REF TO i`), `REF #( )`
  mit Ausdruck statt Name, Vergleich zweier Datenreferenzen. Eine Referenz auf lokale Daten einer Routine wird nach
  deren Ende nicht ungültig gemacht.
