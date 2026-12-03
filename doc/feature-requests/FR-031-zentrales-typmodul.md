# FR-031: Zentrales Typ-Modul im Compiler (Typquelle, Katalog, Layout, Semantik), zunächst ohne Verdrahtung

Status: Stufe 1 umgesetzt (2026-12-03, losgelöst: kein Aufrufer in Übersetzung, RFC oder Laufzeit). Stufe 2 und Stufe 3 offen.
Beispiel: keines direkt (Grundlage für FR-030 Stufe 2 und 3 sowie für die Typen von FR-023).
Stelle im Beispiel: keine.
Voraussetzung: FR-030 Stufe 1 (DDIC-XML als Typquelle, umgesetzt in `abap-compiler/src/ddic.rs`).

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

1. **Kein neues Crate.** Das Modul liegt im Compiler unter `abap-compiler/src/types/` (`mod.rs` und Unterdateien). Gründe:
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

Das Modul liegt im Compiler. Die Laufzeit (`abap-rt`) braucht die Layouts zur Laufzeit. Zwei Wege, Entscheidung offen:
(a) Die Layouts werden beim Übersetzen serialisiert und zur Laufzeit geladen (FR-030 Stufe 3),
(b) das Modul wird als Quelltext in `abap-rt` kopiert oder als kleines eigenes Crate geführt. Das wäre eine Abweichung von der
Festlegung 1 und braucht die Zustimmung des Nutzers.

## Festlegungen in Stufe 1 (Annahmen, mit dem Nutzer abzugleichen)

- **A1 Längen in Bytes.** Zeichenarten (Char, Num, Date, Time) haben 2 Byte je Zeichen (UTF-16). Int1, Int2, Int4, Int8 haben
  ihre Binärgröße (1, 2, 4, 8 Byte). Dec hat die Bytezahl aus dem DDIC (`INTLEN`).
- **A2 Dec ohne Zeichenlänge.** `DdicType::Packed` enthält nur Bytezahl und Nachkommastellen, nicht die Ziffernzahl (`LENG`).
  Die Ziffernzahl ist aus `INTLEN` nicht eindeutig rekonstruierbar (LENG 10 und 11 ergeben beide 6 Byte). Deshalb trägt
  `AbapType::Dec` die Bytezahl und die Nachkommastellen, nicht die Länge in Ziffern. Abweichung vom Auftrag, siehe offene Punkte.
- **A3 Layout nur für flache Strukturen.** Versätze in Zeichen sind nur für Komponenten mit Zeichenlänge definiert (Char, Num,
  Date, Time und flache Strukturen daraus). Eine Komponente mit Int oder Dec oder Tabelle macht die Struktur nicht flach. Das
  Layout meldet `TypeError::NotFlat`. Es gibt keine Regel, wie Int- oder Dec-Komponenten in Zeichen zu zählen sind.
- **A4 Einpassen von Char.** Rechts auffüllen mit Leerzeichen, rechts kürzen. Die Länge wird in UTF-16-Einheiten gezählt. Schnitte
  innerhalb eines Surrogatpaares sind ein Fehler (`TypeError::SplitSurrogate`), kein stilles Kürzen.
- **A5 Einpassen von Num.** Wie `abap-rt/src/rfc.rs` (`num_bytes`): Leerraum am Rand wird entfernt, ein leerer Text ergibt
  `0...0`, links mit Nullen auffüllen, Nicht-Ziffern sind ein Fehler, zu viele Stellen sind ein Überlauf und kein Kürzen. Die
  Regel ist Projektfestlegung und nicht gegen SAP-Doku belegt.
- **A6 Nicht definiert in Stufe 1.** Initialwert von Dec und Tabelle, Einpassen von Text in Date, Time, Int und Dec, Strings
  (`STRG`). Sie liefern `TypeError::Unsupported` mit Name und Grund. Keine Regel wird erfunden.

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

- **O1 Dec-Länge:** `AbapType::Dec` trägt Bytes und Nachkommastellen, nicht die Ziffernzahl (A2). Nach Festlegung 5 ist die
  Ziffernzahl die physische Länge. Sie muss im Typ erhalten bleiben. Lösung: `ddic.rs` gibt `LENG` aus, Änderung außerhalb
  des Auftrags, offen.
- **O2 Int- und Dec-Komponenten in Strukturen:** Nach Festlegung 5 ist die Ablage nicht mehr an feste Versätze gebunden. Das
  bisherige `NotFlat` entfällt damit für die Ablage. Offen ist nur, wie Versätze für Datei- und RFC-Übergabe aus den
  physischen Längen berechnet werden (Bytes oder Zeichen, Regel mit SAP-Doku zu klären).
- **O3 Domänen:** `DirSource` liefert keine Domänen, weil `ddic.rs` sie nicht getrennt ausgibt.
- **O4 Namensgleichheit:** Derselbe Name als Datenelement und Struktur. Der Katalog nimmt den Eintrag der Quelle, ohne Regel.
  Die Frage, ob DDIC-Namen über Objektarten hinweg eindeutig sind, ist nicht geklärt.
- **O5 Groß- und Kleinschreibung:** Namen werden in Kleinbuchstaben geführt, wie in `ddic.rs`.
- **O6 Leerraum bei NUM:** Die Entfernung von Leerraum am Rand (A5) stammt aus `abap-rt`. Ob SAP beim Zuweisen von `c` nach `n`
  so verfährt, ist nicht belegt.
- **O7 Verdrahtung:** Übersetzung, RFC (`rfc.rs`), Dateiadapter (`abap-rt/src/sql/`) und Laufzeit nutzen das Modul noch nicht.
  Die Doppelung mit `abap-rt` bleibt bis Stufe 3 bestehen.
- **O8 Stand der Feldlängen:** Die Bytes je Typ sind Annahmen (A1). Ein Abgleich mit der Doku des Datentyps steht aus.
