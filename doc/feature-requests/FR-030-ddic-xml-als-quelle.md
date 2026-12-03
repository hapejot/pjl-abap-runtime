# FR-030: DDIC-XML (abapGit) als einzige Typquelle, Erzeugung aus einem Zielsystem bei Bedarf

Status: Stufe 1 umgesetzt (2026-12-03, Stand unten). Stufe 2 umgesetzt (2026-12-03, Stand am Ende). Stufe 3a umgesetzt (2026-12-03, Design und Stand im Abschnitt „Stufe 3a: Design“): eingebettete Typtabelle und Laufzeit-Schnittstelle. Stufe 3b Schritt 1 umgesetzt (2026-12-03): DDIC-Leser und Typ-Katalog liegen in `abap-rt`, siehe „Stufe 3b, Schritt 1“. Schritt 2 (Ordner-Quelle, 2026-12-03, Festlegung über `[ddic]` der Konfiguration) umgesetzt, siehe „Stufe 3b, Schritt 2“. ABAP-Anweisungen offen.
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

## Stand der Umsetzung (Stufe 1, 2026-12-03)

Umgesetzt: Der Compiler liest die Schnittstelle von `CALL FUNCTION … DESTINATION` aus dem DDIC-Ordner des Projekts, ohne
Verbindung. Die Regeln stehen in `doc/sprache.md`, 5w (W1 bis W14).

- **Format (Festlegung 1):** abapGit-FUGR-XML `<gruppe>.fugr.xml` mit dem Abschnitt `FUNCTIONS`, wie `fugrgen` ihn schreibt.
  Kein Quelltext. Die Datei liegt im DDIC-Ordner (`--ddic`). Eine `--source` liefert keine Schnittstellen, weil dort die
  Funktionsgruppen des Exports liegen (`src/zfg.fugr.xml`).
- **Leser:** der bestehende `fugr_xml::read_functions`. Er liest nur `FUNCTIONS`, braucht keinen Quelltext und keine
  `INCLUDES`. Ein eigener, schmaler Leser wäre eine zweite Stelle für dasselbe Format. Der Baustein wird über `FUNCNAME`
  gesucht; ein Name in zwei Dateien ist ein Fehler.
- **Typen:** Datenelement (`DTEL`), Struktur (`TABL`) und Tabellentyp (`TTYP`) aus demselben Ordner. Die Zeile von TABLES
  kommt aus der Struktur (`DBSTRUCT`) oder dem Tabellentyp (`TYP`). Fehlt ein Typ, ist es ein Übersetzungsfehler am Aufruf,
  mit Typname und fehlender Datei (`expected file dfies.tabl.xml`).
- **Fallback:** Liegt der Baustein nicht im Ordner, bleibt es beim Lesen über die Destination (`remote_interface`). Der
  Fall ohne Ordner ist unverändert (`m42_error_rfc_unreachable`).
- **Vorrang:** Eine Ordner-Schnittstelle gilt ohne Abgleich mit dem System. Ein Typ, den der Compiler nicht abbildet (RAW,
  FLTP), macht die Schnittstelle dieses Bausteins unbrauchbar, bis er geändert wird.

Testdaten (Aufgabe 3): `tests/acceptance/m52_remote_ddic_offline/ddic/` mit `ddif_fieldinfo.fugr.xml` (DDIF_FIELDINFO_GET) und
`dfies.tabl.xml`. Die Feldliste von DFIES (49 Komponenten, 37 CHAR, 12 NUMC) ist aus der Meldung des Übersetzers in
Schritt 1 übernommen (siehe oben), per Skript extrahiert, nicht abgetippt. Die Typnamen der Parameter (`ZRFC_TABNAME`,
`ZRFC_FIELDNAME`, `ZRFC_LANGU`, `ZRFC_LFIELDNAME`, `ZRFC_FLAG`, `ZRFC_DDOBJTYPE`) sind Testnamen, nicht gemessen. Die Dateien
der Fehlerfälle sind Kopien mit Abweichungen (`m52_error_*`). Nicht in der Testdatei: `UCLEN` (BYTE, RAW ist nicht
abbildbar), `LINES_DESCR` (TABLE) und `FIXED_VALUES` (TABLES), weil ihr Typ nicht gemessen ist. Kein Export aus dem System
und keine Daten aus `libraries/` oder `sample-archives/`.

