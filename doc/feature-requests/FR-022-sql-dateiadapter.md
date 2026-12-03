# FR-022: SQL-Dateiadapter mit fester Satzdefinition (nur `SELECT` und `INSERT`)

Status: umgesetzt (Stufe 1 und 2), Stand 2026-12-01. Stufe 3 (`INT4`, `DEC`) ist nicht umgesetzt.
Beispiel: keines direkt. Ziel: kleine Dateien als Datenbank für Programme ohne Datenbankserver.
Stelle im Beispiel: keine.
Bezug: `doc/sql-spezifikation.md`, Abschnitte 6.1 (Adapter-Vertrag), 7.4 (Dateiadapter), 8 (Fähigkeiten), 9 (Konfiguration), 18 (Abweichungen und Annahmen).

## Problem

Für kleine Datenbestände (Stammdaten, Konfigurationslisten, Protokolle) gibt es heute nur SQLite (eigene
Datenbankdatei) und den externen Prozess-Adapter. Gewünscht ist ein einfacher Adapter: eine Textdatei mit festem
Satzaufbau, die komplett im Speicher gehalten wird. Abfragen sind `SELECT`, Änderungen sind nur `INSERT`.

## Festlegungen des Nutzers (2026-12-01)

1. **Zeichen, nicht Bytes:** Die Feldbreiten zählen Zeichen. Die Datei ist UTF-8. Umgesetzt.
2. **Zeilenende:** Jeder Satz endet mit LF. Steuerzeichen außer LF sind nicht erlaubt, also auch kein CR und kein TAB.
   Keine Binärdaten. Eine letzte Zeile ohne LF ist ein Fehler. Umgesetzt.
3. **Kleine Dateien:** Die Datei wird beim ersten Zugriff gelesen und im Speicher gehalten. Obergrenze 16 MiB,
   in der Konfiguration mit `max_bytes` überschreibbar. Umgesetzt.
4. **Fehlende Datei:** `SELECT` ist ein Laufzeitfehler mit Pfad. `INSERT` legt die Datei an. Projektfestlegung (kein
   ABAP-Standard). Umgesetzt mit dem Zusatz, dass `INSERT` die Datei beim `COMMIT WORK` anlegt, nicht schon beim ersten
   `INSERT`. Das Elternverzeichnis muss existieren.
5. **Größe:** 16 MiB Standard, je Verbindung mit `max_bytes` änderbar. Die Größe wird vor dem Lesen per Metadaten geprüft.
   Überschreitung ist ein Laufzeitfehler mit Pfad. Umgesetzt.
6. **Pufferung:** `INSERT` geht in einen Puffer je Verbindung bis `COMMIT WORK`. `ROLLBACK WORK` verwirft ihn. Der
   Puffer ist in derselben LUW sichtbar. Ein Programmende ohne `COMMIT` verwirft ihn. `COMMIT WORK` prüft die Datei
   erneut, hängt die Sätze an und ruft `sync_all` auf. Keine Pufferbegrenzung in Stufe 1 (siehe offene Punkte).
   Umgesetzt.
7. **Nicht im Umfang:** `UPDATE`, `DELETE`, `MODIFY`, `JOIN`, Aggregate, `LIKE`, `UP TO`. Die Fähigkeiten stehen in
   `Capabilities::file()`. Die Übersetzungsprüfung meldet fehlende Fähigkeiten als Übersetzungsfehler. Umgesetzt.
8. **Konfiguration:** Form siehe Abschnitt „Abweichungen“. Schlüssel für Dubletten kommen aus dem Layout (`KEYFLAG`).
   Umgesetzt.
9. **Lesen (Stufe 1):** `SELECT SINGLE`, `SELECT … ENDSELECT` (Cursor), `SELECT … INTO TABLE`, `WHERE` mit `=`, `<>`,
   `<`, `>`, `<=`, `>=`, `BETWEEN`, `IN`, `AND`, `OR`, `NOT`, `ORDER BY` aufsteigend und absteigend. Umgesetzt.
