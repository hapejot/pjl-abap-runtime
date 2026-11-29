# Finanz-Demo (ABAP, abapc)

Kleine Buchführung für den ABAP-Compiler: Sachkonten und Buchungen in SQLite, Bedienung über Dynpros (Terminal, crossterm).
Am Ende schreibt das Programm einen Bericht als WRITE-Liste: Kontoauszug und Gesamtbilanz.

Dateien in diesem Ordner:

- `prog.abap`: Programm (Schichten, siehe unten)
- `prog.dynp`: Dynpros 0100 (Konto), 0200 (Buchung), 0300 (Bestätigung, Modalfenster), 0400 (Kontoseite mit Tabelle)
- `db.sql`: Tabellen mit Primärschlüssel und Startdaten (frei erfundene Beispieldaten)
- `ddic/`: DDIC-Objekte als abapGit-XML (Domänen, Datenelemente, Tabellen), frei erfunden
- `finance.toml`: Konfiguration der Datenbank (nur Adapter und Pfad, keine Geheimnisse)
- `test/`: Mocks für die DAO-Interfaces. Nicht in `prog.abap` eingebunden, siehe unten
- `input.keys`, `expected.txt`, `expected_screen.txt`: Eingabeskript, Berichtsausgabe und Bildschirmabzüge
- `zu-pruefen.txt`: Erwartungen, die nicht aus dem ABAP-Standard belegt sind

Der Akzeptanzlauf liegt nicht unter `tests/acceptance/`. Der Runner liest nur dort (siehe Abschnitt "Akzeptanzlauf").

## Aufbau des Programms

- **Dynpro** (Module in `prog.abap`): nur PBO- und PAI-Module. Sie kopieren über `to_dynpro` und `from_dynpro` zwischen den
  Dynpro-Feldern und `ms_maske` im View-Model und rufen das View-Model auf.
- **View-Model** (`lcl_fin_view`): Zustand der Bildschirme, Blättern, Buchungsnavigation und Entscheidungen zu den Tasten.
  Ruft den Service. Fängt die Ausnahme `lcx_fin` am TRY und gibt die Meldung ins Dynpro. Kein SQL, keine Prüfung.
- **Service** (`lcl_fin_service`): Anwendungsfälle und Transaktionsgrenzen (`COMMIT WORK`, `ROLLBACK WORK`). Ruft die
  Validierung vor dem ersten Schreibzugriff und die DAO-Interfaces auf, die er per Konstruktor erhält.
- **Validierung** (`lcl_validator`): Reine Prüfungen der Eingaben, Ausnahme `lcx_fin` mit Textattribut. Keine Datenbank.
- **DAOs**: je Tabelle ein Interface (`lif_dao_konto`, `lif_dao_buchung`) und eine Implementierung mit Open SQL
  (`lcl_dao_konto_sql`, `lcl_dao_buchung_sql`). Das einzige SQL. Listen kommen als Tabellenparameter, Konten sortiert nach
  der Kontonummer, Buchungen nach Datum und Belegnummer.
- **Factory** (`lcl_dao_factory`): statische Methoden liefern die DAOs als Interface-Referenz.
- **Bericht** (`lcl_report`): Kontoauszug für das zuletzt angezeigte Konto, danach die Gesamtbilanz.

Die Mocks `test/lcl_dao_konto_mock.abap` und `test/lcl_dao_buchung_mock.abap` implementieren dieselben Interfaces. Sie
warten auf ABAP Unit (`FOR TESTING`), das abapc noch nicht kennt. Übersetzt sind sie gegen die Interfaces aus `prog.abap`.

## Fachlicher Umfang

- Konten: Kontonummer (Schlüssel), Bezeichnung, Kontoart `A` (Aktiv) oder `P` (Passiv). Anlegen, ändern, löschen. Ein Konto mit
  Buchungen wird nicht gelöscht.
- Buchungen: Belegnummer (vergeben, höchste plus 1), Buchungsdatum, Buchungstext, Soll-Konto, Haben-Konto, Betrag. Soll-Konto und
  Haben-Konto müssen verschieden sein, beide müssen existieren, der Betrag muss größer 0 sein. Der Betrag gilt für beide Seiten
  (Soll gleich Haben). Gebuchte Belege werden nicht geändert oder gelöscht.
- Kontoauszug: Buchungen des Kontos nach Datum, mit Gegenkonto und laufendem Saldo, Anfangssaldo 0, Endsaldo.
- Gesamtbilanz: je Konto Summe Soll, Summe Haben, Saldo, dazu Summen über alle Konten und die Kontrolle "Summe Soll = Summe Haben".

**Nicht umgesetzt:** Kreditoren und Debitoren als Kontounterarten mit Verweis auf Stammdaten. Das würde eigene Stammdatentabellen und
eine zweite Kontenart brauchen, und der Auftrag hat es als Umfangsentscheidung ausgeschlossen. Es ist keine Sprachlücke, deshalb
kein Feature-Request.

## Übersetzen

Im Wurzelverzeichnis des Repos (LLVM 21 wie üblich):

    cargo build -p abap-rt
    cargo run -p abap-compiler --bin abapc -- poc-finance/prog.abap --ddic poc-finance/ddic -o finance.exe

Die Dynpro-Datei `prog.dynp` liegt neben `prog.abap` und wird automatisch gefunden. Der Schalter `--ddic` liest die DDIC-Objekte
aus `ddic/`.

## Datenbank anlegen

Die Datenbank ist eine SQLite-Datei. Sie wird einmal aus `db.sql` erzeugt, zum Beispiel mit Python:

    python -c "import sqlite3; c = sqlite3.connect('finance.sqlite'); c.executescript(open('db.sql', encoding='utf-8').read()); c.commit()"

