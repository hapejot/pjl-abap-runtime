# FR-020: Initialwerte je Datentyp (`IS INITIAL` ist nicht „Leerzeichen“)

Status: umgesetzt (2026-11-30). Offene Punkte siehe unten.
Beispiel: cbam (Berichtsbeispiel für den CBAM-Zertifikatsprozess)
Stelle im Beispiel: `cbam/prog.abap`, Prüfung des Berichtsjahrs (`IS INITIAL` auf ein `n`-Feld).
Befund: `cbam/README.md`, `cbam/zu-pruefen.txt` (Lauf mit Berichtsjahr leer, Bildschirmabzug 20 im Scratchpad des Laufs).

## Problem

abapc behandelt den Initialwert eines Zeichenfelds unabhängig vom Datentyp als Leerzeichen. Der Codegen
(`abap-compiler/src/codegen/expr.rs`, `is_initial`, Zweig `Val::Chars`) vergleicht jedes Zeichenfeld mit dem
leeren Text. Dadurch gilt:

```
DATA j TYPE ze_gjahr.        " n(4)
j = '0000'.
IF j IS INITIAL.             " abapc: nicht initial
```

Probe (Lauf im cbam-Beispiel): Das Berichtsjahr hat nach dem Löschen den Wert `0000`. Die Prüfung „Berichtsjahr fehlt“
greift nicht, und das Programm rechnet mit dem Jahr 0 weiter (0 Importe, Bagatelle „ja“).

Ähnlich betroffen sind die Stellen, an denen abapc den Initialwert anlegt. Der Codegen legt Zeichenfelder mit
Leerzeichen an, unabhängig von Typ und Länge. Das gilt für Deklaration, `CLEAR`, Strukturkomponenten, Attribute,
`APPEND INITIAL LINE` und Tabellenzeilen. Nur `d` (FR-011, `00000000`) ist bisher typgerecht.

## Echtes ABAP

Jeder Datentyp hat einen eigenen Initialwert. `IS INITIAL` prüft, ob das Feld diesen Wert hat. Ein Feld mit
Leerzeichen ist nicht automatisch initial.

| Typ | Initialwert | Bemerkung |
|---|---|---|
| `c` | Leerzeichen über die ganze Länge | Ausnahme-frei |
| `n` | `0` über die ganze Länge, z. B. `0000` | `IS INITIAL` wahr bei `0000` |
| `d` | `00000000` | bereits umgesetzt (FR-011) |
| `t` | `000000` | Dynpro-Typ `t` |
| `i` | `0` | |
| `p` | `0` | |
| `string` | leer | |
| Referenz | leer (null) | bereits umgesetzt |
| Tabelle | keine Zeile | bereits umgesetzt |

**Belegt:** Die Zeilen `n` und `t` sind über Suchtreffer der Keyword-Dokumentation (help.sap.com und Mirror) gesichert,
nicht über den Volltext jeder Seite. Die Regel für Teilfelder (`c` ergibt `c`, `n`, `d` und `t` ergeben `n`) ist über
die Tabelle „Substring Access“ der Keyword-Dokumentation 7.52 geprüft.

**Festlegung des Auftraggebers:** Der Initialwert jedes Datentyps ist der INITIAL-Wert des Typs. Das gilt für `CLEAR`
und für Strukturkomponenten. Das ist keine offene Frage mehr und nicht aus der Doku belegt.

## Umsetzung

- Zeichenart als Teil des Typs: `Ty::Char(länge, CharKind)` und `Elem::Char(länge, CharKind)` in
  `abap-compiler/src/lower/ir.rs`. `CharKind` ist `C`, `N` oder `T`. Die Abbildung aus dem Quelltext und aus dem DDIC
  steht in `lower/decl.rs` und `lower/mod.rs`.
- Initialwert je Typ an einer Stelle: `CharKind::initial_text` (Zeichenfolge je Art und Länge) und
  `Codegen::init_value` (`codegen/layout.rs`). Deklaration, globale Variablen (`codegen/decl.rs`), `CLEAR`
  (`codegen/stmt.rs`, Ziel über `target_char_kind` in `codegen/data.rs`), Strukturkomponenten und
  `APPEND INITIAL LINE` nutzen sie.