10. **Schreiben (Stufe 2):** `INSERT` einzeln und `INSERT FROM TABLE`. Dublette wie im SQLite-Adapter (Spezifikation,
    Abschnitt 18.1): Einzelsatz `SY-SUBRC` 4 ohne Ausnahme, `FROM TABLE` ohne `ACCEPTING` Laufzeitfehler `duplicate key`,
    mit `ACCEPTING` `SY-SUBRC` 4. Umgesetzt.
11. **Stufe 3** (`INT4`, `DEC`) nicht umsetzen. Nicht umgesetzt.

## Satzdefinition

- Felder und Reihenfolge stehen in der DDIC-Tabelle (`TABL`). Der Übersetzungslauf gibt sie zusammen mit den
  Schlüsselfeldern (`KEYFLAG`) als `layout` in die SQL-IR. Die Laufzeit übernimmt es und prüft die Datei dagegen.
  Hinweis (FR-031, Stufe 2c): Felder, Reihenfolge und Breiten kommen aus dem Typ-Katalog des Compilers
  (`TypeCatalog::layout_of`). Die Versätze rechnet die Laufzeit aus den Längen, die IR führt keinen Versatz.
- Breite in Zeichen: `C` = Länge, `N` = Ziffern, `D` = 8, `T` = 6.
- Jeder Satz hat genau die Summe der Breiten. Abweichende Längen sind ein Laufzeitfehler mit Zeilennummer.
- Auffüllung: `C` rechts mit Leerzeichen, `N` links mit `0`, `D` und `T` links mit `0`. Leer ist bei `D` `00000000`,
  bei `T` `000000`. Leer bei `N` und Nicht-Ziffern sind Fehler.
- Typen außer `C`, `N`, `D`, `T` (also `INT4`, `DEC`, `FLTP`, `STRG`) verhindern das Layout. Eine Anweisung auf
  diese Tabelle ist dann ein Übersetzungsfehler.

## Datei-Prüfung (Binärdaten ausschließen)

Beim ersten Zugriff und vor jedem `COMMIT WORK` wird die gesamte Datei geprüft. Fehler sind Laufzeitfehler mit Pfad und
Zeilennummer:

- Keine gültige UTF-8-Kodierung.
- Steuerzeichen U+0000 bis U+001F außer LF, sowie U+007F.
- Falsche Zeichenzahl je Satz. Eine letzte Zeile ohne LF.
- Datei größer als `max_bytes`.
- Nicht-Ziffern in `N`, `D`, `T` (Festlegung, siehe Spezifikation, Abschnitt 18.1).

## Abweichungen von der Skizze (Festlegungen der Umsetzung)

- **Konfiguration (Festlegung 8):** Die Konfiguration kennt bereits `connections` und `tables`. Deshalb statt
  `[[db.file]]`:

  ```toml
  [connections.ZFLUGDATEI]
  adapter = "file"
  path = "data/zflug.txt"
  max_bytes = 16777216        # optional

  [tables.ZFLUG]
  connection = "ZFLUGDATEI"   # target entfällt bei file
  ```

  Eine Datei-Verbindung bedient genau eine Tabelle. Mehr ist ein Konfigurationsfehler beim Laden.
- **Layout-Übergabe:** Der Compiler liefert das Layout in der IR. Die Laufzeit hat keine eigene Layoutdatei und keine
  zweite Definition der Tabelle.
- **Zusätzliche Festlegungen:** Das Schlüssel-Kennzeichen gilt auch für Felder eines `.INCLUDE`. `CLNT`, `LANG`, `CUKY`
  und `UNIT` zählen als `C`, weil der Compiler sie als Zeichenfelder führt. Der Compiler prüft das Layout
  zur Übersetzungszeit (mit `--db-config`). Die Laufzeit prüft die Datei beim ersten Zugriff gegen das Layout.

## Transaktionen (LUW)