Die Datei `finance.sqlite` liegt neben `finance.exe`, zusammen mit `finance.toml`.

## Konfiguration

Neben `finance.exe` liegt die Datei `finance.toml`. Sie enthält keine Geheimnisse, nur den Adapter, den Pfad (relativ zur
Konfigurationsdatei) und die Tabellen:

    [connections.DEFAULT]
    adapter = "sqlite"
    path = 'finance.sqlite'

    [tables.ZKONTO]
    connection = "DEFAULT"
    target = "zkonto"
    key = ["KONTO"]

    [tables.ZBUCHUNG]
    connection = "DEFAULT"
    target = "zbuchung"
    key = ["BELEGNR"]

Alternativ setzt man die Umgebungsvariable `ABAPC_DB_CONFIG` auf den Pfad der Datei.

## Starten

    finance.exe

Die Anwendung läuft im Terminal (80 × 24). Mit F3 wird das Konto-Bild verlassen; danach erscheinen Kontoauszug und Bilanz.

## Bedienung

Konto (0100):

| Taste | Funktion |
|---|---|
| Eingabe (Enter) | Kontonummer geändert: dieses Konto laden. Unbekannte Nummer: Neuanlage mit dieser Nummer |
| F2 | Sichern (Anlegen oder Ändern) |
| F3 | Zurück, Bericht |
| F5 / F6 | vorheriges / nächstes Konto |
| F7 | neues Konto |
| F8 | Eingaben verwerfen |
| F9 | Konto löschen, mit Bestätigung (nur ohne Buchungen) |
| F10 | Kontoseite: alle Buchungen des Kontos als Tabelle (Dynpro 0400) |

Kontoseite (0400): Kopf mit Konto, Bezeichnung, Anzahl und Saldo. Darunter eine Tabelle mit allen Buchungen des Kontos,
nach Datum und Belegnummer sortiert, mit Datum, Beleg, Buchungstext, Gegenkonto, S/H und Betrag. S/H ist `Soll`, wenn das Konto
die Soll-Seite ist, sonst `Haben`. Die Tabelle ist nur Anzeige. Bild auf und ab blättert in der Tabelle, Pfeil auf und ab
um eine Zeile. Der Buchungstext wird auf 20 Zeichen gekürzt, damit die Tabelle in 80 Spalten passt.

| Taste | Funktion |
|---|---|
| F3 | Zurück zum Konto |
| F5 | Einzelbuchung: erste Buchung des Kontos (Dynpro 0200), bei fehlenden Buchungen neue Buchung |
| F7 | Neue Buchung (Dynpro 0200), Soll-Konto ist das Konto der Kontoseite |

Buchungen (0200): Festgeschriebene Buchungen werden nur angezeigt. Eine neue Buchung wird mit F7 erfasst, das Soll-Konto ist
vorbelegt.

| Taste | Funktion |
|---|---|
| F2 | Buchen (nur bei einer neuen Buchung) |
| F3 | zurück zum Konto |
| F5 / F6 | vorherige / nächste Buchung des Kontos |
| F7 | neue Buchung |
| F12 | Abbruch, zurück zum Konto |

Bestätigung (0300, Modalfenster): F5 Ja, F12 Nein.

Meldungen im Dynpro (Zeile 17 oder 19) und in der Meldungszeile (Zeile 24) zeigen Prüffehler.

**Beträge im Dynpro sind Euro** (Typ DEC, DDIC `ze_betrag`): 123,45 EUR gibt man als `123.45` ein. Der Dezimaltrenner ist `.`.
Die Felder Summe Soll, Summe Haben, Saldo und Betrag zeigen zwei Nachkommastellen.

## Workarounds

Jede Stelle steht im Code mit einer Markierung. Die Fehler und Lücken sind in `doc/feature-requests/` beschrieben.

- `* WORKAROUND FR-016`: Beträge in den Berichtszeilen stehen in WRITE-Ketten, nicht in Zeichenketten-Templates (`|{ betrag }|`).
  Lücke FR-016 und B-11 sind offen.

Behoben, Workarounds entfernt:

- B-9 (DEC im Dynpro): Beträge sind wieder `ze_betrag` (DEC) in Euro. Die Umrechnung in Cent ist entfernt.
- B-10 (Ausnahme aus dem Service): Die Eingabeprüfung läuft im Service (`lcl_fin_service`), das View-Model fängt `lcx_fin` am TRY.
  Die Fälle Soll = Haben, Konto fehlt und Betrag kleiner oder gleich 0 werden im Akzeptanzlauf geprüft; dabei wird nichts geschrieben.

## Akzeptanzlauf

Das Eingabeskript `input.keys` führt einen Ablauf über alle Bildschirme aus (Blättern, Buchungen, Fehlermeldungen, Anlegen und
Löschen, Abbruch, Randfälle) und endet mit F3. `expected_screen.txt` enthält die Bildschirmabzüge, `expected.txt` den Bericht.
Die Erwartungen sind mit dem Datenbankinhalt aus `db.sql` gerechnet. Die Zahlen sind von Hand gegengeprüft. Nicht belegte
Erwartungen stehen in `zu-pruefen.txt`.

Der Runner `abap-compiler/tests/acceptance.rs` liest nur `tests/acceptance/<fall>/`. Damit der Lauf im Standard-Akzeptanztest
erscheint, müsste eine Kopie der Dateien nach `tests/acceptance/` (eigener Fallname, z. B. `m40_finance`). Das ist außerhalb dieses
Beispiels und ist nicht angelegt.