Akzeptanzfälle: `m52_remote_ddic_offline` (ohne Feature, ohne Destination grün), `m52_error_remote_ddic_row_missing`,
`m52_error_remote_ddic_row_extra_component`, `m52_error_remote_param_unknown`.

Offen:
- **Kontrolle gegen das System:** In dieser Umgebung war die Destination nicht erreichbar. Die Meldung des Wrappers war
  „Parameter ASHOST, GWHOST, MSHOST, WSPORT or TCPPORT is missing“. Das betrifft auch die bestehenden Fälle `m42_*` mit
  Feature `rfc` (7 von 427). Die Feldliste ist deshalb nicht gegen H20 nachgeprüft. Die Kontrolle ist möglich, sobald die
  Verbindung steht: Dieselbe Übersetzung ohne Schnittstellendatei liest die Schnittstelle vom System.
- Echte Typnamen der Parameter (Datenelemente). `UCLEN`, `LINES_DESCR`, `FIXED_VALUES` in die Testdatei aufnehmen, sobald
  ihr Typ gemessen ist.
- Ausnahmen des Bausteins werden nicht gegen `EXCEPTIONS` geprüft (wie in FR-023).
- Stufe 2 (`ddicfetch`, Erzeugung der Ordner-Dateien aus dem System) und Stufe 3 (dynamische Typen zur Laufzeit).
- Die Regel in `CLAUDE.md` (DDIC-Daten nicht einchecken) ist noch nicht nachgezogen (nicht im Auftrag).

## Stand der Umsetzung (Stufe 2, 2026-12-03)

Umgesetzt: Unterbefehl `abapc ddic-fetch` (Feature `rfc`). Er liest nur aus dem Zielsystem und schreibt abapGit-XML in den
DDIC-Ordner des Projekts (`--out`). Ohne `--force` bricht er ab, bevor er etwas schreibt, wenn eine Datei schon existiert.
Bedienung: `doc/uebersetzung.md`, Abschnitt „DDIC aus einem System holen“.

- **Form:** Modul `abap-compiler/src/ddicfetch/`. `mod.rs` enthält Ablauf, Trait `Metadaten` und das Schreiben. `sap.rs`
  (nur Feature `rfc`) liest über den Wrapper. Ohne Feature meldet der Unterbefehl „ddic-fetch needs abapc built with the
  rfc feature“. Die Destination kommt aus `--dest` oder `ABAPC_RFC_DESTINATION`, `RFC_INI` aus der Umgebung. Die
  `sapnwrfc.ini` wird nicht geöffnet.
- **Quellen je Art (Remote-Fähigkeit gemessen mit H20):**

  | Art | Quelle | remote-fähig |
  |---|---|---|
  | Struktur, Tabelle (TABL) | DDIF_FIELDINFO_GET über `Connection::dd_type` | ja |
  | Datenelement (DTEL) | RFC_READ_TABLE auf DD04L | ja |
  | Domäne (DOMA) | RFC_READ_TABLE auf DD01L | ja |
  | Tabellentyp (TTYP) | RFC_READ_TABLE auf DD40L | ja |
  | Funktionsschnittstelle (FUGR) | `Connection::interface` (Gruppe über RFC_FUNCTION_SEARCH) | ja |

  DDIF_DTEL_GET, DDIF_DOMA_GET und DDIF_TTYP_GET sind nicht remote-fähig (Meldung „cannot be called 'remotely'“).
  DDIF_FIELDINFO_GET liefert für Datenelemente und Tabellentypen keine Beschreibung (Objektart leer). Deshalb kommen DTEL,
  DOMA und TTYP über RFC_READ_TABLE. Die Ableitung aus den DFIES-Feldern ist nicht nötig und nicht umgesetzt. Die
  Probe war lesend, im Scratch-Ordner, ohne Schreibaufruf.
