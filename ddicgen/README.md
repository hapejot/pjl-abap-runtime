# ddicgen

Erzeugt aus einer kurzen Tabellenbeschreibung die abapGit-Dateien für Tabelle (TABL), Datenelement (DTEL) und
Domäne (DOMA) sowie ein `CREATE TABLE`-Skript. Die Ausgabe entspricht den vorhandenen Dateien in `poc-crm/ddic`
(byte-genau geprüft für `ZKUNDE`).

## Aufruf

    cargo run -p ddicgen -- tabellen.tabdef --ddic poc-crm/ddic --sql poc-crm/neu.sql

| Option | Bedeutung |
|---|---|
| `<EINGABE>` | Tabellenbeschreibung (Textdatei, siehe unten) |
| `--ddic <ORDNER>` | Zielordner für die XML-Dateien. Standard: `ddic` |
| `--sql <DATEI>` | `CREATE TABLE`-Skript in diese Datei schreiben. Ohne Option auf die Standardausgabe |
| `--force` | Vorhandene Dateien überschreiben. Ohne Option bricht das Tool ab, bevor es etwas schreibt |

Meldungen sind englisch. Ein Fehler nennt die Zeile der Eingabe.

## Eingabeformat

- `TABLE <name>` beginnt eine Tabelle. Mehrere Tabellen dürfen in einer Datei stehen.
- Jede weitere Zeile ist ein Feld: `<feld> <typ> [länge] [nachkommastellen] [KEY] [ELEMENT <name>]`
- `#` leitet einen Kommentar ein. Leerzeilen sind erlaubt. Groß- und Kleinschreibung spielt keine Rolle.

| Typ | Angabe | Bedeutung |
|---|---|---|
| `CHAR` | `CHAR 30` | Zeichen, Länge 1 bis 255 |
| `NUMC` | `NUMC 6` | Ziffernfolge, Länge 1 bis 255 |
| `DEC` | `DEC 15 2` | Zahl mit fester Genauigkeit, Länge 1 bis 31, Nachkommastellen optional (Standard 0) |
| `DATS` | `DATS` | Datum, 8 Stellen |
| `TIMS` | `TIMS` | Uhrzeit, 6 Stellen |
| `INT1`, `INT2`, `INT4`, `INT8` | `INT4` | Ganzzahl |

Optionen nach dem Typ:

- `KEY`: Schlüsselfeld. Schlüsselfelder müssen vor allen anderen Feldern stehen, sonst meldet das Tool einen Fehler.
  Jede Tabelle braucht mindestens ein Schlüsselfeld.
- `ELEMENT <name>`: Datenelement selbst benennen. Ohne Angabe heißt es `ZE_<FELD>`, die Domäne `ZD_<FELD>`.
  Ein Element darf in mehreren Tabellen vorkommen, dann aber nur mit demselben Typ. Das Tool erzeugt es einmal.

### Beispiel

    # Kunde und Buchung
    TABLE ZKUNDE
      KUNNR   INT4 KEY
      NAME    CHAR 30
      ORT     CHAR 30
      UMSATZ  DEC 15 2

    TABLE ZBUCHUNG
      BELEGNR INT4 KEY
      KUNNR   INT4                       # gleiches Element wie in ZKUNDE, wird nur einmal erzeugt
      SOLL    CHAR 4 ELEMENT ZE_KONTO    # Soll und Haben teilen sich ein Datenelement
      HABEN   CHAR 4 ELEMENT ZE_KONTO
      BETRAG  DEC 15 2
      BUCHDAT DATS

## Ausgabe

Für jede Tabelle `zkunde` entsteht `zkunde.tabl.xml`. Für jedes Datenelement entstehen `ze_<name>.dtel.xml` und
`zd_<name>.doma.xml`. Die Namen sind klein, wie abapGit sie schreibt. Das SQL-Skript ist für den SQLite-Adapter
(`poc-*/db.sql`) geschrieben: Schlüssel als `PRIMARY KEY`, alle Spalten `NOT NULL`, Ganzzahlen als `INTEGER`,
alle anderen Typen als `TEXT` (Zahlen mit fester Genauigkeit und Datumswerte als Text, wie in
`doc/sql-spezifikation.md` beschrieben).

## Grenzen

- Nicht unterstützt: `CURR`, `QUAN`, `FLTP`, `RAW`, Includes, Fremdschlüssel, Beschreibungstexte.
- Bestehende SAP-Datenelemente (z. B. `MATNR`) lassen sich nicht referenzieren. Das Tool erzeugt immer eigene
  Elemente mit eigenen Domänen.
- Das SQL-Skript enthält nur `CREATE TABLE`, keine Startdaten.
- Die Prüfung ist fachlich, nicht gegen ein SAP-System. Die Ausgabe vor der produktiven Verwendung prüfen.
