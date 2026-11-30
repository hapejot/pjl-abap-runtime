# CBAM-Zertifikatsprozess (ABAP, abapc)

Beispiel für den CBAM-Zertifikatsprozess: Importpositionen mit eingebetteter Emission, Standardwerte je KN-Code und Land,
Zertifikatsbewegungen (Kauf, Abgabe, Rückkauf), Zertifikatsbedarf und -bestand, Quartalsprüfung. Die Bedienung läuft über
drei Dynpros im Terminal (crossterm). Die Fachlogik ist die Skizze `zcl_cbam_cert_manager.abap` des Nutzers, hier als lokale
Klasse `lcl_cbam_cert_manager` im Report `zcbam`.

**Stand:** Das Programm übersetzt fehlerfrei. Der Headless-Lauf mit `input.keys` läuft durch (23 Abzüge). Die Werte stimmen
mit der Rechnung. Das Berichtsjahr wird über die Konvertierungsklasse `ZCL_CBAM_GJAHR` angezeigt (Datenelement ZE_GJAHR, siehe `zu-pruefen.txt`, Punkt 11).
`expected.txt` fehlt, weil das Programm keine stdout-Ausgabe schreibt (nur Dynpro).

## Dateien

- `prog.abap`: Programm (`REPORT zcbam`), Schichten siehe unten
- `prog.dynp`: Dynpros 0100 (Übersicht), 0200 (Importposition), 0300 (Bewegung), GUI-Status je Dynpro
- `tabellen.tabdef`: Tabellenbeschreibung (Vorlage für `ddic/` und `db.sql`)
- `ddic/`: DDIC-Objekte als abapGit-XML (Tabellen, Datenelemente, Domänen), frei erfunden
- `db.sql`: Tabellen mit Schlüssel und Startdaten (frei erfundene Beispieldaten)
- `cbam.toml`: Datenbankkonfiguration (nur Adapter und Pfad, keine Geheimnisse)
- `input.keys`: Eingabeskript für den Headless-Lauf
- `zu-pruefen.txt`: Erwartungen und Festlegungen, die nicht aus dem ABAP-Standard belegt sind
- `zcl_cbam_cert_manager.abap`, `tab.def`: Vorlagen des Nutzers, unverändert

## Übersetzen

Im Wurzelverzeichnis des Repos (vorher `cargo build -p abap-rt`, siehe `poc-crm/README.md`):

    target\debug\abapc.exe cbam\prog.abap --ddic cbam\ddic -o cbam\cbam.exe

Die Dynpro-Datei `prog.dynp` liegt neben `prog.abap` und wird automatisch gefunden.

## Datenbank anlegen

Die Datenbank ist eine SQLite-Datei, die aus `db.sql` erzeugt wird (wie in `poc-finance/README.md`). Vor jedem Lauf
neu anlegen, denn Lauf und Buchungen schreiben in die Datei:

    cd cbam
    python -c "import sqlite3; c = sqlite3.connect('cbam.sqlite'); c.executescript(open('db.sql', encoding='utf-8').read()); c.commit()"

Die Datei `cbam.sqlite` liegt neben `cbam.exe`, zusammen mit `cbam.toml`.

## Starten

    cbam.exe

Das Programm läuft im Terminal (80 × 24). Es gibt keine WRITE-Ausgabe. Alle Meldungen stehen im Infofeld des Dynpros.

## Bedienung

Übersicht (0100):

| Taste | Funktion |
|---|---|
| Enter | Berichtsjahr übernehmen (Berichtsjahr leer: Meldung) |
| F3 | Ende |
| F5 | Importe: erste Importposition (Dynpro 0200), bei keinen Importen eine neue Position |
| F6 | Zertifikate: Kauf, Abgabe oder Rückkauf (Dynpro 0300) |
| F7 | Quartalsprüfung für das Quartal im Feld „Quartal (1 bis 4)“ |

Importposition (0200):

| Taste | Funktion |
|---|---|
| Enter | Eingaben übernehmen, keine Berechnung |
| F2 | Sichern (neue Position oder Änderung). Hier wird die eingebettete Emission berechnet und gespeichert |
| F3 | Zurück zur Übersicht |
| F5 / F6 | vorherige / nächste Importposition (Reihenfolge nach Importnummer) |
| F7 | neue Position (Felder leer) |

Bewegung (0300):

| Taste | Funktion |
|---|---|
| F2 | Buchen |
| F3 | Zurück zur Übersicht |

Beträge und Mengen geben Sie mit `.` als Dezimaltrenner ein (z. B. `123.45`). Datum im Format `TT.MM.JJJJ`.

## Schichten

- **Dynpro** (Module in `prog.abap`): nur PBO- und PAI-Module. `to_dynpro` und `from_dynpro` kopieren zwischen den
  Dynpro-Feldern und `ms_maske` im View-Model.