- **Abhängigkeiten:** Struktur zu Datenelementen zu Domänen. Tabellentyp zu Zeilentyp. Schnittstelle zu den Typen ihrer
  Parameter. Jeder Name wird einmal geholt. Ein Zyklus endet, weil ein Name vor seinen Abhängigkeiten als erledigt gilt.
  Fehlt eine Abhängigkeit im System, steht eine Warnung auf stderr, und die Referenz bleibt in der Datei. Der Leser meldet
  sie bei Verwendung. Ein Name, den der Nutzer verlangt, muss existieren, sonst bricht der Lauf ab.
- **Parameter, die der Leser nicht abbildet:** Der Leser lehnt eine ganze Schnittstelle ab, sobald ein Parameter nicht passt
  (FR-031, Verdrahtung RFC). Deshalb prüft `ddic-fetch` jeden Parameter einzeln mit demselben Leser
  (`rfc::interface_from_catalog`). Ein Parameter, der nicht passt, fehlt in der Datei, mit Warnung und Meldung des Lesers.
  Am System betrifft das bei DDIF_FIELDINFO_GET den Parameter `UCLEN` (Datenelement UNICODELG, DDIC-Typ RAW) und
  `LINES_DESCR` (Tabellentyp DDTYPELIST als EXPORTING, nur bei TABLES erlaubt).
- **Zeilentyp ohne DDIC-Objekt:** `DDTYPELIST` hat den Zeilentyp `DDTYPEDESC`. Das ist ein Typ aus einer Typgruppe und kein
  DDIC-Objekt. Die Referenz bleibt mit Warnung in `ddtypelist.ttyp.xml`.
- **Nicht unterstützt:** Strukturen mit `.INCLUDE` brechen den Lauf ab. Der Wrapper liefert `PRECFIELD` nicht. Namensräume
  und eingebaute Typen ohne DDIC-Namen (zum Beispiel `I` als Parameter ohne Datenelement) werden gemeldet, nicht geschrieben.
- **Funktionsgruppe und Datei:** Die Gruppe kommt aus dem Wrapper (`interface().group`). Fehlt sie, heißt die Datei nach dem
  Baustein (Warnung). Eine Gruppendatei `<gruppe>.fugr.xml` enthält alle Bausteine dieser Gruppe aus dem Lauf. Mit `--force`
  wird sie als Ganzes neu geschrieben. Bausteine derselben Gruppe, die im Lauf nicht genannt sind, gehen dabei verloren.
- **Parameterart:** Tabellenparameter schreiben `DBSTRUCT`, wenn der Zeilentyp eine Struktur ist, sonst `TYP` (Tabellentyp).
  `OPTIONAL` steht bei IMPORTING und TABLES. Die Übergabeart (VALUE oder REFERENCE) liefert der Wrapper nicht, die XML
  schreibt sie nicht.
- **Herkunft:** Jede Datei trägt nach der XML-Deklaration `<!-- generated by abapc ddic-fetch from destination <name> on
  <JJJJ-MM-TT> -->`. Es steht der Destination-Name, nicht der Host. Die Leser ignorieren den Kommentar (Test
  `herkunftskommentar_steht_in_jeder_datei_und_der_leser_ignoriert_ihn`).
- **Format:** Die Schreibfunktionen liegen in `ddicgen::roh` (TABL, DTEL, DOMA, TTYP aus Rohdaten, Herkunftskommentar) und in
  `fugrgen::fugr_xml`. Neu in fugrgen: `Richtung::Tabellen` und `Parameter.struktur`. `abap-compiler` hängt von `ddicgen`
  und `fugrgen` über Pfade ab, ohne externe Crates. Die Leser (`ddic.rs`, `fugr_xml.rs`) sind unverändert.
- **Tests ohne System:** `ddicfetch::tests` mit einer Attrappe. Rundlauf über den Leser (`ddic::from_files` und
  `TypeCatalog::components`): CHAR, NUMC, DATS, TIMS, INT4 und DEC (15 Stellen, 2 Nachkommastellen). Dazu Tabellentyp,
  Konvertierungsroutine ALPHA, Gruppendatei mit TABLES und Ausnahmen, Abbruch ohne `--force`, Parameter ohne Typ und RAW.
  `ddicgen::roh` und `fugrgen` haben eigene Tests für das Format.
