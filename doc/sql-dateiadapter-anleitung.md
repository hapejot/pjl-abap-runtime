# SQL-Dateiadapter: Anleitung für Anwender

Diese Anleitung zeigt, wie ein ABAP-Programm eine Textdatei wie eine kleine Datenbanktabelle nutzt. Sie richtet sich an
Entwickler, die mit `abapc` übersetzen. Die technische Spezifikation steht in
[sql-spezifikation.md](sql-spezifikation.md), Abschnitt 7.4. Der Hintergrund ist in [FR-022](feature-requests/FR-022-sql-dateiadapter.md) beschrieben.

## 1. Wozu der Dateiadapter dient

Der Dateiadapter speichert eine DDIC-Tabelle als Textdatei. Man braucht dafür keinen Datenbankserver. Er passt für
kleine Bestände wie Stammdaten, Konfigurationslisten oder Protokolle.

Er ist nicht für große Datenmengen gedacht. Die Datei darf höchstens 16 MiB groß sein (einstellbar, siehe Abschnitt 6).
Er kennt außerdem nur einen Teil der Open-SQL-Anweisungen (Abschnitt 5).

## 2. Voraussetzungen

Der Dateiadapter arbeitet nur mit einer DDIC-Tabelle, deren Felder einen festen, einfachen Aufbau haben:

| ABAP-Typ (DDIC) | Breite in der Datei | Format                                     |
| --------------- | ------------------- | ------------------------------------------ |
| `CHAR`          | Länge des Feldes    | Zeichen, rechts mit Leerzeichen aufgefüllt |
| `NUMC`          | Anzahl Ziffern      | nur Ziffern, links mit `0` aufgefüllt      |
| `DATS`          | 8                   | `JJJJMMTT`, nur Ziffern                    |
| `TIMS`          | 6                   | `HHMMSS`, nur Ziffern                      |

Hat eine Tabelle ein anderes Feld (zum Beispiel `INT4`, `DEC`, `STRG`, `FLTP`), gibt es für sie kein Layout. Eine Anweisung
auf diese Tabelle ist dann ein Übersetzungsfehler.

Die Reihenfolge der Felder in der Datei ist die Reihenfolge in der DDIC-Tabelle. Die Felder mit `KEYFLAG = X` bilden
den Schlüssel. Er ist die Grundlage der Dublettenprüfung beim `INSERT`.

Die DDIC-Tabelle liegt als abapGit-XML in einem DDIC-Ordner des Projekts (zum Beispiel `ddic/zflug.tabl.xml`). Die
Übersetzung liest das Layout daraus.

## 3. Schritt für Schritt

### 3.1 Datendatei anlegen

Die Datei enthält einen Satz je Zeile. Jeder Satz hat genau die Breite, die die DDIC-Tabelle vorgibt. Für
`ZFLUG` (CARRID `CHAR 3`, CONNID `NUMC 4`, FLDATE `DATS`, ORT `CHAR 5`) ergibt das 20 Zeichen je Satz:

```
LH 040020261201HAM  
LH 040120261202FRA  
LH 040220261203MUC  
AF 010020261204CDG  
```

Die Zeilen sind so aufgebaut: `LH ` (Carrier, drei Zeichen), `0400` (Verbindung), `20261201` (Datum), `HAM  ` (Ort, fünf
Zeichen mit Leerzeichen am Ende). Jede Zeile endet mit einem Zeilenumbruch.

**Achtung beim Speichern:** Die Datei muss UTF-8 sein und ausschließlich LF als Zeilenende haben. Editoren, die CRLF
(Windows) schreiben, machen die Datei ungültig. Auch Tabulatoren und andere Steuerzeichen sind nicht erlaubt. Die letzte
Zeile braucht ebenfalls einen Zeilenumbruch.

### 3.2 Konfiguration schreiben

Die Verbindung steht in einer TOML-Datei, nicht im ABAP-Quelltext. Ein Beispiel `flug.toml`:

```toml
[connections.DEFAULT]
adapter = "file"
path = "data/zflug.txt"       # relativ zu dieser Konfigurationsdatei

[tables.ZFLUG]
connection = "DEFAULT"
```