- `INSERT` schreibt in einen Puffer je Verbindung.
- `SELECT` in derselben LUW sieht den Puffer (Lesen eigener Schreibvorgänge). Die Sätze des Puffers kommen nach den
  Dateisätzen.
- `COMMIT WORK`: Puffer wird an die Datei angehängt und mit `sync_all` gesichert, dann geleert.
- `ROLLBACK WORK`: Puffer wird verworfen.
- Ein Programmende ohne `COMMIT` verwirft den Puffer (Spezifikation, Abschnitt 18.2).
- Die Fähigkeit `rollback` ist „ja“ (Pufferlogik), `concurrent_cursors` ist „nein“.

## Stufen

- **Stufe 1 (umgesetzt):** Lesen (`SELECT SINGLE`, `SELECT … ENDSELECT`, `SELECT … INTO TABLE`, `WHERE`, `ORDER BY`),
  Layout, Prüfung.
- **Stufe 2 (umgesetzt):** `INSERT` mit Pufferlogik und `COMMIT`/`ROLLBACK`.
- **Stufe 3 (offen):** Typen `INT4`, `DEC` (Form aus `TABL`).

## Umsetzung

- Laufzeit: `abap-rt/src/sql/file.rs` (neu, `FileAdapter`), `abap-rt/src/sql/config.rs` (Adapterart `file`, `path`,
  `max_bytes`, Regel eine Tabelle), `abap-rt/src/sql/adapter.rs` (`Capabilities::file()`), `abap-rt/src/sql/kernel.rs`
  (Öffnen des Adapters), `abap-rt/src/sql/mod.rs` (Modul).
- IR: `abap-sql-ir/src/lib.rs` (`SqlRequest::layout`, `TableLayout`, `LayoutField`). `IR_VERSION` bleibt 1, die Änderung
  ist additiv.
- Compiler: `abap-compiler/src/ddic.rs` (`KEYFLAG`, Schlüssel je Struktur), `abap-compiler/src/lower/mod.rs` und
  `lower/sql.rs` (Layout an DDIC-Tabellen, nicht an reine TYPES-Tabellen), `abap-compiler/src/sqlcheck.rs` (Fähigkeiten je
  Adapterart, Layoutprüfung), `abap-compiler/src/main.rs` (übergibt die Fähigkeiten).
- Akzeptanzfälle: `tests/acceptance/m41_*` (neun Fälle). Die DDIC-Quelle liegt je Fall in `ddic/`, die Ausgangsdatei in
  `data/`, die Konfiguration in `db-config.toml`. Der Runner (`abap-compiler/tests/acceptance.rs`) kopiert `data/` und
  `db-config.toml` bei jedem Lauf in das Arbeitsverzeichnis des Falls. Der Lauf schreibt nie in den Fallordner.
- Unit-Tests: `abap-rt/src/sql/file.rs` (Satzaufteilung, Zeichenzählung, Steuerzeichen, LF, Längen, Auffüllung, Dubletten,
  Puffer, COMMIT und Prüfung beim COMMIT), `abap-rt/src/sql/config.rs`, `abap-rt/src/sql/adapter.rs`,
  `abap-sql-ir/src/lib.rs`, `abap-compiler/src/ddic.rs`, `abap-compiler/src/lower/sql.rs`, `abap-compiler/src/sqlcheck.rs`.

## Offene Punkte

- Pufferbegrenzung bei sehr vielen `INSERT` in einer LUW: nicht umgesetzt (Stufe 1).
- Keine Sperre. Gleichzeitige Schreiber sind nur durch die erneute Prüfung beim `COMMIT` abgefangen. Ein Teilschreiben
  bei einem Plattenfehler wird nicht erkannt (Spezifikation, Abschnitt 18.3).
- Surrogatpaare am Feldende: nicht geklärt (Spezifikation, Abschnitt 18.3).
- Stufe 3 (`INT4`, `DEC`).
- Erledigt: Verhalten bei fehlender Datei (Laufzeitfehler mit Pfad). Obergrenze der Dateigröße (16 MiB, `max_bytes`).