- **View-Model** (`lcl_cbam_view`): Zustand der Bildschirme, Navigation, Meldungen. Fängt `lcx_cbam` am TRY. Kein SQL.
- **Service** (`lcl_cbam_cert_manager`): Anwendungsfälle und Transaktionsgrenzen (`COMMIT WORK`, `ROLLBACK WORK`).
  Bekommt die DAOs per Konstruktor. Prüft vor dem ersten Schreibzugriff.
- **Validierung** (`lcl_validator`): reine Prüfungen, Ausnahme `lcx_cbam` mit Textattribut `mv_text`. Keine Datenbank.
- **DAOs**: je Tabelle ein Interface (`lif_dao_import`, `lif_dao_defval`, `lif_dao_ledger`) und eine Implementierung mit Open SQL
  (`lcl_dao_import_sql`, `lcl_dao_defval_sql`, `lcl_dao_ledger_sql`). Das einzige SQL. Factory: `lcl_dao_factory`.

## Fachlogik und Festlegungen

Die Festlegungen sind Projektentscheidungen oder Vorgaben des Auftrags, keine Vorgaben aus dem ABAP-Standard. Offene
Punkte stehen in `zu-pruefen.txt`.

- **H2 und EL** (Wasserstoff und Strom) zählen weder bei der Nettomasse für die Bagatellgrenze noch beim Zertifikatsbedarf mit.
  Das steht im Dynpro (Zeile 6) und im Label „Nettomasse ohne H2/EL“.
- **Bagatellgrenze:** 50 t. Die Skizze schreibt `'50.000'` mit Punkt als Dezimaltrenner (Bestätigung des Nutzers).
- **Bagatellfall:** Die Nettomasse ohne H2 und EL liegt höchstens bei 50 t. Dann ist der Bedarf 0. Die Anzeige
  „Bagatellgrenze erreicht“ zeigt `ja` in diesem Fall, sonst `nein` (Bestätigung des Nutzers).
- **Eingebettete Emission** wird nur beim Sichern einer Importposition berechnet und gespeichert: verifizierter Wert mal
  Nettomasse. Ist der verifizierte Wert leer (0), gilt der Standardwert aus `ZCBAM_DEFVAL` für KN-Code, Herkunftsland und
  Berichtsjahr mal Nettomasse. Fehlen beide, bricht das Sichern mit einer Meldung ab. Es wird nie still 0 gerechnet.
- **Gespeicherte Werte:** Zertifikatsbedarf, Anzeige „Eingebettete Emissionen“ und Quartalsprüfung lesen die gespeicherten
  Werte der Tabelle (`embedded_em_t`, `benchmark`, `cbam_factor`, `carbon_price_paid_t`). Es gibt keine Neuberechnung beim Lesen.
- **Nachweisfelder:** `em_source` ist `V` bei verifiziertem Wert, sonst `D`. `status` ist `A`. `verification_ref` und
  `carbon_price_proof` stehen nicht im Dynpro. Bei einer neuen Position bleiben sie leer, bei einer Änderung bleiben die
  gespeicherten Werte erhalten.
- **Berichtsjahr:** Jeder Import gehört zum Berichtsjahr der Übersicht. Die Einfuhrdatum-Angabe wird nicht gegen das Jahr geprüft.
- **Startjahr** ist 2026 (fester Wert im Programm, nicht das Systemdatum).
- **Pflichtangaben Import:** Quartal 1 bis 4, KN-Code, Herkunftsland, Nettomasse größer 0.
- **Bewegung:** Art `P` (Kauf), `S` (Abgabe) oder `R` (Rückkauf). Menge größer 0. Preis nicht negativ (Festlegung:
  der Auftrag nennt nur den Kauf, die Regel gilt hier für alle Arten). Abgabe und Rückkauf nur bis zum Bestand.
  Betrag = Menge mal Preis. Währung im Ledger `EUR`.
- **Zertifikatsbedarf** nach Skizze: je Import (ohne H2 und EL) max(0, gespeicherte eingebettete Emission minus
  Benchmark mal CBAM-Faktor mal Nettomasse minus nachweislich gezahlter CO2-Preis). Im Bagatellfall 0.
- **Bestand:** Summe Kauf minus Abgabe minus Rückkauf im Berichtsjahr.
- **Quartalsprüfung:** erfüllt, wenn der Bestand mindestens 50 % der gespeicherten eingebetteten Emissionen bis einschließlich
  Quartal ist (Skizze).
- **Nummern:** Importnummer und Bewegungsnummer sind die höchste vorhandene Nummer plus 1. Es gibt keinen Nummernkreis.
- **Sichern** heißt in der Service-Schicht `save_import`. Die Berechnung der eingebetteten Emission ist dort (Festlegung des Nutzers:
  Berechnung nur beim Sichern).