- **Mit System (lesend, Scratch):** `abapc ddic-fetch --out <scratch>/ddicfetch_probe DFIES --function DDIF_FIELDINFO_GET`
  schreibt 127 Dateien. Eine Warnung zu DDTYPEDESC, zwei Parameter ausgelassen (UCLEN, LINES_DESCR). Ein Programm wie m52
  (`CALL FUNCTION 'DDIF_FIELDINFO_GET' DESTINATION 'ABAPC_OFFLINE'`, Typ `DDOBJNAME`) übersetzt mit `--ddic` auf den Ordner,
  ohne `ABAPC_RFC_DESTINATION`, und läuft mit „translated without a system“.
- **Vergleich DFIES mit der m52-Testdatei** (`tests/acceptance/m52_remote_ddic_offline/ddic/dfies.tabl.xml`): 49 Felder in
  gleicher Reihenfolge und mit gleichen Namen. Datentyp und Länge (über DTEL und DOMA aufgelöst) stimmen bei 48 Feldern.
  Abweichung LANGU: Das System liefert den DDIC-Typ LANG mit Länge 1, die Testdatei CHAR 1 (RFC-Sicht). Der Leser bildet
  LANG als Char(1) ab, also gibt es keinen funktionalen Unterschied. Weitere Unterschiede sind Inhalt der Testdatei, nicht
  des Werkzeugs: Die Testdatei nutzt Testnamen `ZRFC_*`, das Werkzeug die echten Namen. Die Testdatei hat kein `OPTIONAL` bei
  DFIES_TAB, das System hat es. Die Testdatei hat weder `UCLEN` noch `LINES_DESCR`. Die m52-Dateien sind nicht geändert.
- **Offen:**
  - Nur H20 gemessen, nicht das Zielrelease (S/4HANA 2025).
  - Die Entscheidung, ob der Leser nur verwendete Parameter prüfen soll (dann könnte `ddic-fetch` `UCLEN` schreiben). Das ist
    eine Regel nach FR-031 und braucht die Entscheidung des Nutzers.
  - `.INCLUDE` in Strukturen (`PRECFIELD` fehlt im Wrapper).
  - Die Remote-Fähigkeit eines Funktionsbausteins wird nicht vorab geprüft. Der Wrapper liefert dafür kein Kennzeichen, und
    RFC_FUNCTION_SEARCH wurde nicht auf ein Remote-Feld geprüft.
  - Die Doku in `CLAUDE.md` und die `.gitignore` sind nicht nachgezogen (nicht im Auftrag).

## Stufe 3a: Design (2026-12-03)

Auftrag des Nutzers (verbindlich): Die Laufzeit beschreibt einen Typ nach Name. Die Typquelle liegt hinter einer
Schnittstelle. Zuerst ist die Quelle eine im Compiler eingebettete Typtabelle (alle DDIC-Typen des Projekts, geschlossene
Welt). Das Lesen aus dem DDIC-Ordner folgt später hinter derselben Schnittstelle (Stufe 3b). Keine neue ABAP-Anweisung,
kein `CREATE DATA`, kein `CASTING`. Damit weicht der Umfang von der Stufe 3 oben ab: Die Ablage zur Laufzeit ist zunächst
die eingebettete Tabelle, nicht der Projektordner.

### 1. Schnittstelle und Typbeschreibung (abap-rt, `abap-rt/src/typeinfo.rs`)

- `TypeDesc`: Beschreibung eines Typs, serde mit Markierung `kind` (Varianten in Kleinbuchstaben):
  - `char` (`len` in Zeichen), `num` (`len` in Stellen), `date` (8 Zeichen), `time` (6 Zeichen), `int4` (10 Stellen),
  - `dec` (`digits` Stellen einschließlich Nachkommastellen, `scale` Nachkommastellen),
  - `str` (ohne feste Länge),
  - `struct` (`width` in Zeichen, `components`: Liste aus `name`, `offset` in Zeichen, `type`),
  - `table` (`row`: Zeilentyp, inline beschrieben).
  - `TypeDesc::char_len()` liefert die Länge in Zeichen (`None` für `str` und `table`).