- `adapter = "file"` wählt den Dateiadapter.
- `path` ist der Pfad zur Datendatei. Er wird relativ zum Ordner der Konfigurationsdatei aufgelöst.
- `[tables.ZFLUG]` ordnet die DDIC-Tabelle der Verbindung zu. Die Datei bedient genau eine Tabelle je Verbindung.
- Bei der Datei ist `target` nicht nötig. Ohne Angabe ist der Name der Datei der DDIC-Name in Kleinbuchstaben.
- Eine Verbindung darf keine Passwörter enthalten. Der Dateiadapter braucht keine.

### 3.3 Übersetzen

Für eine einzelne ABAP-Datei übergibt man den DDIC-Ordner und optional die Konfiguration:

```
abapc prog.abap -o prog.exe --ddic ddic --db-config flug.toml
```

- `--ddic` liefert das Layout der Tabellen. Ohne diese Angabe meldet der Compiler `has no DDIC layout`.
- `--db-config` prüft die SQL-Anweisungen schon beim Übersetzen gegen die Konfiguration und die Fähigkeiten des
  Adapters. Ohne diese Angabe findet die Prüfung erst beim Start statt. Bei einem ZIP-Export mit abapGit-Ordner
  wird das DDIC aus dem Export gelesen, `--ddic` entfällt dann.

### 3.4 Starten

Das Programm liest seine Konfiguration beim Start. Die Suche läuft in dieser Reihenfolge:

1. Die Umgebungsvariable `ABAPC_DB_CONFIG`, wenn sie gesetzt ist. Die Datei muss dann existieren.
2. `<Programm>.toml` neben der EXE, zum Beispiel `prog.toml` neben `prog.exe`.
3. `<Programm>.toml` im aktuellen Arbeitsverzeichnis.

Findet das Programm keine Konfiguration und greift es auf eine Verbindung zu, bricht es mit einer Fehlermeldung ab.

```
prog.exe
```

## 4. Lesen und Schreiben

### 4.1 Lesen

Unterstützt werden:

- `SELECT SINGLE` mit `WHERE`
- `SELECT ... ENDSELECT` (Schleife über die Sätze)
- `SELECT ... INTO TABLE` mit `WHERE` und `ORDER BY`

```abap
SELECT SINGLE * FROM zflug INTO ls_flug
  WHERE carrid = 'LH' AND connid = '0401'.
IF sy-subrc = 0.
  WRITE / ls_flug-ort.
ENDIF.

SELECT * FROM zflug INTO TABLE lt_flug
  WHERE carrid = 'LH' ORDER BY connid DESCENDING.
```

In `WHERE` sind `=`, `<>`, `<`, `>`, `<=`, `>=`, `BETWEEN`, `IN`, `AND`, `OR` und `NOT` erlaubt.

Ein Treffer setzt `SY-SUBRC` auf 0 und `SY-DBCNT` auf die Anzahl der Sätze. Ohne Treffer ist `SY-SUBRC` 4. Das ist
kein Fehler.

### 4.2 Schreiben

```abap
INSERT INTO zflug VALUES ls_flug.      " einzelner Satz
INSERT zflug FROM TABLE lt_flug.       " mehrere Sätze
COMMIT WORK.
```

- Neue Sätze stehen zunächst nur im Puffer der Verbindung. Sie werden erst mit `COMMIT WORK` in die Datei geschrieben.
- `ROLLBACK WORK` verwirft den Puffer.
- Endet das Programm ohne `COMMIT WORK`, sind die Sätze verloren.
- Eine `SELECT` in derselben Arbeitseinheit sieht die gepufferten Sätze.
- Beim ersten `COMMIT WORK` legt der Adapter die Datei an, falls sie fehlt. Der Ordner muss dafür existieren.

Dublette bei einem einzelnen `INSERT`: `SY-SUBRC` ist 4, das Programm läuft weiter. Bei `INSERT ... FROM TABLE` ohne
`ACCEPTING DUPLICATE KEYS` bricht das Programm mit `duplicate key` ab. Mit `ACCEPTING DUPLICATE KEYS` läuft es weiter,
und `SY-SUBRC` ist 4, wenn es Dubletten gab.

## 5. Was der Dateiadapter nicht kann

Diese Anweisungen sind Übersetzungsfehler oder Laufzeitfehler mit einem Hinweis auf den Adapter:

