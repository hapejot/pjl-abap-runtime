# FR-031: Zentrales Typ-Modul in abap-rt (Typquelle, Katalog, Layout, Semantik), zunächst ohne Verdrahtung

Status: Stufe 1 umgesetzt (2026-12-03). Die Entscheidungen aus der Messung (INT4 Breite 10, DEC mit Ziffernzahl) sind umgesetzt, siehe „Umsetzung nach der Messung“. Stufe 2 teilweise umgesetzt: Die RFC-Schnittstelle aus dem DDIC-Ordner löst ihre Typen über den Katalog auf, siehe „Verdrahtung RFC“. Stufe 2b umgesetzt (2026-12-03): Die Übersetzung der Typen (Elemente, Strukturen, Tabellentypen, SQL-Layout, Dynpro-Typen) löst über den Katalog auf, siehe „Verdrahtung Übersetzung“. Stufe 2c umgesetzt (2026-12-03): Das Satzlayout des Datei-Adapters kommt aus dem Katalog, siehe „Verdrahtung Dateiadapter“. Systemzugriff offen. Stufe 3: Das Modul liegt seit 2026-12-03 in `abap-rt` (Schritt 1 umgesetzt, siehe „Verschiebung nach abap-rt“).
Beispiel: keines direkt (Grundlage für FR-030 Stufe 2 und 3 sowie für die Typen von FR-023).
Stelle im Beispiel: keine.
Voraussetzung: FR-030 Stufe 1 (DDIC-XML als Typquelle, umgesetzt in `abap-rt/src/ddic.rs`, seit 2026-12-03; vorher `abap-compiler/src/ddic.rs`).

## Problem

Die Typbeschreibung liegt an mehreren Stellen und wird dort jeweils anders gelesen:

- `ddic.rs` liest abapGit-XML in `Ddic` (Strukturen, Datenelemente, Tabellentypen). Domänen gehen dort in die Datenelemente ein.
- `rfc.rs` (Compiler) prüft Schnittstellen gegen dieselbe DDIC-Liste, eigene Fehlertexte inklusive.
- `abap-rt/src/rfc.rs` und `abap-rt/src/sql/` führen eigene Feldlagen (`FieldSpec`, Layouts der Tabellenzeile) und eigene
  Regeln für NUM und CHAR beim Schreiben.
- Die Versätze einer Struktur werden in Lowering und Codegen getrennt berechnet.

Es gibt keine Stelle, die einen Typnamen auflöst, Zyklen erkennt, Ergebnisse zwischenspeichert und Versätze und Initialwerte
an einer Stelle berechnet. Dadurch wird die Regel an mehreren Orten gepflegt.

Ziel dieses FR ist ein Modul, das diese Aufgaben an einer Stelle bündelt. Die Verdrahtung kommt später, wenn der Systemzugriff steht.

## Festlegungen des Nutzers (2026-12-03, verbindlich)

1. **Kein neues Crate.** Überholt am 2026-12-03: Das Modul liegt in `abap-rt` (als Modul, kein neues Crate), siehe „Verschiebung nach abap-rt“. Ursprünglich lag es im Compiler unter `abap-compiler/src/types/` (`mod.rs` und Unterdateien). Gründe:
   DDIC, Lowering, Codegen und RFC liegen eng beieinander.
2. **Ein Abstraktionspunkt für das Laden.** Ein Lader-Trait `TypeSource` liefert die Rohbeschreibung je Name. Clients des
   Moduls wissen nicht, ob die Daten aus Dateien, aus dem System oder aus einem Cache kommen. Auflösung und Cache liegen im Katalog.
3. **Losgelöst.** In diesem Schritt ändert sich kein bestehendes Verhalten. Bestehende Dateien (`ddic.rs`, `rfc.rs`,
   `lower/*`, `codegen/*`) werden nur gelesen. Die einzige Änderung außerhalb des Moduls ist `pub mod types;` in
   `abap-compiler/src/lib.rs`.
4. **Keine Abbildung auf SAP-Typcodes.** Die Typcodes gehören an die Grenze zum Wrapper, nicht in das Modul.
5. **Physische Längen wie im Unicode-SAP (2026-12-03).** Die DDIC-Längen (`LENG`, Stellen) bilden ab, was die Länge in einem
   Unicode-SAP ist. Intern werden Werte in beliebiger Länge abgelegt (wie `String` und `Vec`), ohne feste Speicherbereiche.
   Die Layouts von Strukturen brauchen dafür keine festen Byte- oder Zeichenversätze für die Ablage. Wo Versätze für die
   Datei- und RFC-Übergabe nötig sind, werden sie aus den physischen Längen berechnet, nicht vom Speicher abgeleitet.

## Umfang

### Stufe 1: Modul ohne Verdrahtung (umgesetzt)

Aufbau (`abap-compiler/src/types/`):