- `TypeTable`: `version` (Wert 1) und `types`, eine Abbildung von Namen in Kleinbuchstaben auf `TypeDesc`.
- Trait `TypeSource: Send` mit `describe(&self, name) -> Result<Option<TypeDesc>, TypeInfoError>`. Der Name ist in
  Kleinbuchstaben; die Registry wandelt um, damit die Abfrage ohne Rücksicht auf Groß- und Kleinschreibung gilt.
- `EmbeddedSource`: die eingebettete Quelle. Sie wird aus dem JSON-Text der Tabelle gebaut (`from_json`), prüft die Version
  und lehnt doppelte Namen nach Kleinschreibung ab.
- Ordner-Quelle (Stufe 3b, nicht umgesetzt): Eine spätere Quelle implementiert denselben Trait und liest abapGit-XML aus dem
  DDIC-Ordner. Sie liefert dieselbe `TypeDesc`. Kein Code in Stufe 3a.
- `Registry`: geordnete Liste von Quellen. Die erste Quelle, die den Namen liefert, gewinnt. Ein Fehler einer Quelle wird
  weitergereicht. Die Laufzeit hält eine globale Registry (`static`, hinter einem `Mutex`). Tests nutzen eigene Instanzen.

### 2. Format der eingebetteten Tabelle

- JSON über `serde_json`. Beide Crates (`abap-rt`, `abap-compiler`) nutzen `serde` und `serde_json` schon. Es kommt keine
  neue Abhängigkeit dazu. Der Compiler schreibt die Tabelle mit denselben Typen aus `abap_rt::typeinfo`, deshalb gibt es nur
  eine Definition des Formats.
- Kompakt: keine Leerzeichen, Namen aus den Schlüsseln, kein Wiederholen der Komponentennamen außerhalb ihrer Struktur.
  Beispiel (Struktur mit einer Zeichen- und einer Dezimalkomponente):
  `{"version":1,"types":{"zt_head":{"kind":"struct","width":35,"components":[{"name":"nr","offset":0,"type":{"kind":"num","len":4}},{"name":"betrag","offset":4,"type":{"kind":"dec","digits":15,"scale":2}}]}}}`
  Hinweis: Das Beispiel ist ein Format-Beispiel und kein Abbild eines echten Typs.
- Die Tabelle steht als UTF-8-Konstante im erzeugten Programm (`abap_type_table`, nicht veränderbar).

### 3. Erzeugung im Compiler (`abap-compiler/src/types/embed.rs`)

- `embed::type_table(ddic) -> Option<String>`: Der Katalog (`TypeCatalog` über `DirSource`) löst jeden Namen aus
  `structs`, `elements` und `table_types` auf. Dieselbe Auflösung wie bei der Übersetzung, keine zweite Regel.
- Abbildung `AbapType` zu `TypeDesc` in `embed.rs`. Die Abbildung ist Serialisierung, keine Auflösung.
- Ausgelassen ohne Meldung (Festlegung des Nutzers, sie sind statisch schon behandelt):
  - Typen, die der Katalog nicht auflöst (Fehler `Unsupported`, `Cycle`, `NotFlat` bei STRG, Tabellen als Komponente).
  - INT1, INT2 und INT8 (keine feste Länge in Zeichen, FR-031, O8), auch als Komponente einer Struktur.
  - Tabellen, deren Zeilentyp ausgelassen wird.
- Ohne DDIC-Typen oder ohne abbildbaren Typ: `None`. Dann gibt es keine Konstante und keinen Aufruf.
- Ablage im Programm: `Ir.type_table: Option<String>` wird in `lower_program_with` gesetzt. Der Codegen legt die Konstante
  `abap_type_table` an und ruft im Prolog von `main` (vor dem Programmrumpf) die Registrierung auf.

### 4. Registrierung beim Start

- `abap_rt_type_register(table, len)` parst die Tabelle und hängt die `EmbeddedSource` an die globale Registry. Die Funktion
  wird einmal im Prolog aufgerufen. Ist die Tabelle ungültig, meldet die Laufzeit das auf stderr (`Runtime error: ...`) und
  liefert einen Fehlercode. Das Programm läuft weiter, weil keine ABAP-Anweisung die Tabelle nutzt.