## Workarounds

- `* WORKAROUND FR-018`: Der Compiler kennt keine Aggregate in Open SQL. Summen (Nettomasse, eingebettete Emissionen,
  Quartalssumme, Bestand) sind Schleifen über `SELECT ... INTO TABLE`. Die höchste Nummer kommt aus `ORDER BY ... DESCENDING`.
  Siehe `doc/feature-requests/FR-018-aggregate-in-open-sql.md`.
- `* WORKAROUND FR-019`: Konstanten sind ganzzahlig. `c_bagatell_t` ist `TYPE i VALUE 50`, und der Quartalsanteil ist
  in Prozent geführt (`c_quartal_prozent` 50, Rechnung `/ 100`). Der Compiler übernimmt den Textwert `'50.000'` nicht in
  den deklarierten Typ. Siehe `doc/feature-requests/FR-019-konstanten-mit-typ.md`.

Weitere Compiler-Grenzen, die das Programm umgeht (ohne eigenen Feature-Request): kein `xsdbool`, kein `nmax`, kein
`VALUE ztab( ... )`, kein Ausdruck mit Methodenaufruf in einer `IF`-Bedingung (Ergebnis zuerst in eine Variable), `DESCRIBE TABLE`
statt `lines( )`, kein `abap_bool` als Typ (hier `c LENGTH 1` mit `X` und Leerzeichen).

## Früherer Laufzeitfehler (behoben durch Typänderung, historisch)

Die folgenden Angaben betreffen den Stand vor `AMOUNT DEC 18 2` und `CBAM_FACTOR DEC 6 4`. Mit der aktuellen DDIC läuft der
Lauf durch. Der Befund bleibt als Hinweis auf die Ausrichtung der Strukturen im Compiler (Vermutung, nicht geprüft).

Der Headless-Lauf brach beim ersten Bild ab, mit der Rust-Meldung
`unsafe precondition(s) violated: slice::from_raw_parts(_mut) requires the pointer to be aligned and non-null`
(`abap-rt/src/lib.rs`, Zeilen 47 und 254).

Stand nach der Umstellung von `ze_cbam_factor` auf `DEC 6 4` (4 Byte, gerade):

- Die Probe mit `ze_cbam_factor` und danach `c(1)` läuft jetzt.
- Die Probe mit `ze_amount` (DEC 17.2, 9 Byte, ungerade) und danach `c(1)` bricht ab. Minimalfall:
  `TYPES: BEGIN OF ts, a TYPE ze_amount, b TYPE c LENGTH 1, END OF ts. DATA s TYPE ts. s-b = 'P'.` Sie liegt im Scratchpad unter
  `mini\r15b.abap`.
- Betroffen im Programm: `ty_maske` (`betrag` vor `info`), `fbetrag` und die Ledger-Zeile `ZCBAM_LEDGER` (`amount` vor `currency`).
  Das ist der einzige DEC-Typ der CBAM-DDIC mit ungerader Bytezahl.

Vermutung (nicht geprüft): Strukturen werden als gepackte LLVM-Struktur angelegt (`abap-compiler/src/codegen/layout.rs`,
`struct_type(..., true)`). Dann liegen Zeichenfelder auf ungeraden Byte-Adressen, und `abap-rt` (`units`) verlangt
ausgerichtete `u16`-Zeiger.

Der Fehler liegt nicht im Programm und wurde nicht im Compiler behoben. Abhilfen sind eine Entscheidung des Nutzers, z. B.
Compilerfix oder eine DDIC-Länge mit gerader Bytezahl für `ze_amount` (z. B. `DEC 18 2`, 10 Byte). Die `tabellen.tabdef`
wurde dafür nicht geändert.

## Akzeptanzlauf

`input.keys` deckt ab: Übersicht und Quartalsprüfung (vor und nach einer Kaufbuchung), Abgabe über dem Bestand (Fehler),
Blättern über die Importe, neue Position mit Fehlerfällen (Quartal, Pflichtfeld, fehlender Standardwert beim Sichern),
Berichtsjahr leer und 2025 ohne Importe. Die Erwartungswerte stehen in `zu-pruefen.txt`. Sobald der Lauf durchgeht, werden
die Werte von Hand geprüft und danach `expected.txt` und `expected_screen.txt` abgelegt.

Lauf (aus `cbam`, mit Umgebungsvariablen für das Skript und die Ausgabe, Datenbank vorher neu anlegen):

    set ABAPRT_SCREEN_SCRIPT=input.keys
    set ABAPRT_SCREEN_OUT=lauf_screen.txt
    cbam.exe