- `mod.rs`: Modulbeschreibung und Re-Exporte.
- `error.rs`: `TypeError` mit englischen Meldungen (feste Texte, keine Übersetzungstabelle).
- `abap_type.rs`: `AbapType` mit den Kategorien `Char(n)`, `Num(n)`, `Date`, `Time`, `Int1`, `Int2`, `Int4`, `Int8`,
  `Dec { bytes, scale }`, `Struct(Layout)`, `Table(Zeilentyp)`. Dazu Längen (Zeichen, Bytes), `Value` (Initialwert, Text oder
  Ganzzahl), `initial()` und `fit()` (Einpassen eines Textes in Char und Num).
- `layout.rs`: `Layout` und `LayoutField` mit Name, Typ, Versatz in Zeichen und Breite. Versätze sind kumulativ.
- `source.rs`: Trait `TypeSource` mit `load(name)` (Rohbeschreibung oder `None`) und `origin(name)` (erwartete Fundstelle für
  die Meldung). `RawType` mit `Element`, `Domain`, `Struct`, `TableType` und `Unsupported`. `DirSource` liest das Projektverzeichnis
  über `project::load_ddic_dir` und damit über `ddic::from_files`. Die Logik wird nicht dupliziert.
- `catalog.rs`: `TypeCatalog<S: TypeSource>` mit `resolve(name)`. Ergebnisse werden zwischengespeichert, Zyklen werden über den
  Auflösungsstapel erkannt, fehlende Typen melden Name und erwartete Fundstelle.

### Stufe 2: Anbindung der Quellen (offen)

- Verdrahtung des Katalogs an den Compiler (Lowering liest Typen aus dem Katalog statt aus `Ddic` direkt). Erst nach einem Vergleich
  der Meldungen mit den Akzeptanzfällen der Bestandsfälle.
- Quelle aus dem System über RFC (Wrapper, siehe FR-023 und FR-030 Stufe 2). Die Fehler des Systemzugriffs gehen über
  `TypeError::Source`.
- Domänen als eigene Quelle: `ddic.rs` gibt sie nicht getrennt aus, `RawType::Domain` ist vorbereitet, wird aber von `DirSource`
  noch nicht erzeugt.

### Stufe 3: Laufzeitnutzung (offen)

Die Laufzeit (`abap-rt`) braucht die Layouts zur Laufzeit. Entschieden am 2026-12-03: Das Modul liegt in `abap-rt` (Weg b, als Modul ohne neues Crate und ohne Kopie). Die frühere Abwägung war:
(a) Die Layouts werden beim Übersetzen serialisiert und zur Laufzeit geladen (FR-030 Stufe 3),
(b) das Modul wird als Quelltext in `abap-rt` kopiert oder als kleines eigenes Crate geführt. Das wäre eine Abweichung von der
Festlegung 1 und braucht die Zustimmung des Nutzers.

## Festlegungen in Stufe 1 (Annahmen, mit dem Nutzer abzugleichen)

- **A1 Längen in Bytes.** Zeichenarten (Char, Num, Date, Time) haben 2 Byte je Zeichen (UTF-16). Int1, Int2, Int4, Int8 haben
  ihre Binärgröße (1, 2, 4, 8 Byte). Dec hat die Bytezahl aus dem DDIC (`INTLEN`). Überholt: Seit der Umsetzung nach der
  Messung ist die Bytezahl von DEC aus der Ziffernzahl abgeleitet (`dec_bytes`), nicht aus `INTLEN`. Überholt durch die Festlegung vom 2026-12-03: Bytelängen entfallen.
- **A2 Dec ohne Zeichenlänge.** `DdicType::Packed` enthält nur Bytezahl und Nachkommastellen, nicht die Ziffernzahl (`LENG`).
  Die Ziffernzahl ist aus `INTLEN` nicht eindeutig rekonstruierbar (LENG 10 und 11 ergeben beide 6 Byte). Deshalb trägt
  `AbapType::Dec` die Bytezahl und die Nachkommastellen, nicht die Länge in Ziffern. Abweichung vom Auftrag, siehe offene Punkte.
  Überholt durch Entscheidung A (Umsetzung nach der Messung): der Typ führt die Ziffernzahl.
- **A3 Layout nur für flache Strukturen.** Versätze in Zeichen sind nur für Komponenten mit Zeichenlänge definiert (Char, Num,
  Date, Time und flache Strukturen daraus). Eine Komponente mit Int oder Dec oder Tabelle macht die Struktur nicht flach. Das
  Layout meldet `TypeError::NotFlat`. Es gibt keine Regel, wie Int- oder Dec-Komponenten in Zeichen zu zählen sind.
  Überholt für INT4 und DEC: beide zählen mit ihrer physischen Länge in Zeichen (10 Stellen bzw. Ziffernzahl), siehe
  Umsetzung nach der Messung. Tabellen und Strings bleiben nicht flach.
- **A4 Einpassen von Char.** Rechts auffüllen mit Leerzeichen, rechts kürzen. Die Länge wird in UTF-16-Einheiten gezählt. Schnitte
  innerhalb eines Surrogatpaares sind ein Fehler (`TypeError::SplitSurrogate`), kein stilles Kürzen.
- **A5 Einpassen von Num.** Wie `abap-rt/src/rfc.rs` (`num_bytes`): Leerraum am Rand wird entfernt, ein leerer Text ergibt
  `0...0`, links mit Nullen auffüllen, Nicht-Ziffern sind ein Fehler, zu viele Stellen sind ein Überlauf und kein Kürzen. Die
  Regel ist Projektfestlegung und nicht gegen SAP-Doku belegt.