- Diagnose (wie `ABAPC_RFC_TRACE`): Ist `ABAPRT_TYPE_INFO=<name>` gesetzt, schreibt das Programm nach der Registrierung auf
  stderr `type info '<name>': <json>` oder `type info '<name>': not found`. Ohne die Variable gibt es kein Verhalten.

### 5. C-ABI

| Funktion | Signatur | Rückgabe |
|---|---|---|
| `abap_rt_type_register` | `(table: *const u8, len: u64) -> i32` | Registrierung (siehe unten) |
| `abap_rt_type_describe` | `(name: *const u16, name_len: u64, buf: *mut u8, buf_len: u64, out_len: *mut u64) -> i32` | Beschreibung als UTF-8-JSON |

Rückgabecodes (Konstanten in `typeinfo.rs`): `0` OK, `1` NOT_FOUND, `2` INVALID_TABLE, `3` INVALID_ARGUMENT,
`4` BUFFER_TOO_SMALL, `5` SOURCE_ERROR.

- `abap_rt_type_describe` schreibt nur bei Erfolg nach `buf`. `out_len` (wenn nicht null) bekommt immer die benötigte Länge,
  damit der Aufrufer die Größe erfragen kann.
- Im Codegen eingetragen wird nur `abap_rt_type_register` (der Prolog ruft es auf). `abap_rt_type_describe` wird von keinem
  erzeugten Programm in Stufe 3a aufgerufen; der Eintrag im Codegen folgt mit der ABAP-Anweisung (Stufe 3b).

### 6. Tests

- Unit-Tests in `abap-rt/src/typeinfo.rs`: Format (Rundlauf JSON, Version), Abfrage ohne Groß- und Kleinschreibung, unbekannter
  Name, Vorrang der ersten Quelle in der Registry, Fehler bei ungültiger Tabelle und doppeltem Namen, Puffergröße bei
  `describe`.
- Unit-Tests in `abap-compiler/src/types/embed.rs`: Abbildung von Element, Struktur, Tabelle, Dezimalzahl, Auslassung (INT1,
  STRG, Zyklus), keine Tabelle ohne DDIC-Typen.
- Akzeptanzfall `m53_ddic_type_table`: Projekt mit DDIC-Ordner, das Programm gibt eine feste Zeile aus. Der Fall prüft, dass
  Übersetzung und Lauf mit eingebetteter Tabelle funktionieren.
- Integrationstest `abap-compiler/tests/type_table_tests.rs`: übersetzt `m53_ddic_type_table` mit `--ddic`, startet das
  Programm mit `ABAPRT_TYPE_INFO` und prüft die Diagnosezeile auf stderr. Der Akzeptanz-Runner prüft nur stdout, deshalb
  dieser eigene Test.

### 7. Offen (nach Stufe 3a)

- Ordner-Quelle (Stufe 3b) hinter `TypeSource`.
- ABAP-Anweisungen (`CREATE DATA`, `CASTING`) und Codegen für `abap_rt_type_describe`.
- Domänen (O3) fehlen in der Tabelle, weil `DirSource` sie nicht liefert.
- Ausgelassene Typen werden nicht gemeldet. Ein Programm, das sie braucht, bekommt sie erst mit der Anweisung (3b).
- Die Zeilenbeschreibung einer Tabelle steht inline. Teilen Tabellen eine Struktur, wird sie mehrfach geschrieben. Das ist
  bei der gemessenen Größe akzeptiert (siehe Bericht).

## Stufe 3b, Schritt 1: Verschiebung nach abap-rt (2026-12-03)

- Der DDIC-Leser (`ddic.rs`) und der Typ-Katalog (`types/`) liegen in `abap-rt`. Der Compiler nutzt sie von dort, mit
  einer Umsetzung für beide. Die Entscheidungen (Ort, `DirSource`, `Ddic.functions`, Re-Exporte) stehen in FR-031,
  Abschnitt „Verschiebung nach abap-rt“.
- Schritt 2 ist nicht Teil dieses Schritts: Die Ordner-Quelle implementiert `TypeSource` in `abap-rt` und liest das
  DDIC-Verzeichnis (`ddic::load_dir` liegt dort schon). Offen ist, ob der Leser der Remote-Bausteine (`*.fugr.xml`,
  `fugr_xml.rs`) mit wandert.