- `IS INITIAL` (`codegen/expr.rs`): Vergleich mit dem Initialwert der Art des Operanden. Die Art kommt aus dem Feld, aus
  dem Attribut oder aus dem Teilfeld (`operand_char_kind`). Die Laufzeit (`abap-rt`) ist unverändert, es gibt keine neue
  Funktion und keine ABI-Änderung.
- Der Vergleich bei `ASSIGN` und bei Formalparametern prüft Zeichenfelder weiter nur nach Länge
  (`same_ty_ignoring_char_kind`). Das hält das Verhalten vor FR-020, siehe offene Punkte.

## Akzeptanzfälle

| Fall | Prüft |
|---|---|
| `m38_initial_n_is_initial` | `IS INITIAL` auf `n(4)`: `0000` wahr, `0001` falsch |
| `m38_initial_n_substring` | `IS INITIAL` auf Teilfeld eines `n`-Feldes |
| `m38_initial_n_declared` | `n` ohne `VALUE` ist `0000` und `IS INITIAL` ist wahr |
| `m38_initial_t_declared` | `t` ohne `VALUE` ist `000000` |
| `m38_initial_c_is_blank` | `c` bleibt Leerzeichen |
| `m38_clear_n_and_t` | `CLEAR` auf `n` und `t` |
| `m38_struct_component_n` | `n`-Komponente nach Initialisierung und nach `CLEAR` |
| `m38_append_initial_line_n` | `APPEND INITIAL LINE` mit `n`-Komponente |

Die Erwartungen stammen aus der Regel oben, nicht aus der Compiler-Ausgabe. Keine `zu-pruefen.txt`, weil die Regel
für `CLEAR` und Strukturen Festlegung ist.

## Offene Punkte

- `x` (X'00') ist nicht umgesetzt. `x` wird weiter wie `c` gespeichert und hat Leerzeichen als Initialwert.
- Zuweisung von Zeichen an `n` (Buchstaben, Leerzeichen) ist nicht geregelt. Dafür gibt es keine Festlegung.
- `ASSIGN` und Formalparameter: Zeichenfelder gleicher Länge passen weiter unabhängig von der Art. Das ist das
  Verhalten vor FR-020 (Regressionsfall `m12_sql_exception_in_endselect`). Ob ABAP `ASSIGN` für typisierte
  Feldsymbole strenger prüft, ist nicht belegt.
- `cbam`: Das Beispiel bleibt unverändert (Auftrag). Die Expected-Datei für den Lauf mit leerem Berichtsjahr fehlt.
- FR-007 (`ACCP`-Initialwert) ist mit dieser Regel konsistent (`n`), aber die Einordnung ist nur über die Doku belegt.

## Vorschlag für abapc

- Initialwert je Typ in einer Stelle festlegen (ein Modul, z. B. `codegen/layout.rs` oder eine Funktion
  `initial_value(ty)`). Deklaration, `CLEAR`, Strukturen, Attribute und `APPEND INITIAL LINE` nutzen sie.
- `IS INITIAL` vergleicht gegen diesen Initialwert, nicht gegen Leerzeichen.
- Die Laufzeit (`abap-rt`) bekommt dafür keine neue Funktion, wenn der Codegen den Vergleich mit einer festen
  Zeichenfolge (`0`-Folge bei `n`, `000000` bei `t`) bildet.
- Abgrenzung: Die Zuweisung von Zeichen an `n` (z. B. Leerzeichen, Buchstaben) ist nicht Teil dieses FR.
  Dafür gibt es keine Festlegung.

## Auswirkung

- Betroffen (grob): `abap-compiler/src/codegen/expr.rs` (`is_initial`), `abap-compiler/src/codegen/layout.rs`
  (Initialwerte in Strukturen), `abap-compiler/src/codegen/stmt.rs` (`CLEAR`, `APPEND INITIAL LINE`), Initialisierung
  der Deklarationen in `lower/`.
- Akzeptanzfälle, die dazukommen würden: `IS INITIAL` auf `n`(4) mit `0000` (wahr) und `n`(4) mit `0001` (falsch),
  `CLEAR` auf `n` und `t`, Strukturkomponente `n` nach Initialisierung, `APPEND INITIAL LINE` mit `n`-Komponente.
- Das Beispiel `cbam` bleibt bis dahin mit dem beobachteten Verhalten. Eine Expected-Datei für den Lauf mit leerem
  Berichtsjahr wird erst nach der Umsetzung angelegt.
- Verwandt: FR-007 (Initialwert numerischer Zeichenfelder, offen), FR-011 (Datum).