- **A6 Nicht definiert in Stufe 1.** Initialwert von Dec und Tabelle, Einpassen von Text in Date, Time, Int und Dec, Strings
  (`STRG`). Sie liefern `TypeError::Unsupported` mit Name und Grund. Keine Regel wird erfunden. Überholt für Strings: seit der
  Umsetzung nach der Messung ist `STRG` als `AbapType::Str` ohne feste Größe abgebildet (leerer Initialwert, Einpassen
  ohne Schnitt). Initialwert von Dec und Einpassen für Int und Dec bleiben offen.

## Akzeptanzfälle

Stufe 1 hat keinen Akzeptanzfall, weil nichts verdrahtet ist. Die bestehenden Fälle in `tests/acceptance/` bleiben unverändert grün.
Die Prüfung erfolgt über Unit-Tests in `abap-compiler/src/types/` (`#[cfg(test)] mod tests`):

- Auflösung: Element, Struktur, Tabellentyp mit Zeilentyp (Katalog mit Test-Source).
- Cache: der zweite Aufruf liest nicht erneut (Zähler im Test-Source).
- Zyklus: Tabellentyp, dessen Zeilentyp sich selbst bezeichnet, ergibt `Cycle`.
- Fehlender Typ: `UnknownType` mit Name und erwarteter Fundstelle.
- Layout: kumulative Versätze, Gesamtbreite, Nicht-flache Komponente ergibt `NotFlat`.
- Initialwerte: Char Leerzeichen, Num Nullen, Date `00000000`, Time `000000`, Int `0`.
- Einpassen: Char kürzen und auffüllen, Num mit Nullen, Num mit Überlauf, Num mit Nicht-Ziffern, Surrogat-Schnitt.
- Lesen aus dem Projektverzeichnis: `DirSource` liefert Struktur, Element und Tabellentyp aus einem kleinen XML-Satz.

## Offene Punkte

- **O1 Dec-Länge (erledigt):** `AbapType::Dec` trägt die Ziffernzahl (`digits`, aus `LENG`) und die Nachkommastellen. `ddic.rs`
  gibt `LENG` als `digits` aus (Entscheidung A, additiv). Die Bytezahl wird daraus abgeleitet.
- **O2 Int- und Dec-Komponenten in Strukturen (erledigt):** Int und Dec sind auflösbar, `NotFlat` entfällt für sie. Die Versätze
  sind in Zeichen aus den physischen Längen berechnet (Arbeitshypothese, siehe Umsetzung nach der Messung). Ob Datei- und
  RFC-Übergabe Bytes oder Zeichen brauchen, ist nicht belegt und wird bei der Verdrahtung (Stufe 2) geprüft.
- **O3 Domänen:** `DirSource` liefert keine Domänen, weil `ddic.rs` sie nicht getrennt ausgibt.
- **O4 Namensgleichheit:** Derselbe Name als Datenelement und Struktur. Der Katalog nimmt den Eintrag der Quelle, ohne Regel.
  Die Frage, ob DDIC-Namen über Objektarten hinweg eindeutig sind, ist nicht geklärt.
- **O5 Groß- und Kleinschreibung:** Namen werden in Kleinbuchstaben geführt, wie in `ddic.rs`.
- **O6 Leerraum bei NUM:** Die Entfernung von Leerraum am Rand (A5) stammt aus `abap-rt`. Ob SAP beim Zuweisen von `c` nach `n`
  so verfährt, ist nicht belegt.
- **O7 Verdrahtung:** RFC (`rfc.rs`, Schnittstelle aus dem DDIC-Ordner) nutzt das Modul seit dem Abschnitt „Verdrahtung RFC“.
  Die Übersetzung (`lower/mod.rs`, `preload_ddic`) nutzt es seit „Verdrahtung Übersetzung“. Das Satzlayout des
  Dateiadapters kommt seit „Verdrahtung Dateiadapter“ aus dem Katalog. Die Laufzeit (`abap-rt/src/sql/`) nutzt das Modul
  noch nicht. Die Doppelung mit `abap-rt` bleibt bis Stufe 3 bestehen (der Leser und der Katalog sind seit 2026-12-03 nur noch in `abap-rt`).
- **O8 Stand der Feldlängen:** Die Bytes je Typ (A1) entfallen seit der Festlegung vom 2026-12-03. Die Längen von
  INT1, INT2 und INT8 in Zeichen sind die DDIC-LENG-Werte, gemessen auf `h20` über DD04L: 3, 5 und 19 Stellen. Erledigt
  für das Layout. Das Programm kann die Typen noch nicht führen, RFC bleibt abgewiesen.

## Umsetzung nach der Messung (2026-12-03)

Die Entscheidungen des Nutzers aus der Messung sind umgesetzt. Die Stufe-1-Beschreibung oben gilt für INT4 und DEC nicht
mehr, wo sie hier abweicht. Der Messabschnitt darunter ist unverändert.