- Ausgabe: Die Log-Zeile `insert <name>` (nur mit `RUST_LOG`) entfällt, weil `abap-rt` kein `tracing` nutzt.

## Stufe 3b, Schritt 2: Ordner-Quelle (2026-12-03)

- **Quelle:** `FolderSource` in `abap-rt/src/typeinfo.rs`, implementiert `TypeSource`. Sie liest den Ordner über
  `ddic::dir_files` und `ddic::from_files` (der Inhalt von `ddic::load_dir`, mit Prüfung je Datei), löst über
  `types::TypeCatalog` auf und bildet über `TypeDesc::from_abap` ab.
- **Abbildung geteilt:** Die Abbildung `AbapType` zu `TypeDesc` lebt jetzt in `abap-rt` (`TypeDesc::from_abap`). Sie braucht
  nur Typen aus `abap_rt::types`, also keine Compiler-Abhängigkeit. `abap-compiler/src/typetable.rs` nutzt sie von dort.
  Die Kopie im Compiler entfällt, es gibt nur eine Umsetzung.
- **Festlegung (Änderung des Nutzers):** Der DDIC-Ordner steht im optionalen Abschnitt `[ddic]` mit `dir` in der
  Konfigurationsdatei (`abap-rt/src/sql/config.rs`). Die Datei wird wie für SQL gesucht: `ABAPC_DB_CONFIG`, dann
  `<Programm>.toml` neben dem Programm, dann im Arbeitsverzeichnis (Abschnitt 9 in `doc/sql-spezifikation.md`). Der Pfad
  ist relativ zur Konfigurationsdatei. Die zunächst geplante Umgebungsvariable `ABAPRT_DDIC_DIR` gibt es nicht.
- **Keine Datei oder kein Abschnitt:** Keine Ordner-Quelle und kein Fehler. Die Suche nutzt `find_config`, nicht
  `load_default` (dort ist eine fehlende Datei ein Fehler, für SQL richtig).
- **Reihenfolge:** Die eingebettete Tabelle zuerst. Die Ordner-Quelle liefert nur Namen, die sie nicht kennt. Gleicher
  Name: eingebettet gewinnt, auch wenn der Ordner kaputt ist (Test `broken_folder_is_not_asked_for_a_name_the_embedded_table_knows`).
- **Ladezeitpunkt:** Konfiguration und Ordner werden bei der ersten Abfrage eines Namens gelesen, den die eingebettete
  Tabelle nicht kennt, nicht beim Start. Grund: Ein Programm ohne eingebettete Tabelle hat keinen Startaufruf. Eine
  Registrierung beim Start bräuchte deshalb eine Codegen-Änderung für alle Programme. Das Ergebnis, auch ein Fehler,
  bleibt gespeichert. Eine spätere Änderung der Dateien wirkt erst in einem neuen Lauf.
- **Registrierung ohne eingebettete Tabelle:** `typeinfo::describe` fragt zuerst die globale Registry (eingebettet) und
  danach den Zustand `FolderSlot` (noch nicht gelesen, aus, Quelle, Fehler). Kein Codegen-Umbau.
- **Fehler:**
  - Fehlender oder nicht lesbarer Ordner, nicht lesbare Datei: `TypeInfoError::Source` mit Pfad, bei jeder Abfrage eines
    nicht eingebetteten Namens.
  - Datei ohne Kopfblock mit Namen (`DD02V`/`TABNAME`, `DD04V`/`ROLLNAME`, `DD01V`/`DOMNAME`, `DD40V`/`TYPENAME`), zum
    Beispiel abgeschnitten: Fehler mit Pfad, der Ordner gilt dann als ganzes als fehlerhaft. Das ist strenger als
    `from_files`, das solche Dateien still überliest. Die Prüfung ist eine Mindestprüfung. Eine vollständige XML-Prüfung
    gibt es nicht, weil das Projekt keinen XML-Parser hat.
  - Ungültige Konfigurationsdatei oder `[ddic]` ohne `dir`: Fehler mit dem Text aus `Config`, bei Abfragen nicht
    eingebetteter Namen. Eine SQL-Konfiguration mit unbekannten Abschnitten bleibt gültig.
  - Name im Ordner, den die Laufzeit nicht darstellt (INT1, INT2, INT8): Fehler mit dem Namen, nicht „nicht gefunden“.
    Der Ordner kennt den Namen. Die eingebettete Tabelle lässt solche Namen dagegen weg (wie in 3a, „nicht gefunden“).
    Das ist eine Abweichung zwischen beiden Quellen, siehe offene Punkte.
