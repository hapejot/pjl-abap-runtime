# Dynpro-Tabellenkontrolle: Vorschlag

Stand: 2026-11-29. Status: **Vorschlag**, noch nicht umgesetzt. Die Festlegungen und der Klärungsstand stehen in
[FR-017](feature-requests/FR-017-dynpro-tabellenkontrolle.md). Dieser Entwurf folgt dem FR.

Ergänzt [dynpro-spezifikation.md](dynpro-spezifikation.md), Abschnitt 10, Phase 3.
Kennzeichnung wie in [README.md](README.md): **Entscheidung** ist eine Projektentscheidung. **zu prüfen** ist Verhalten, das nicht belegt ist.

## 1. Ziel und Abgrenzung

Ein Dynpro zeigt die Zeilen einer internen Tabelle untereinander, mit Eingabe- und Ausgabespalten, wie die
Tabellenkontrolle (`TABLEVIEW`) im SAP-Standard.

- **Stufe A (MVP):** Ausgabe und Eingabe je Spalte, Blättern mit Cursor und Bild-Tasten, Werte je Zeile über die Workarea.
- **Stufe B:** Zeilen einfügen und löschen durch den Benutzer, Markierungsspalte, Spalten zur Laufzeit ein- und ausblenden,
  horizontales Scrollen.
- **Nicht im Umfang:** Mehrzeilige Zeilen, Sortierung und Filter in der Oberfläche, ALV.

**Abhängigkeit:** Fehler je Zeile brauchen `FIELD` und `CHAIN` aus Phase 2.

## 2. ABAP-Seite (Standard)

```abap
REPORT zpos_demo.

TYPES: BEGIN OF ty_pos,
         matnr TYPE c LENGTH 18,
         menge TYPE i,
         meins TYPE c LENGTH 3,
       END OF ty_pos.

DATA: gt_pos  TYPE TABLE OF ty_pos,
      gs_pos  TYPE ty_pos,
      ok_code TYPE sy-ucomm.

CONTROLS tc_pos TYPE TABLEVIEW USING SCREEN 0200.

START-OF-SELECTION.
  APPEND INITIAL LINE TO gt_pos.
  CALL SCREEN 0200.

MODULE status_0200 OUTPUT.
  SET PF-STATUS 'STATUS_0200'.
ENDMODULE.

MODULE pos_pbo OUTPUT.
  " gs_pos ist die Zeile, die gerade angezeigt wird.
ENDMODULE.

MODULE pos_pai INPUT.
  " gs_pos enthält die Eingabe dieser Zeile.
ENDMODULE.

MODULE user_command_0200 INPUT.
  ok_code = sy-ucomm.
  CLEAR sy-ucomm.
ENDMODULE.
```

Die Gesamtzahl der Zeilen setzt `LOOP AT gt_pos` in PBO selbst (`tc_pos-lines`). Die sichtbare Zahl liefert `SY-LOOPC`.

## 3. Layout in `.dynp`

### 3.1 Grammatik (Ergänzung zu 4.2)

```
element      = text | feld | taste | rahmen | tabelle .
tabelle      = "TABLECONTROL" name zeile spalte "ROWS" anzahl NL
               { spalte_def }
               "ENDTABLECONTROL" NL .
spalte_def   = "COLUMN" komponente "WIDTH" breite [ "HEADER" zeichenkette ] { feldattribut } NL .
komponente   = name "-" name .                        "Komponente der Workarea

flow         = "FLOW" NL
               { "PROCESS" ( "BEFORE OUTPUT" | "AFTER INPUT" ) NL
                 { "MODULE" name [ "AT" "EXIT-COMMAND" ] NL
                 | schleife } }
               "ENDFLOW" NL .
schleife     = "LOOP" "AT" name [ "INTO" name "WITH" "CONTROL" name ] NL
               { "MODULE" name NL }
               "ENDLOOP" NL .
```

- In PBO steht `INTO ... WITH CONTROL`. In PAI steht nur `LOOP AT name`. Ein `WITH CONTROL` in PAI ist ein Übersetzungsfehler.
- Der Schleifenkörper enthält nur Modulaufrufe.