- **Entscheidung B (INT4):** Die Breite von INT4 ist 10 Stellen. Das ist eine feste Eigenschaft des eingebauten Typs
  (`INT4_DIGITS` in `abap-compiler/src/types/abap_type.rs`), nicht aus der Quelle gelesen. Der Speicher bleibt 4 Byte
  (binär). Gestützt durch die Messung: 13 von 13 Feldern mit LENG 10.
- **Entscheidung A (DEC):** Die Ziffernzahl (LENG) bleibt im Typ. `DdicType::Packed` trägt `digits` (`ddic.rs`, additiv
  aus LENG gelesen). `AbapType::Dec { digits, scale }`. Die Bytezahl ist daraus abgeleitet (`dec_bytes`: `digits / 2 + 1`),
  nicht aus INTLEN. Die Regel stützt sich auf die Messtabelle (acht gemessene Paare, Test
  `packed_byte_count_matches_the_measured_pairs`). Sie ist nicht aus der SAP-Doku belegt.
- **Versätze:** Ein Layout rechnet in Zeichen aus den physischen Längen, kumulativ: Char und Num mit n, Date 8, Time 6,
  INT4 10, DEC die Ziffernzahl, flache Strukturen mit ihrer Breite. `NotFlat` gilt für Tabellen und Strings. INT1, INT2
  und INT8 haben noch keine festgelegte Länge und liefern `Unsupported` (O8).
- **Dynamische Werte:** `AbapType::Str` (STRG) hat keine feste Größe. Einpassen kürzt nicht, der Initialwert ist leer.
  `Str` ist neu im Typ-Set. Die Quelle `ddic.rs` liefert `STRG` schon.
- **Strukturen mit Int oder Dec** sind auflösbar. Der Test `integer_component_makes_the_struct_not_flat` ist ersetzt durch
  `integer_component_takes_ten_characters_in_the_layout` (Layout) und `struct_with_int_and_dec_resolves_to_a_flat_layout`
  (Katalog).
- **Außerhalb des Moduls:** `ddic.rs` (Feld `digits`, nur additiv) und `lower/mod.rs` (zwei Muster mit `..`, Verhalten
  unverändert). Die übrigen Leser von `DdicType` sind unverändert.

### Annahmen dieser Umsetzung

| Aussage | Status |
|---|---|
| Versätze für Strukturen in Zeichen, aus den physischen Längen (Stellen für DEC und INT4) | Arbeitshypothese (Annahme), nicht belegt. Bytes oder Zeichen für Datei und RFC offen (O2). |
| Bytelänge DEC = LENG / 2 + 1, aus der Ziffernzahl abgeleitet | gestützt (91 Messzeilen mit INTLEN = LENG / 2 + 1), nicht belegt. Entfällt seit der Festlegung vom 2026-12-03. |
| LENG bei DEC zählt alle Ziffern einschließlich Nachkommastellen | gestützt, nicht belegt (Annahme zur LENG-Bedeutung, wie in der Messung) |
| INT4 hat 10 Stellen als feste Breite | gemessen (13 von 13), als feste Breite übernommen. Doku-Konvention nicht belegt. |
| Initialwert eines Strings ist leer, Einpassen kürzt nicht | ABAP-Standard nach Kenntnis, nicht gegen sap-specialist oder ABAP-Doku geprüft |

Offen bleiben O3 (Domänen), O4 (Namensgleichheit), O7 (Verdrahtung) und O8 (Feldlängen von INT1, INT2, INT8).

## Festlegung zu Bytelängen (2026-12-03, Annahme entfällt)

Die Übergabe an den RFC-Wrapper erfolgt als Text. Der SDK kodiert die gepackte Darstellung selbst. Dateien und Akzeptanzfälle
nutzen Text ebenfalls. Das Modul braucht deshalb keine Bytelängen. Umgesetzt:

- Entfernt: `AbapType::byte_len()`, `dec_bytes()`, die Summe der Bytes einer Struktur und die Tests dazu (Bytezahl je Typ,
  Messpaare von `dec_bytes`).
- Bleibt: Länge in Zeichen und Stellen (`AbapType::char_len()`, `Layout`). Die Ziffernzahl von DEC (LENG) ist die physische Länge.
- Überholt: A1 (Längen in Bytes), die Bytelänge von DEC in der Tabelle „Annahmen dieser Umsetzung“, die Bytes in O8 und der
  Teil der Stufe-1-Beschreibung, der „Längen (Zeichen, Bytes)“ nennt.
- Unverändert: Messung Schritt C und die Annahmen zu LENG. Die Messwerte zu INTLEN bleiben als Messergebnis stehen.
- Offen: Ob die Übergabe an den RFC-Wrapper in Zeichen aus dem Layout genügt, wird bei der Verdrahtung (O2, Stufe 2) geprüft.
  Ob OFFSET in DFIES Bytes oder Zeichen meint, ist nicht gemessen.

## Verdrahtung RFC (Stufe 2, Teil 1, 2026-12-03)

