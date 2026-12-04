# FR-014: Bytetypen RAW, RAWSTRING, XSTRING

Status: Stufe 1 umgesetzt (Programm: `x LENGTH n`, `xstring`, Literal `X'…'`, Zuweisung, Vergleich, `IS INITIAL`,
`CLEAR`, `WRITE` als Hex, `xstrlen( )`). Stufe 2: DDIC-Typ `RAW n` als Datenelement umgesetzt (Beleg: GUID_16 auf h20,
`DATATYPE RAW`, `LENG` in Bytes). Festlegungen in `doc/sprache.md`, Abschnitt 5z-2. Offen: DDIC-Typen `RAWSTRING` und
`XSTRING` (auf h20 nicht belegt), RAW als Remote-Parameter (FR-023), Konvertierung Zeichen ↔ Bytes, Datenbankabbildung.
Belege: `m61_*`, `m61d_ddic_raw`.
Beispiel: keines direkt. Aus FR-007 (abgewiesene Typen).
Stelle im Compiler: `abap-compiler/src/lower/ir.rs` (kein Bytetyp), `abap-compiler/src/ddic.rs` (Abweisung),
`abap-compiler/src/codegen/layout.rs`, `abap-rt/src/` (Zeichenketten), `abap-compiler/src/lower/sql.rs` (DB-Abbildung).

## Problem
DDIC-Typen `RAW` (feste Länge, Bytes), `RAWSTRING` und `XSTRING` (variable Länge, Bytes) sind abgewiesen. Der Codegen
hat nur Zeichenfelder und `STRG`. Byte-Darstellung und Initialwert sind nicht abgebildet.

## Echtes ABAP
`x` ist ein Bytefeld fester Länge, `xstring` ein Bytestring variabler Länge. Der Initialwert von `x` ist `X'00'` je Byte.
Ausgabe erfolgt hexadezimal. Belegt durch die ABAP-Schlüsselwortdokumentation (Stichworte „Byte-like types“,
„Hexadecimal literals“). Die Fundstelle ist noch nicht im Repo festgehalten. Der Initialwert `X'00'` ist eine Vermutung
aus dem FR-007-Agentenbericht, nicht belegt. Die genaue Ausgabe-Darstellung und die Konvertierung von und nach Zeichen
sind nicht belegt.

## Vorschlag für abapc
- Typ `x` mit fester Länge in Bytes, Typ `xstring` als Handle auf Bytes (wie `STRG`).
- Zuweisung zwischen Bytetypen. Konvertierung von und nach Zeichen nur nach belegten Regeln (zunächst abweisen).
- Hexdarstellung bei `WRITE` nach Belegung.
- Datenbank: Abbildung von `RAW` und `RAWSTRING` in SQLite ist festzulegen (Blob oder Hex-Text).

## Offen
- Initialwert von `x` und `xstring`.
- Ausgabeformat bei `WRITE`.
- Konvertierung zwischen Bytes und Zeichen.
- Datenbankabbildung.

## Auswirkung
- `lower/ir.rs`, `lower/decl.rs`, `ddic.rs`, `codegen/layout.rs`, `abap-rt`, `lower/sql.rs`, `abap-rt/src/sql/`.
- Akzeptanzfälle (Präfix m28_): Länge und Initialwert, Zuweisung, Ausgabe nach Belegung, Datenbankzeile.
