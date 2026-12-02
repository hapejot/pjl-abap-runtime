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

## Messung Schritt 1 (2026-12-03)

Lesend gegen die Destination aus `ABAPC_RFC_DESTINATION` (h20). Kein Schreibzugriff, nur die Bausteine
`DDIF_FIELDINFO_GET` (Schnittstelle gelesen, ausgeführt mit `TABNAME = 'DFIES'`). Repo-Code nicht geändert. Die
Übersetzungsproben liefen in einer Kopie des HEAD im Scratch-Ordner (siehe Befund 1).

**Verfügbar: ja.** Der Baustein ist im System vorhanden und remote aufrufbar. Belegt durch:
- Wrapper-Probe: Verbindung, Schnittstelle gelesen, `execute ok`, `DFIES_TAB rows: 49`.
- abapc-Probe (`CALL FUNCTION 'DDIF_FIELDINFO_GET' DESTINATION` mit `EXPORTING tabname`, ohne `TABLES`, mit
  `EXCEPTIONS`): übersetzt, Lauf mit `call ok`.

Schnittstelle (aus dem Wrapper, Richtung aus Sicht des Bausteins):
- IMPORTING: `TABNAME` CHAR 30 (Pflicht), `FIELDNAME` CHAR 30, `LANGU` CHAR 1, `LFIELDNAME` CHAR 132, `ALL_TYPES` CHAR 1,
  `DO_NOT_WRITE` CHAR 1, `GROUP_NAMES` CHAR 1, `UCLEN` BYTE 1 (alle außer `TABNAME` optional).
- EXPORTING: `DDOBJTYPE` CHAR 8, `DFIES_WA` STRUCTURE, `LINES_DESCR` TABLE.
- TABLES: `DFIES_TAB` (Zeilentyp DFIES, optional), `FIXED_VALUES` (optional).
- Ausnahmen: `INTERNAL_ERROR`, `NOT_FOUND`.

Zeilentyp DFIES: 49 Komponenten (Länge in Zeichen).
- CHAR (37): TABNAME 30, FIELDNAME 30, LANGU 1, DOMNAME 30, ROLLNAME 30, CHECKTABLE 30, DATATYPE 4, INTTYPE 1,
  REFTABLE 30, REFFIELD 30, PRECFIELD 30, AUTHORID 3, MEMORYID 20, LOGFLAG 1, MASK 20, CONVEXIT 5, FIELDTEXT 60,
  REPTEXT 55, SCRTEXT_S 10, SCRTEXT_M 20, SCRTEXT_L 40, KEYFLAG 1, LOWERCASE 1, MAC 1, GENKEY 1, NOFORKEY 1, VALEXI 1,
  NOAUTHCH 1, SIGN 1, DYNPFLD 1, F4AVAILABL 1, COMPTYPE 1, LFIELDNAME 132, LTRFLDDIS 1, BIDICTRLC 1, NOHISTORY 1,
  AMPMFORMAT 1.
- NUM (12): POSITION 4, OFFSET 6, LENG 6, INTLEN 6, OUTPUTLEN 6, DECIMALS 6, MASKLEN 4, HEADLEN 2, SCRLEN1 2,
  SCRLEN2 2, SCRLEN3 2, OUTPUTSTYLE 2.
- Nicht vorhanden: DEC, DATS, TIMS, INT4.

Meldungen des Übersetzers (wörtlich, abapc in der Kopie):
- Zeilentyp nur mit `TABNAME`: `Component 'FIELDNAME' of TABLES parameter 'DFIES_TAB' is missing in the row type of the table (SAP components: TABNAME CHAR 30, FIELDNAME CHAR 30, LANGU CHAR 1, POSITION NUM (ucLength 8), OFFSET NUM (ucLength 12), DOMNAME CHAR 30, ROLLNAME CHAR 30, CHECKTABLE CHAR 30, LENG NUM (ucLength 12), INTLEN NUM (ucLength 12), OUTPUTLEN NUM (ucLength 12), DECIMALS NUM (ucLength 12), DATATYPE CHAR 4, INTTYPE CHAR 1, REFTABLE CHAR 30, REFFIELD CHAR 30, PRECFIELD CHAR 30, AUTHORID CHAR 3, MEMORYID CHAR 20, LOGFLAG CHAR 1, MASK CHAR 20, MASKLEN NUM (ucLength 8), CONVEXIT CHAR 5, HEADLEN NUM (ucLength 4), SCRLEN1 NUM (ucLength 4), SCRLEN2 NUM (ucLength 4), SCRLEN3 NUM (ucLength 4), FIELDTEXT CHAR 60, REPTEXT CHAR 55, SCRTEXT_S CHAR 10, SCRTEXT_M CHAR 20, SCRTEXT_L CHAR 40, KEYFLAG CHAR 1, LOWERCASE CHAR 1, MAC CHAR 1, GENKEY CHAR 1, NOFORKEY CHAR 1, VALEXI CHAR 1, NOAUTHCH CHAR 1, SIGN CHAR 1, DYNPFLD CHAR 1, F4AVAILABL CHAR 1, COMPTYPE CHAR 1, LFIELDNAME CHAR 132, LTRFLDDIS CHAR 1, BIDICTRLC CHAR 1, OUTPUTSTYLE NUM (ucLength 4), NOHISTORY CHAR 1, AMPMFORMAT CHAR 1)`
- Zeilentyp mit `TABNAME`, `FIELDNAME`, `LANGU`, `POSITION` NUM 4: `Component 'POSITION' of TABLES parameter 'DFIES_TAB' has SAP type NUM, which is not supported in a remote table row yet (FR-023)`