Die Schnittstelle eines Remote-Bausteins aus dem DDIC-Ordner (`interface_from_ddic` in `rfc.rs`) löst ihre Typen über
`TypeCatalog` auf. Die Übergabe an die Laufzeit (`RemoteParam`, `RemoteComponent`, `RemoteField`) und das Verhalten bleiben
unverändert. Die Meldungen bleiben wörtlich, die Akzeptanzfälle `m52_*` sind unverändert.

- **Quelle:** `DirSource::new` mit dem `Ddic`, das der Projektlader schon gelesen hat. Keine zweite Lesung, keine Ladelogik in
  `rfc.rs`. Der Übersetzer hat in `lower/mod.rs` (`preload_ddic`) keinen Ordnerpfad, deshalb kein `DirSource::open`. Der Ort, den
  `DirSource` für seine Meldungen hält, bleibt leer; die Meldungen dieses Pfades nennen den Ort nicht.
- **Katalog (`types/catalog.rs`):** neu `kind_of` (Art eines Namens, `NameKind`), `element_type` (Datenelement oder Domäne),
  `components` (Komponenten einer Struktur als Typen, ohne Flachheitsprüfung) und `table_row` (Zeilentyp als Name). Sie lesen die
  Quelle direkt und nutzen den Cache nicht. Grund: `resolve` baut ein Layout, und das scheitert für STRG, INT1, INT2 und INT8.
  Die Schnittstelle muss diese Komponenten aufnehmen und die Ablehnung am Aufruf lassen, wie bisher.
- **Nicht abbildbare Tabellentypen (`types/source.rs`):** `RawType::UnsupportedTableType` behält die Art. Als skalarer Parameter
  ergibt er weiter „is a table type, which is only supported for TABLES“.
- **Abbildung auf RFC-Typen:** `wire_type` nimmt `AbapType` statt `DdicType`. Die Zuordnung ist dieselbe (5w, W5 und W6).
- **Annahme „Struktur liefert sich selbst“ (row_type):** nicht über `TypeCatalog::row_type` genutzt. Bei DBSTRUCT gilt die Regel
  schon in `components` (die Struktur ist ihre Zeile). Bei TYP würde `row_type` eine Struktur als Tabellentyp annehmen, die
  bisherige Meldung „fehlende Datei `.ttyp.xml`“ ginge verloren. Und `row_type` scheitert an Strukturen mit STRG, INT1, INT2
  oder INT8, weil dafür kein Layout entsteht.

Abweichungen und offene Punkte:

- **Gleicher Name als Datenelement und Struktur (O4):** `DirSource::load` sucht Struktur vor Datenelement. Der bisherige
  Skalarweg suchte Datenelement zuerst. Ein solcher Name ergibt jetzt die Struktur. Ob DTEL und TABL im SAP denselben Namen
  haben können, ist nicht belegt (sap-specialist nicht gefragt).
- **Kopie des `Ddic` je Baustein:** `interface_from_ddic` kopiert das `Ddic` für jeden Baustein im Ordner. Bei vielen Bausteinen
  ist das ein Kostenpunkt. Eine geteilte Quelle braucht eine Änderung in `lower/mod.rs`, die nicht Teil dieses Schritts war.

## Messung Schritt C (2026-12-03)

Nur DDIC-Metadaten aus dem System H20, gelesen über `DDIF_FIELDINFO_GET`. Keine Tabelleninhalte, keine Schreibaufrufe,
keine Objekte angelegt, kein Eingriff im System. Die Zugangsdaten stehen nur in der Umgebung, nicht in diesem Dokument.

### Vorgehen

1. Feature `rfc`, Destination über `ABAPC_RFC_DESTINATION`. Der Zeilentyp DFIES (49 Komponenten) stammt aus dem bestehenden
   Akzeptanzfall `m42_rfc_ddic_row`. Die Probe lag im Scratch-Ordner (`fr031-schritt-c`), nicht im Repo.
2. Aufruf je Tabelle mit geleerter Ausgabetabelle. Ausgegeben werden nur Felder mit DATATYPE `INT4` oder `DEC`.
   Die Zeilenzahl je Aufruf wurde mitgeschrieben, damit eine Anhäufung über Aufrufe auffällt (keine gefunden).
3. Geprüfte Kandidaten: T001, MARA, BKPF, VBAP, BSEG, LFA1, KNA1, TBTCP, DD03L, EKPO, VBRK. Die Probe lief zweimal, beide
   Läufe stimmen überein.
4. Auswertung: 104 Zeilen (13 INT4, 91 DEC). Die Konsistenz wurde je DEC-Zeile geprüft.

### Gemessene Werte (Auswahl)

| Tabelle | Feld | DATATYPE | LENG | INTLEN | DECIMALS |
|---|---|---|---|---|---|
| MARA | MAXC | DEC | 15 | 8 | 3 |
| MARA | SCM_MATURITY_DUR | DEC | 11 | 6 | 0 |
| MARA | VPREH | DEC | 5 | 3 | 0 |
| MARA | MHDRZ | DEC | 4 | 3 | 0 |
| MARA | GEWTO | DEC | 3 | 2 | 1 |
| VBAP | ANTLF | DEC | 1 | 1 | 0 |
| VBRK | CHANGED_ON | DEC | 21 | 11 | 7 |
| BKPF | KURSX | DEC | 28 | 15 | 14 |
| VBAP | ANZSN | INT4 | 10 | 4 | 0 |
| TBTCP | STEPCOUNT | INT4 | 10 | 4 | 0 |
| DD03L | SRS_ID | INT4 | 10 | 4 | 0 |
| EKPO | ARUN_ORDER_PRIO | INT4 | 10 | 4 | 0 |