- **Diagnose:** `ABAPRT_TYPE_INFO=<name>` findet jetzt auch Typen aus dem Ordner. Die Diagnose läuft im Prolog und nur bei
  einem Programm mit eingebetteter Tabelle. Bei Programmen ohne Tabelle gibt es keine Diagnose.
- **Nutzung von ABAP aus:** Erzeugte Programme rufen `abap_rt_type_describe` nicht auf (wie in 3a). Die Ordner-Quelle ist
  über die C-Schnittstelle und den Katalog erreichbar, aber aus einem ABAP-Programm noch nicht nutzbar.
- **Tests:**
  - `abap-rt/src/typeinfo.rs`: `folder_source_describes_structure_element_and_table_type_from_the_directory`,
    `folder_source_ignores_case_of_the_name`, `folder_source_knows_no_name_that_is_not_in_the_directory`,
    `missing_folder_is_an_error_at_the_first_lookup_and_names_the_path`,
    `truncated_file_is_an_error_that_names_the_file_for_every_lookup`,
    `element_the_runtime_format_cannot_describe_is_an_error_not_not_found`,
    `embedded_source_wins_over_the_folder_with_the_same_name`, `folder_adds_the_names_the_embedded_table_lacks`,
    `broken_folder_is_not_asked_for_a_name_the_embedded_table_knows`.
  - `abap-rt/src/sql/config.rs`: `ddic_section_is_optional`, `ddic_dir_is_resolved_against_the_configuration_directory`,
    `ddic_section_without_dir_is_an_error`, `unknown_and_new_sections_do_not_break_the_sql_configuration`,
    `ddic_dir_from_a_file_without_the_section_is_none_and_no_error`, `ddic_dir_from_no_file_is_none_and_no_error`,
    `ddic_dir_is_found_next_to_the_program_and_resolved_there`,
    `ddic_dir_from_the_environment_variable_file_is_resolved_against_its_directory`,
    `ddic_dir_lookup_reports_a_missing_environment_file_and_an_invalid_file`.
  - `abap-compiler/tests/type_folder_tests.rs` (Integration, Fall `m53_ddic_type_table`): Konfiguration neben dem Programm
    mit unbekanntem Abschnitt, Konfiguration über `ABAPC_DB_CONFIG` mit Pfad relativ zur Datei, eingebettet gewinnt,
    ohne Datei und ohne Abschnitt (kein Fehler), fehlender Ordner mit Pfad, ungültige Datei, eingebettet trotz fehlendem
    Ordner.
- **Dokumentation:** `doc/sql-spezifikation.md`, Abschnitt 9 (Beispiel und Erklärung zu `[ddic]`).
- **Offen:**
  - ABAP-Anweisungen (`CREATE DATA`, `CASTING`) und Codegen für `abap_rt_type_describe`. `CREATE DATA` ist seit
    2026-12-03 in FR-032 umgesetzt (Stufe 1); es nutzt `typeinfo::describe` direkt in der Laufzeit, nicht die C-Funktion
    `abap_rt_type_describe`. `CASTING` bleibt offen.
  - Diagnose für Programme ohne eingebettete Tabelle braucht einen Startaufruf im Prolog (Codegen für alle Programme).
    Entscheidung des Nutzers.
  - Abweichung „nicht gefunden“ (eingebettet) und Fehler (Ordner) für Namen, die die Laufzeit nicht darstellt.
  - Die Ordner-Quelle liest nicht nach. Eine Änderung der Dateien zur Laufzeit wirkt nicht.
  - Der Leser der Remote-Bausteine (`fugr_xml.rs`) ist noch nicht in `abap-rt` verschoben (offen aus Schritt 1).
  - Die Konfiguration ist nach Umgebungsvariable oder Programmname gesucht, nicht nach einer Option des Programms.