### 3.2 Beispiel

```
DYNPRO 0200
  SIZE 20 80
  TITLE 'Positionen'

  TABLECONTROL TC_POS 4 2 ROWS 10
    COLUMN GS_POS-MATNR WIDTH 18 HEADER 'Material' INPUT
    COLUMN GS_POS-MENGE WIDTH 11 HEADER 'Menge'    INPUT
    COLUMN GS_POS-MEINS WIDTH 3  HEADER 'ME'       OUTPUT
  ENDTABLECONTROL

  BUTTON 17 2 'Sichern' CODE SAVE

  FLOW
    PROCESS BEFORE OUTPUT
      MODULE STATUS_0200
      LOOP AT GT_POS INTO GS_POS WITH CONTROL TC_POS
        MODULE POS_PBO
      ENDLOOP
    PROCESS AFTER INPUT
      LOOP AT GT_POS
        MODULE POS_PAI
      ENDLOOP
      MODULE USER_COMMAND_0200
  ENDFLOW
ENDDYNPRO
```

Ergebnis im Terminal: Kopfzeile in Zeile 4, zehn Datenzeilen in den Zeilen 5 bis 14.

### 3.3 Regeln für Spalten

- **Breite steht in der `.dynp`.** `WIDTH n` ist die Anzahl Zellen der Spalte. Sie ist Pflicht. Mindestens die Anzeigebreite
  des Typs (Tabelle 4.7 der Spezifikation: `i` 11, `d` 10, `c LENGTH n` n). Kleiner ist ein Übersetzungsfehler. Größer lässt
  die Restzellen leer. Spalten sind durch ein Leerzeichen getrennt.
- **Spalte gehört zur Schleife.** `GS_POS-MATNR` muss Komponente der `INTO`-Workarea der PBO-Schleife sein.
- **Kopfzeile** liegt auf der Position der Tabellenkontrolle, Datenzeilen folgen. `ROWS` zählt die Datenzeilen.
- **Attribute je Spalte:** `INPUT`, `OUTPUT`, `REQUIRED`, `INTENSIFIED`, `COLOR`, `INVISIBLE` (statisch).

## 4. Laufzeitmodell

### 4.1 Zeilen und Blättern

- `TOP_LINE` ist der Index (1-basiert) der ersten sichtbaren Tabellenzeile.
- `SY-LOOPC` ist die Zahl der sichtbaren Zeilen (`ROWS`). Sichtbar sind die Indizes `TOP_LINE` bis `TOP_LINE + SY-LOOPC − 1`.
- `LINES` der Steuerstruktur ist die Gesamtzahl der Tabelleneinträge. Die Laufzeit setzt sie beim `LOOP AT` auf die Zeilenzahl
  der Tabelle (Belegt, siehe FR-017).
- `CURRENT_LINE` ist schreibgeschützt und absolut: `SY-STEPL + TOP_LINE − 1`.
- Tasten (**Projektfestlegung**, nicht SAP-belegt): Pfeil auf und ab bewegt den Cursor. Am sichtbaren Rand scrollt die
  Ansicht um eine Zeile. Bild auf und ab verschiebt `TOP_LINE` um `SY-LOOPC`. Tab: nächste Eingabespalte; Verhalten nach der
  letzten Spalte ist zu prüfen.
- Zeilen ohne Tabelleneintrag bleiben leer. Für sie gibt es keinen Schleifendurchlauf: keine PBO-Module, keine Übertragung,
  keine Prüfung im PAI.

### 4.2 Steuerstruktur

`CONTROLS tc_pos TYPE TABLEVIEW` nutzt den DDIC-Typ `CXTAB_CONTROL`. Die Laufzeit liest `TOP_LINE` vor der Anzeige und
schreibt `TOP_LINE`, `CURRENT_LINE` und `LINES` zurück. Das Programm darf `TOP_LINE` setzen (wirksam im nächsten PBO).

