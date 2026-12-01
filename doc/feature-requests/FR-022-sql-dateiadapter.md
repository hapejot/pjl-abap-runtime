# FR-022: SQL-Dateiadapter mit fester Satzdefinition (nur `SELECT` und `INSERT`)

Status: offen (Plan, 2026-12-01)
Beispiel: keines direkt. Ziel: kleine Dateien als Datenbank für Programme ohne Datenbankserver.
Stelle im Beispiel: keine.
Bezug: `doc/sql-spezifikation.md`, Abschnitte 6.1 (Adapter-Vertrag), 7 (Adapter), 8 (Fähigkeiten), 9 (Konfiguration).

## Problem

Für kleine Datenbestände (Stammdaten, Konfigurationslisten, Protokolle) gibt es heute nur SQLite (eigene
Datenbankdatei) und den externen Prozess-Adapter. Gewünscht ist ein einfacher Adapter: eine Textdatei mit festem
Satzaufbau, die komplett im Speicher gehalten wird. Abfragen sind `SELECT`, Änderungen sind nur `INSERT`.

## Festlegungen des Nutzers (2026-12-01)

1. **Zeichen, nicht Bytes:** Die Feldbreiten zählen Zeichen. Die Datei ist UTF-8.
2. **Zeilenende:** Jeder Satz endet mit LF. In einem Satz darf kein LF stehen. Keine Binärdaten in der Datei.
3. **Kleine Dateien:** Die gesamte Datei wird beim Öffnen in den Speicher gelesen. Eine Obergrenze ist nötig (Vorschlag: 16 MB, konfigurierbar).

## Satzdefinition

- Die Felder und ihre Reihenfolge kommen aus der DDIC-Tabelle (`TABL`). Der Adapter bildet sie nicht selbst ab.
- Feldbreite in Zeichen = Länge des DDIC-Feldes (`CHAR n` → n Zeichen, `NUMC n` → n Ziffern, `DATS` → 8, `TIMS` → 6).
- Jeder Satz hat genau die Summe der Feldbreiten in Zeichen. Ein Satz mit mehr oder weniger Zeichen ist ein Fehler
  beim Lesen (mit Zeilennummer).
- Zeichenfelder sind rechts mit Leerzeichen aufgefüllt (wie in ABAP). `NUMC` ist links mit `0` aufgefüllt.
- Andere Typen (`INT4`, `DEC`, `FLTP`, `CURR`) sind in Stufe 1 nicht im Umfang. Übersetzungsfehler.
- Schlüssel: Die Schlüsselfelder der Tabelle (`KEY`) werden für das Duplikat-Prüfen beim `INSERT` genutzt.

## Datei-Prüfung (Binärdaten ausschließen)

Beim Öffnen wird die gesamte Datei geprüft. Fehler sind Laufzeitfehler mit Pfad und Zeilennummer:

- Keine gültige UTF-8-Kodierung.
- Steuerzeichen U+0000 bis U+001F außer LF, sowie U+007F. Also auch CR und TAB.
- Falsche Zeichenzahl je Satz.
- Datei größer als die Obergrenze.

Diese Prüfung läuft auch vor dem Schreiben nach dem Puffern, damit beim `INSERT` kein ungültiger Satz entsteht.

## Umfang

- `SELECT SINGLE` (Schlüssel vollständig angegeben oder nicht), `SELECT … ENDSELECT` als Cursor über den
  Adapter-Vertrag (Abschnitt 6.2), `SELECT … INTO TABLE`.
- `WHERE` mit `=`, `<>`, `<`, `>`, `<=`, `>=`, `BETWEEN`, `IN`, `AND`, `OR`, `NOT`. Vergleiche wie in ABAP
  (Zeichenfelder mit Leerzeichen-Auffüllung).
- `ORDER BY` für Spalten der Tabelle, aufsteigend und absteigend.
- `INSERT` einzeln und `INSERT FROM TABLE`. Duplikat: `SY-SUBRC` 4 bei `ACCEPTING DUPLICATE KEYS`, sonst Laufzeitfehler
  (wie SQLite-Adapter, Abschnitt 18.1).

**Nicht im Umfang:** `UPDATE`, `DELETE`, `MODIFY` (Übersetzungsfehler, weil die Fähigkeit fehlt), `JOIN`,
Aggregate, `GROUP BY`, Unterabfragen, `LIKE`-Escape.

## Transaktionen (LUW)

- `INSERT` schreibt in einen Puffer je Verbindung.
- `SELECT` in derselben LUW sieht den Puffer (Lesen eigener Schreibvorgänge).
- `COMMIT WORK`: Puffer wird an die Datei angehängt und mit `fsync` gesichert, dann geleert.
- `ROLLBACK WORK`: Puffer wird verworfen.
- Ein Programmende ohne `COMMIT` verwirft den Puffer. Das folgt Abschnitt 18.2 der SQL-Spezifikation.
- Die Fähigkeit `rollback` ist „ja“ (Pufferlogik), `concurrent_cursors` ist „nein“.

## Konfiguration und Schnittstelle

- Neue Adapterart `file` in `flug.toml`, je Tabelle ein Pfad. Beispiel: `[[db.file]] table = "ZKUNDE" path = "data/zkunde.txt"`.
- Die Satzdefinition kommt aus dem Übersetzungslauf (DDIC-Layout). Beim Start prüft die Laufzeit, ob die Datei
  dazu passt.
- Die Datei darf nicht existieren, wenn sie gelesen wird. `INSERT` legt eine leere Datei an (Vorschlag). Ob das
  der Standard-Fall sein soll, ist offen.
- Umsetzung: Rust in `abap-rt/src/sql/file.rs`, Verbindung über den Adapter-Vertrag (Abschnitt 6.1). Kein externer Prozess.

## Stufen

- **Stufe 1:** Lesen (`SELECT SINGLE`, `SELECT … ENDSELECT`, `SELECT … INTO TABLE`, `WHERE`, `ORDER BY`), Layout, Prüfung.
- **Stufe 2:** `INSERT` mit Pufferlogik und `COMMIT`/`ROLLBACK`.
- **Stufe 3:** Typen `INT4`, `DEC` (Form aus `TABL`).

## Auswirkung

- `abap-rt/src/sql/file.rs` (neu), `abap-rt/src/sql/config.rs` (Adapterart), `abap-rt/src/sql/mod.rs`.
- `abap-compiler/src/sqlcheck.rs` und `lower/sql.rs` (Fähigkeitsprüfung, Layout aus `TABL`).
- `doc/sql-spezifikation.md`: Abschnitt 7.4 (Dateiadapter), Abschnitt 8 (Fähigkeiten), Abschnitt 18.1 (Abweichungen).
- Akzeptanzfälle (Präfix `m41_`, Zahl vorläufig): `m41_file_select_single`, `m41_file_select_loop`,
  `m41_file_insert_commit`, `m41_file_insert_rollback`, `m41_file_select_sees_own_insert`,
  `m41_error_file_update_not_supported` (Übersetzungsfehler), `m41_error_file_binary_content` (Laufzeitfehler),
  `m41_error_file_record_length` (Laufzeitfehler), `m41_error_file_duplicate_key`.
- Unit-Tests für Satzaufteilung, Zeichenprüfung und Auffüllung.

## Offene Punkte

- Verhalten bei fehlender Datei beim `SELECT` (Vorschlag: Laufzeitfehler mit Pfad).
- Obergrenze der Dateigröße (Vorschlag 16 MB) und Angabe in der Konfiguration.
- Ob der Puffer bei sehr vielen INSERTs in einer LUW begrenzt werden muss.
