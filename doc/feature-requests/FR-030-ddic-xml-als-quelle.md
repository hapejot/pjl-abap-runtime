# FR-030: DDIC-XML (abapGit) als einzige Typquelle, Erzeugung aus einem Zielsystem bei Bedarf

Status: offen (Plan, 2026-12-03)
Beispiel: alle Beispiele mit DDIC-Ordner (poc-crm, poc-finance, cbam und die Akzeptanzfälle mit `ddic/`).
Stelle im Beispiel: keine.
Voraussetzung: FR-023 (RFC-Aufrufe, Stufe 2 umgesetzt), FR-022 (Dateiadapter mit DDIC-Layout).

## Problem

Typdefinitionen liegen an mehreren Stellen: der Compiler liest abapGit-XML (`ddic.rs`), die Laufzeit für RFC-Aufrufe
nutzt eine eigene Feldlage (`FieldSpec` in `abap-rt/src/rfc.rs`), und für Remote-Aufrufe wird die Schnittstelle zur
Übersetzungszeit aus dem Zielsystem gelesen. Dadurch hängt die Übersetzung an einem erreichbaren System, und dieselbe
Struktur wird an mehreren Stellen beschrieben.

## Festlegungen des Nutzers (2026-12-03)

1. **Die DDIC-Daten sind Teil des Programms und des Projekts.** Sie werden eingecheckt.
2. **Ablage:** Erzeugte DDIC-XML kommt in die bestehenden DDIC-Ordner des jeweiligen Projekts (zum Beispiel
   `poc-crm/ddic`, `cbam/ddic`, `poc-finance/ddic`). Kein neues Verzeichnis.
3. **Keine Bindung an ein Zielsystem.** Übersetzung und Lauf brauchen kein System, solange die XML vorliegt.
4. **Der Fokus liegt auf der abapGit-XML** für Tabellen (TABL), Datenelemente (DTEL) und Domänen (DOMA). Fehlt eine
   Definition, wird sie aus dem Zielsystem erzeugt und als XML in den DDIC-Ordner geschrieben.

## Auswirkungen auf bestehende Festlegungen

- `.gitignore` enthält `libraries/` und den Kommentar „Aus SAP-Systemen abgeleitete Metadaten: nicht einchecken“.
  Der Nutzer hat entschieden, dass DDIC-Daten eingecheckt werden. Ausgenommen sind die Ordner `libraries/` und
  `sample-archives/` (CLAUDE.md). Die Regel gilt nicht mehr für die DDIC-Ordner des Projekts. Das ist eine
  bewusste Änderung und sollte in `.gitignore` und CLAUDE.md nachgezogen werden.
- CLAUDE.md verbietet, Inhalte aus `libraries/` und `sample-archives/` in Tests oder Code zu übernehmen. Das bleibt.
  Erzeugte DDIC-XML aus einem System ist eine andere Quelle und wird im Projekt gehalten.

## Umfang (Vorschlag)

- **Stufe 1: Leser.** Der Compiler und die Laufzeit lesen Typen ausschließlich aus den DDIC-Ordnern des Projekts
  (TABL, DTEL, DOMA). Die Schnittstelle von RFC-Bausteinen wird aus einer Funktionsgruppen-XML oder aus dem Ordner
  gelesen. Keine Verbindung zu einem System zur Übersetzungszeit.
- **Stufe 2: Generator `ddicfetch`.** Ein Werkzeug (ähnlich `ddicgen` und `fugrgen`, ohne Abhängigkeiten im Kern) liest
  eine Liste von Typnamen, holt die Definitionen über RFC aus einem Zielsystem und schreibt abapGit-XML in den
  Ziel-DDIC-Ordner. Bestehende Dateien werden nur mit `--force` überschrieben.
  Grundsätzlich sollten aber die Metadaten während des Compilelaufes mit abapc aus dem remote system gezogen werden, weil so klar ist, was benötigt ist und was bereits definiert ist. Es muss rekursiv alles an Metadaten geladen werden so dass alle Strukturen vollständig spezifiziert sind.
- **Stufe 3: Dynamische Typen zur Laufzeit.** Die Laufzeit kann eine Struktur oder Tabellenzeile nach Typname aus dem
  DDIC-Ordner laden, ohne dass sie zur Übersetzungszeit bekannt ist. Die Ablage zur Laufzeit ist der Projektordner,
  der beim Start angegeben wird.

## Offene Punkte

- **Quelle der Metadaten:** Für Tabellen und Strukturen gibt es eine RFC-fähige Funktion, die Felder und Typen liefert
  (vermutlich `DDIF_FIELDINFO_GET`). Ob sie auf H20 verfügbar und remote-fähig ist, ist nicht geprüft. Der erste Schritt
  ist ein lesender Test. Für Datenelement muss ein READ_TABLE aufruf designed werden. Das müsste aber auch Bestandteil des sapnwrfc wrappers sein.
- **Version und Herkunft:** Die XML sollte den Stand des Zielsystems festhalten (Systemkennung und Datum als
  Kommentar oder Eigenschaft), damit spätere Abweichungen erkennbar sind.
- **Datenelemente und Domänen:** Die Feldlage braucht Domäne und Datentyp. Der Generator muss beides erzeugen, wenn
  es fehlt. Bei den bisher erzeugten Dateien (aus dem ADT-Format umgesetzt) ist das von Hand geschehen.
- **Lizenz:** Die Entscheidung, DDIC-Daten aus SAP-Systemen einzuchecken, hat der Nutzer getroffen. Die Doku hält fest,
  dass sie bewusst erfolgt. Lizenztechnisch ist es soweit okay, da die Strukturen sowieso nur im Zusammenhang mit einem Lizenzierten SAP System verwendet werden.
- **Konflikte:** Wenn eine Definition im Projekt und im System unterschiedlich ist, bleibt die Projektdatei maßgeblich,
  bis der Nutzer die Datei mit `--force` neu erzeugt.

## Akzeptanzfälle (Vorschlag, Präfix m51_)

- `m51_ddic_read_from_project`: Typ aus einem DDIC-Ordner des Projekts, keine Verbindung nötig.
- `m51_ddic_dynamic_struct`: Laufzeit lädt eine Struktur nach Typname aus dem Ordner (Stufe 3).
- `m51_error_ddic_missing`: fehlender Typ im Projekt, Übersetzungsfehler mit dem Typnamen.
- `ddicfetch`: Test ohne System über ein Testdouble, Test mit System nur lesend und nur bei gesetzter Destination.