Typen (Schritt 3):
- DFIES braucht nur CHAR und NUM. Fehlend ist NUM. DEC, DATS, TIMS und INT4 kommen im Zeilentyp nicht vor.
- Typcodes im Compiler (`sap_type_name`) stimmen mit den Bindings des Wrappers überein (CHAR 0, DATS 1, BCD 2, TIMS 3,
  BYTE 4, TABLE 5, NUM 6, FLOAT 7, INT4 8, INT2 9, INT1 10, STRUCTURE 17, STRING 29, XSTRING 30, INT8 31).
- Wrapper (`src/field.rs`, `read_field` und `write_field`): liest und schreibt CHAR, NUM, DATS, TIMS, BYTE, INT1, INT2,
  INT4, INT8, FLOAT, STRING, XSTRING und BCD. NUM und BCD gehen als Text. DECF16, DECF34 und unbekannte Typen sind
  `UnsupportedType`. Gemessen: `POSITION` liest `0001`, `LENG` liest `000030`.
- Der Compiler lehnt NUM ab: in TABLES-Zeilen (`check_table_argument`) und bei Ausgabe (`check_argument`, Meldung „the
  RFC wrapper cannot read it yet“). Die Ausgabe-Ablehnung passt nicht mehr zum Wrapper, weil das Lesen gemessen ist.
  Die Regel ist vor einer Änderung zu bestätigen.
- `abap-rt/src/rfc_sap.rs` überträgt Zeilen als Text (`decode_row`, `encode_row`). NUM ist dort nicht gesondert
  behandelt und nicht ausgeführt.

Befunde und Abweichungen:
1. **Build mit Feature `rfc` ist kaputt, unabhängig von dieser Messung.** `cargo build -p abap-compiler --features rfc`
   meldet drei Fehler in `abap-compiler/src/rfc.rs`: Zeile 441 `rfc_type: f.datatype` (erwartet `i32`, gefunden
   `RfcType`), Zeile 450 `rfc_type: p.datatype` (gleicher Fehler), Zeile 452 `no field length on type
   &ParameterDescription`. Ursache: Der Wrapper liefert `datatype: RfcType` und `uc_length`/`nuc_length`. Vorschlag:
   `f.datatype.code()`, `p.datatype.code()`, `p.uc_length as i32`. Im Repo nicht umgesetzt (Auftrag: nur lesen).
   Für die Messung wurde die Änderung in einer Kopie angewendet.
2. **Nur ein System gemessen.** Die Feldliste gilt für h20. Ob sie im Zielrelease (S/4HANA 2025, laut Projektnotiz) gleich
   ist, ist nicht belegt.
3. **Nicht Teil dieser Messung:** Datenelemente und Domänen (`DD04`/`DD01`-Lesezugriff), Ausnahmenummern des Aufrufs,
   Verhalten bei unbekanntem `TABNAME`.

## Nachtrag (2026-12-03): NUM in Zeilen

- Befund 1 (Build mit Feature `rfc`): Im Repo (Stand 67a98bc) baut `cargo build -p abap-compiler --features rfc` ohne
  Fehler. Die Anpassung an den Wrapper ist im Repo (Commit 61631ad). Der Befund ist damit erledigt.
- NUM in Zeilen ist umgesetzt (FR-023, R23 und R24 in `doc/sprache.md`, 5v). Der Übersetzer lehnt NUM in TABLES-Zeilen
  nicht mehr ab. Die Ablehnung des Zeilentyps `DFIES` entfällt.
- Gemessen gegen die Destination aus `ABAPC_RFC_DESTINATION` (h20), Fall `m42_rfc_ddic_row`: `DDIF_FIELDINFO_GET` mit
  `TABNAME` `VBAK` liefert Rückgabe 0, 226 Zeilen. Die erste Zeile hat `TABNAME` `VBAK`, `FIELDNAME` `MANDT`, `POSITION`
  `0001`.
- Offen: NUM als Ausgabe eines Skalar-Parameters. `check_argument` lehnt sie noch mit „the RFC wrapper cannot read it
  yet“ ab, obwohl der Wrapper NUM als Text liest (Messung oben). Die Regel ist vor einer Änderung zu bestätigen. Nicht
  Teil dieses Umfangs.
- Befund 2 (nur ein System) bleibt offen.