### 4.3 Werte je Zeile

Die Workarea ist für alle Zeilen dieselbe Variable. Die Laufzeit darf also keine Zeiger auf einzelne Zeilen halten.

- **PBO:** Für jede sichtbare Zeile mit Eintrag kopiert der Codegen die Zeile in die Workarea, ruft die PBO-Module auf
  und übergibt die Zeile an die Laufzeit. Die Laufzeit formatiert die Werte sofort in die Zellen dieser Zeile.
- **PAI:** Für jede Zeile mit Eintrag überträgt die Laufzeit die Eingaben in die Workarea, vor den PAI-Modulen dieser Zeile.
- **Prüfung `REQUIRED`:** Sie läuft vor dem PAI, wie in Abschnitt 6.4 der Spezifikation. Ob sie in leeren Zeilen wirkt, ist
  zu prüfen. Nach Festlegung 9 gilt: keine Prüfung in leeren Zeilen.
- **Fehler je Zeile:** `FIELD f MODULE m` mit `MESSAGE E` (Phase 2, Abschnitt 12a). Nur das betroffene Feld wird wieder
  eingabebereit, die PAI-Ablaufliste läuft ab dem Feld weiter. Ein Schleifenabbruch ist nicht vorgesehen.

### 4.4 Adressen: Versatz statt fester Adresse

Heute bekommt `abap_rt_screen_field` eine feste Adresse (Spezifikation 8.2). Das reicht für Tabellen nicht, weil sich die
Workarea je Zeile ändert. Spalten speichern den **Versatz** der Komponente in der Workarea. Die Laufzeit bekommt die
Basisadresse je Zeile vom Codegen. Die Adresse einer Zelle ist `Basis + Versatz`.

## 5. Umsetzung (Skizze für Compiler und ABI)

Namen und Argumente sind ein Entwurf. Endgültig beim Codegen. Konventionen wie in 8.2 (UTF-16, `abap_rt_`-Präfix).

```
abap_rt_screen_tc(no: u32, tc: *const u16, tc_len: u64,
                  row: u32, col: u32, rows: u32, ctrl: *mut u8)
    -- Anfang einer Tabellenkontrolle. rows: sichtbare Datenzeilen (ROWS). ctrl: CONTROLS-Struktur

abap_rt_screen_tc_column(no: u32, tc: *const u16, tc_len: u64, offset: u32,
                         name: *const u16, name_len: u64,
                         header: *const u16, header_len: u64,
                         width: u32, abap_type: u32, length: u32, decimals: u32, attrs: u32)
    -- offset: Versatz in der Workarea

abap_rt_screen_tc_end(no: u32, tc: *const u16, tc_len: u64)

abap_rt_tc_loop_begin(tc: *const u16, tc_len: u64, table: *const u8, ctrl: *mut u8) -> u32
    -- setzt ctrl.lines = Zeilenzahl der Tabelle, liest ctrl.top_line, gibt Zahl der sichtbaren Zeilen mit Eintrag zurück

abap_rt_tc_loop_row(tc: *const u16, tc_len: u64, index: u32, wa: *mut u8)
    -- kopiert Tabellenzeile top_line + index in die Workarea, setzt SY-STEPL

abap_rt_tc_row_show(tc: *const u16, tc_len: u64, index: u32, wa: *const u8)
    -- PBO: Zeile aus Workarea in die Zellen der Zeile

abap_rt_tc_row_read(tc: *const u16, tc_len: u64, index: u32, wa: *mut u8) -> u32
    -- PAI: Eingaben der Zeile in die Workarea; 0 = ok, sonst Fehler

abap_rt_tc_loop_end(tc: *const u16, tc_len: u64, ctrl: *mut u8)
    -- schreibt top_line, current_line zurück
```

Die Systemfelder `SY-LOOPC` und `SY-STEPL` kommen zur bestehenden `abap_rt_screen_sy`-Registrierung hinzu.

## 6. Prüfungen beim Übersetzen

Jede Verletzung ist ein Übersetzungsfehler mit englischer Meldung, Datei, Zeile und Spalte.