| Nicht unterstützt                                                        | Folge                           |
| ------------------------------------------------------------------------ | ------------------------------- |
| `UPDATE`, `DELETE`, `MODIFY`                                             | Fehler, auch bei Einzelsätzen   |
| `LIKE` in `WHERE`                                                        | Fehler                          |
| `UP TO n ROWS`                                                           | Fehler                          |
| `JOIN`, Aggregate, `GROUP BY`, `HAVING`, Unterabfragen                   | Fehler                          |
| Mehrere Tabellen in einer Datei                                          | Konfigurationsfehler beim Laden |
| Tabellen mit Feldern, die kein Layout haben (`INT4`, `DEC`, `STRG`, ...) | Übersetzungsfehler              |

Die Datei hat keine Sperre. Wenn zwei Programme gleichzeitig dieselbe Datei schreiben, ist das nicht abgesichert.

## 6. Grenzen und Konfiguration

- `max_bytes` begrenzt die Dateigröße. Der Standard ist 16 MiB (16777216 Bytes). Wird die Grenze überschritten, bricht das
  Programm mit einem Fehler ab, der die Größe und die Grenze nennt. Der Wert muss mindestens 1 sein:

  ```toml
  [connections.DEFAULT]
  adapter = "file"
  path = "data/zflug.txt"
  max_bytes = 4194304
  ```

- `max_bytes` gibt es nur beim Dateiadapter. Bei anderen Adaptern ist die Angabe ein Konfigurationsfehler.
- Die Datei wird beim ersten Zugriff gelesen und geprüft, danach im Speicher gehalten.

## 7. Fehlermeldungen

Die Meldungen sind englisch und nennen Pfad und Zeile, wenn es um den Inhalt der Datei geht.

| Meldung                                                                         | Bedeutung                                                                | Abhilfe                                                      |
| ------------------------------------------------------------------------------- | ------------------------------------------------------------------------ | ------------------------------------------------------------ |
| `file not found: <Pfad>`                                                        | Die Datei fehlt beim `SELECT`.                                           | Pfad in der Konfiguration prüfen.                            |
| `invalid data in <Pfad> at line <n>: record has <x> characters, expected <y>`   | Eine Zeile hat die falsche Breite.                                       | Zeile korrigieren, Felder auffüllen.                         |
| `invalid data in <Pfad> at line <n>: field <Feld> is not numeric`               | Ein `NUMC`-, `DATS`- oder `TIMS`-Feld enthält etwas anderes als Ziffern. | Zeile korrigieren.                                           |
| `invalid data in <Pfad> at line <n>: control character U+<Code> is not allowed` | Die Datei enthält ein Steuerzeichen, zum Beispiel CR oder TAB.           | Mit LF als Zeilenende speichern.                             |
| `file <Pfad> has <n> bytes, the limit is <m> bytes (max_bytes)`                 | Die Datei ist zu groß.                                                   | `max_bytes` erhöhen oder die Datei verkleinern.              |
| `duplicate key`                                                                 | Ein `INSERT FROM TABLE` trifft einen vorhandenen Schlüssel.              | Schlüssel prüfen oder `ACCEPTING DUPLICATE KEYS` verwenden.  |
| `no DDIC layout for table <Name>`                                               | Für die Tabelle fehlt das Layout.                                        | `--ddic` angeben und die Tabelle auf zulässige Typen prüfen. |
| `cannot write file <Pfad>`                                                      | Der Adapter kann die Datei beim `COMMIT WORK` nicht schreiben.           | Rechte und Ordner prüfen.                                    |

Eine Anweisung, die der Adapter nicht unterstützt, meldet einen Fehler der Form `<Anweisung> is not supported by the file adapter`.

## 8. Vollständiges Beispiel

Ordnerstruktur. Die Konfiguration heißt wie das Programm, damit sie ohne Umgebungsvariable gefunden wird:

```
flug/
  prog.exe
  prog.toml
  data/zflug.txt
  ddic/zflug.tabl.xml
```

Programm (`prog.abap`):

```abap
REPORT zflug_demo.
DATA ls_flug TYPE zflug.
START-OF-SELECTION.
  SELECT SINGLE * FROM zflug INTO ls_flug
    WHERE carrid = 'LH' AND connid = '0401'.
  IF sy-subrc = 0.
    WRITE / ls_flug-ort.
  ENDIF.
```

Übersetzen und starten:

```
abapc prog.abap -o flug/prog.exe --ddic flug/ddic --db-config flug/prog.toml
cd flug
prog.exe
```

Ausgabe: `FRA`.