Zusammenfassung der gemessenen Zeilen:

- **INT4:** 13 Felder (VBAP.ANZSN, BSEG.PENDAYS, TBTCP 8 Felder, DD03L.SRS_ID, EKPO.ANZSN, EKPO.ARUN_ORDER_PRIO). Alle 13 haben
  LENG 10, INTLEN 4, DECIMALS 0.
- **DEC:** 91 Felder mit LENG 1, 3, 4, 5, 6, 7, 9, 11, 15, 21 und 28. Bei allen 91 gilt DECIMALS <= LENG und
  INTLEN = floor(LENG/2) + 1.
- **Gegenprobe zu A2:** LENG 4 (MHDRZ) und LENG 5 (VPREH) ergeben beide INTLEN 3. Damit ist gemessen, dass INTLEN allein die
  Ziffernzahl nicht eindeutig angibt. LENG muss erhalten bleiben.

### Gemessen oder vermutet

| Aussage | Status |
|---|---|
| DEC-Feld liefert LENG und DECIMALS in der Feldliste | gemessen (91 Felder) |
| DEC: INTLEN = floor(LENG/2) + 1 Bytes | gemessen an 91 Zeilen, passt zum gepackten Format (Ziffern plus Vorzeichen-Halbbyte). Die Regel selbst ist nicht aus der SAP-Doku belegt. |
| DEC: LENG zählt alle Ziffern einschließlich Nachkommastellen | nur gestützt (DECIMALS <= LENG, INTLEN passt zur Gesamtzahl). Nicht gemessen, nicht aus der Doku belegt. Vermutung. |
| INT4: LENG 10 in der Feldliste | gemessen (13 von 13) |
| INT4: INTLEN 4 | gemessen (13 von 13) |
| INT4: LENG 10 als feste Ziffernzahl der Anzeige | vermutet, nicht belegt |
| OFFSET in DFIES (Bytes oder Zeichen) | nicht gemessen |
| Unicode-Stand und Release des Systems H20 | nicht gemessen |

### Aussage zu den Wegen

- **O1 (Ziffernzahl von DEC):** Die Messung zeigt, dass LENG je Feld verfügbar ist und nicht aus INTLEN ableitbar ist. Damit
  ist die Grundlage da, `ddic.rs` um LENG zu erweitern. Die Entscheidung dazu ist eine Code-Entscheidung, keine Messung.
- **O2 (Länge von INT4 in der Feldliste):** gemessen LENG 10, INTLEN 4. Die Regel für Versätze (Bytes oder Zeichen) ist offen.
- **Wege A und B (Stufe 3, Serialisierung oder Quelltext/eigenes Crate):** Die Messung entscheidet keinen der beiden Wege.
  Die Wahl ist eine Architekturentscheidung nach Festlegung 1 und braucht die Zustimmung des Nutzers. Annahme: "A" und "B" meinen
  die Wege (a) und (b) aus Stufe 3. Der Abschnitt nennt "C" im Titel für diese Messung.
- **Ergebnis:** Keiner der Wege ist durch die Messung entschieden.

### Offene Punkte

- LENG-Bedeutung für DEC (Ziffern einschließlich Nachkommastellen) gegen die ABAP- oder DDIC-Doku belegen (sap-specialist).
- INT4 mit LENG 10 als Doku-Konvention belegen.
- Bedeutung von OFFSET in DFIES (Bytes oder Zeichen) messen, falls O2 die Versätze braucht.
- Nur ein System und ein Release gemessen. Andere Releases und Unicode-Stand nicht geprüft.
- Die Probe ist nicht im Repo. Ein Akzeptanzfall ist für diese Messung nicht vorgesehen.

## Verdrahtung Übersetzung (Stufe 2b, 2026-12-03)

Die Übersetzung löst Elemente, Strukturen und Tabellentypen über den Katalog auf. Die Maps des Lowerers (`names`,
`ddic_dynpro_types`, `ddic_unsupported`, `ddic_layouts`) füllt `preload_ddic` aus den Ergebnissen. `decl.rs` ist unverändert.

- **Ein Katalog je Übersetzung:** `preload_ddic` legt einen `TypeCatalog` über `DirSource` an (ein `Ddic`-Klon). Die
  Schnittstellen der Remote-Bausteine laufen über denselben Katalog: `rfc::interface_from_catalog`. `interface_from_ddic`
  bleibt als Hülle für Aufrufer mit eigenem `Ddic` (nur Tests).
- **Aufrufe je Art:** Element über `kind_of` und `element_type`. Struktur über `components`, ohne Layout, damit STRG, INT1
  und die übrigen Komponenten nicht am Layout scheitern. Tabellentyp über `kind_of` und `table_row`; der Zeilentyp
  kommt aus `names` (wie vorher). Ein Name, den der Katalog als andere Art führt, wird übergangen (Reihenfolge der
  Quelle, O4).