- `CONTROLS` ist im Programm deklariert, nur mit `TABLEVIEW`. Der Name ist eindeutig.
- Jedes `CONTROLS` ist einer Tabellenkontrolle im `.dynp` zugeordnet, und `USING SCREEN` passt zur Dynpro-Nummer.
- Eine Tabellenkontrolle hat eine PBO-Schleife **und** eine PAI-Schleife. Fehlt eine, ist das ein Fehler.
- Die PBO-Schleife hat `INTO` und `WITH CONTROL`. Die PAI-Schleife hat kein `WITH CONTROL`.
- Die Workarea passt zum Zeilentyp der Tabelle. Spalten gehören zur Workarea der Schleife. Jede Komponente höchstens einmal.
- `WIDTH` ist angegeben und mindestens so groß wie die Anzeigebreite des Typs.
- Spaltentypen nach Tabelle 4.7. `string` ist nicht erlaubt.
- Breite gesamt: Summe der Spaltenbreiten plus Trennzeichen passt in `SIZE`.
- Höhe: Kopfzeile und `ROWS` passen in den Dynpro-Bereich. Keine Überlappung mit anderen Elementen (4.6).
- Genau eine Tabellenkontrolle je Dynpro. **Projektentscheidung**, SAP erlaubt mehrere.

## 7. Umfang nach Stufen

| Stufe | Inhalt |
|---|---|
| **A (MVP)** | `CONTROLS ... TYPE TABLEVIEW`, `TABLECONTROL ... ROWS`, Schleifen in PBO und PAI, Spalten `INPUT`/`OUTPUT`/`REQUIRED`/`INTENSIFIED`/`COLOR`/`INVISIBLE`, Blättern mit Cursor, Bild auf/ab, Tab. Steuerstruktur mit `TOP_LINE`, `CURRENT_LINE`, `LINES`, `SY-LOOPC`, `SY-STEPL`. Fehler je Zeile erst mit Phase 2. |
| **B** | Zeilen einfügen und löschen durch den Benutzer, Markierungsspalte, Spalten zur Laufzeit ein- und ausblenden, `ON CHAIN-REQUEST` in der Schleife, horizontales Scrollen, ggf. mehrere Tabellen je Dynpro. |

## 8. Festlegungen

Entschieden (Details in FR-017):

1. Spaltenbreite aus der `.dynp` (`WIDTH`).
2. `ROWS n` in der `.dynp` für die sichtbare Höhe. Gesamtzahl aus dem Programm.
3. Fehlende PBO- oder PAI-Schleife ist ein Fehler.
4. Fehler je Zeile über `FIELD … MODULE` bzw. `CHAIN`.
5. Genau eine Tabellenkontrolle je Dynpro (Projektentscheidung).
6. Kein Einfügen/Löschen durch den Benutzer in Stufe A.
7. Kein horizontales Scrollen in Stufe A.
8. Scrollen am Rand um eine Zeile (Projektfestlegung).
9. Leere Zeilen: keine PBO-Module, keine Übertragung, keine Prüfung.
10. Header als Literal.

Offen: Zielrelease. Die Belege stammen aus SAP Library 4.7 und älteren Releases.

## 9. Klärungsstand

Belegt und unbelegt ist in FR-017 festgehalten. Unbelegt sind: Tab nach der letzten Spalte, automatisches Scrollen am
Cursorrand, Eingaben und `REQUIRED` in leeren Zeilen, der Beispielwiderspruch bei `TOP_LINE = 0`, und der Aufbau von
`CXTAB_CONTROL` im Zielrelease. Sie sind am SAP-System zu prüfen, sobald `sap-adt` erreichbar ist.

## 10. Tests

Akzeptanzfälle nach Schema (`tests/acceptance/<fall>/`). Die Nummer wird bei Umsetzung vergeben. Die Fälle stehen in FR-017.
Das Eingabeskript (9.3) braucht zusätzlich `PAGEUP` und `PAGEDOWN`.