- **Abbildung:** `lowered_ty` (Katalogtyp zu `Ty`), `dynpro_of` (Katalogtyp zu `FieldType`). `table_layout` nimmt die
  Komponenten des Katalogs. Das SQL-Layout (`abap-sql-ir`) bleibt im Format gleich.
- **Ty::Packed trägt Stellen** (`digits`, `scale`), nicht Bytes. Festlegung b vom 2026-12-03 umgesetzt. Verwender:
  `codegen/data.rs` (2), `codegen/decl.rs`, `codegen/layout.rs` (3), `lower/sql.rs` (3). Jeder Verwender rechnet die
  Bytes lokal mit `packed_bytes(digits)` = `digits / 2 + 1`, mit Kommentar (`lower/ir.rs`).
- **Bytes bleiben, wo die Quelle sie verlangt:** `FieldType::Packed { bytes }` (Dynpro, Laufzeit-ABI in Bytes) und
  `abap-sql-ir` `AbapType::Packed { bytes }` (Zeilenformat des Datei-Adapters, `abap-rt/src/sql`). Beide werden aus den
  Stellen berechnet. Die Laufzeit (`abap-rt`) hat keine Schnittstellenänderung.
- **Regel für Bytes ohne DDIC** (`TYPE p LENGTH n`, n Bytes): 2n - 1 Stellen, dann `packed_bytes` wieder n. Der Übersetzer
  erzeugt heute kein `Ty::Packed` ohne DDIC (lokales `TYPE p` wird nicht als gepackte Zahl geführt). Die Regel steht
  im Code als Doku.

**Annahme mit Verhaltensrisiko:** Die Bytezahl folgt jetzt aus den Stellen (`digits / 2 + 1`), nicht aus INTLEN. Das ist
für die gemessenen Werte gleich (91 DEC-Zeilen der Messung, Schritt C). In den Fixtures des Projekts gibt es keine INTLEN
außerhalb von `libraries/` und `sample-archives/`. Ein DDIC-Export mit anderem INTLEN würde anders übersetzt. Die Akzeptanzfälle
mit Ausgabe bleiben unverändert grün. Belegung dieser Regel gegen SAP offen (O2, O8).

**Geänderte Meldungen (Katalog statt `ddic.rs`):** Die Meldung eines nicht abbildbaren Typs ist jetzt der Text von
`TypeError` (Name in Kleinbuchstaben, siehe `types/error.rs`). Alt und neu stehen in `doc/sprache.md`, Abschnitt 2. Akzeptanzfälle angepasst:
`m25_error_fltp_element`, `m25_error_int2_component`, `m25_error_ttyp_sorted`. Die Meldungen der Zeilenart (`has row type ...
which is not supported as a table row`) und die RFC-Meldungen (`m52_*`, `m42_*`) bleiben wörtlich.
Neu und nur für einen nicht geführten Typ (INT1, INT2, INT8 oder Struktur als Komponente, die der Lader nicht liefert):
`type '<name>' is not supported: the translator has no ABAP type for it`. Kein Akzeptanzfall, weil der Lader diesen Fall nicht liefert.

## Verdrahtung Dateiadapter (Stufe 2c, 2026-12-03)

Das Satzlayout des Dateiadapters (`TableLayout` in `abap-sql-ir`, FR-022) kommt aus dem Katalog. `table_layout` in
`lower/mod.rs` bekommt das Katalog-Layout (`TypeCatalog::layout_of`) und übernimmt Felder, Reihenfolge und Breite in Zeichen
von dort. Die Schlüssel kommen weiter aus `KEYFLAG` (`ddic.keys`). Das Format von `TableLayout` und die Laufzeit bleiben
unverändert.

- **Typart bleibt beim Adapter:** Der Adapter nimmt nur C, N, D und T (FR-022, Stufe 1). INT4 und DEC haben im Katalog eine
  Breite (10 Stellen bzw. Ziffernzahl), werden für den Dateiadapter aber abgewiesen (`table_layout` gibt `None`).
  STRG, INT1, INT2 und INT8 scheitern schon am Katalog-Layout (`layout_of`), die Tabelle hat dann kein Layout. Die Meldung
  `file adapter: table ... has no DDIC layout` ist unverändert.
- **Breiten nur noch aus dem Katalog:** Vorher rechnete `table_layout` die Breiten selbst (`n`, 8 für D, 6 für T). Jetzt
  steht die Breite in `LayoutField::width`, also in `AbapType::char_len()`.
- **Versätze:** `TableLayout` führt keine Versätze. Die Laufzeit (`abap-rt/src/sql/file.rs`) rechnet sie kumulativ aus den
  Längen. Ein Test prüft, dass diese Summe den Versätzen des Katalogs entspricht. Die Regel steht damit weiter in `abap-rt`,
  bis das Format einen Versatz führt. Die Änderung dafür war nicht Teil dieses Auftrags.
- **Einheit:** Für die Datei gilt Zeichen (FR-022, Festlegung 1). Die Frage O2 ist für die Datei damit durch die Festlegung
  entschieden. Für RFC bleibt sie offen.
- **Meldungen:** Keine geändert. Keine neue Meldung. `doc/sprache.md` bleibt unverändert.
- **Tests:** `lower/mod.rs` (`file_layout_takes_c_n_d_and_t_fields_from_the_catalog_layout`,
  `file_layout_lengths_add_up_to_the_catalog_offsets`, `file_layout_is_refused_for_int_dec_and_empty_character_fields`,
  `file_table_with_c_n_d_and_t_gets_its_layout_through_the_translation`,
  `file_table_with_string_component_gets_no_layout_through_the_translation`) und `sqlcheck.rs`
  (`file_table_with_packed_field_has_no_layout_and_is_reported`).

**Offen:** Die Laufzeit (`abap-rt/src/sql/`) nutzt das Modul noch nicht (O7). Versätze für RFC in Bytes oder Zeichen (O2).
INT1, INT2, INT8 bleiben abgewiesen (O8). Domänen (O3) und Namensgleichheit (O4).

## Verschiebung nach abap-rt (FR-030 Stufe 3b, Schritt 1, 2026-12-03)

Festlegung des Nutzers (verbindlich, 2026-12-03): DDIC-Leser und Typ-Katalog liegen in `abap-rt` als Modul, ohne neues
Crate. Der Compiler nutzt sie von dort. Eine Umsetzung für beide. Grund: Die Laufzeit braucht die Layouts für Stufe 3b.

Was wohin:

- `abap-rt/src/ddic.rs` (vorher `abap-compiler/src/ddic.rs`): `from_files`, `Ddic`, `DdicType`, `TableType`,
  `SUPPORTED_CONVERSION_ROUTINES`. Dazu die XML-Helfer `xml_blocks` und `xml_value` (vorher in `inspect/model.rs`), die
  Schnittstellen-Typen `ParamKind`, `XmlParam`, `XmlFunction` und die Verzeichnisfunktionen `is_ddic_file`, `dir_files`,
  `load_dir`, `xml_files_in`.
- `abap-rt/src/types/` (vorher `abap-compiler/src/types/`): `mod`, `abap_type`, `catalog`, `error`, `layout`, `source`,
  `usage_tests`. Die Unit-Tests wandern mit.
- Bleibt im Compiler: `fugr_xml.rs` (Leser der Schnittstellen, nutzt den Lexer), `rfc.rs`, `project.rs` (ZIP, Quellen,
  Zusammenführung) und `typetable.rs` (vorher `types/embed.rs`, Serialisierung für den Codegen; nutzt den Katalog und
  `abap_rt::typeinfo`).
- Keine Abhängigkeit von `abap-rt` auf den Compiler. Keine neue externe Abhängigkeit, kein neues Crate.

Entscheidungen:

- **DirSource ohne `project.rs`:** `DirSource::open` ruft `ddic::load_dir` auf. Der Verzeichnisleser liegt in `abap-rt`. Der
  Compiler nutzt dieselben Funktionen (`ddic::dir_files` in `SourceParts`, `ddic::xml_files_in` für die Remote-Bausteine).
  Das Lesen aus dem ZIP bleibt im Compiler (`zip`-Crate).
- **Ddic.functions (XmlFunction):** Die Datentypen wandern nach `abap-rt`, der Leser bleibt im Compiler. `Ddic` hält die
  Schnittstellen weiter. Verworfen: den Leser mitnehmen (rund 500 Zeilen XML-Parser, am Lexer hängt `apply_interfaces`,
  für Schritt 1 ohne Nutzen). Verworfen: eine eigene Struktur neben `Ddic` im Compiler (ändert die Signaturen von
  `lower_program_with`, `merge_sources` und der Übersetzung, ohne Nutzen für die Laufzeit).
- **Re-Exporte im Compiler:** `pub use abap_rt::ddic;` und `pub use abap_rt::types;` in `lib.rs`. `fugr_xml.rs` re-exportiert
  `ParamKind`, `XmlFunction`, `XmlParam`. `inspect/model.rs` re-exportiert `xml_blocks` und `xml_value`. Die Pfade
  `crate::ddic::...` und `crate::types::...` bleiben gültig. Geänderte Verwender: `lower/mod.rs` (`crate::typetable::type_table`)
  und `project.rs` (Verzeichnislesen, Testaufruf von `is_ddic_file`).

Abweichung in der Ausgabe: Die Zeile `info!("insert {name}")` in `ddic.rs` entfällt. `abap-rt` hat kein `tracing`, und eine
neue Abhängigkeit ist nicht erlaubt. Die Zeile war nur mit `RUST_LOG` sichtbar (`EnvFilter::from_default_env` in `abapc`).
Ohne `RUST_LOG` ändert sich nichts.

Offen:

- Die Remote-Bausteine (`*.fugr.xml`) kann die Laufzeit nicht lesen. Stufe 3b Schritt 2 (Ordner-Quelle) muss entscheiden,
  ob der Leser mit wandert.
- Die Laufzeit-Funktionen (`abap-rt/src/sql/`, `rfc.rs`) haben weiter eigene Feldlagen (O7).
