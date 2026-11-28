# FR-011: Initialwert des Datumstyps `d` (DATS) wie in ABAP

Status: umgesetzt (2026-11-28). Offene Punkte siehe unten.
Beispiel: poc-crm (Feld `abschluss` der Tabelle `zchance`, Domäne `zd_datum`, jetzt DATS).

## Problem (vor der Umsetzung)
Ein Datumsfeld wurde wie ein Zeichenfeld mit 8 Stellen behandelt. Sein Anfangswert war Leerzeichen. In ABAP ist der
Anfangswert eines Datums `00000000`. Folgen waren: `IS INITIAL` auf frischem Datum war nur zufällig wahr, ein Datum
aus der Datenbank ohne Wert ergab Leerzeichen statt `00000000`.

## Echtes ABAP
- Initialwert `00000000` (ABAP-Schlüsselwortdokumentation, Eingebaute Typen). Belegt als Snippet, nicht am Volltext
  geprüft (Recherche 2026-11-28, kein Fetch-Werkzeug).
- `IS INITIAL` ist wahr, wenn das Feld den Initialwert seines Typs enthält. Für `d` also genau bei `00000000`
  (Definition belegt, Folgerung abgeleitet).
- `CLEAR` setzt auf den typabhängigen Initialwert, also `00000000` (belegt).
- Offset- und Längenzugriff `d+4(2)` ist erlaubt, das Ergebnis ist `n` (belegt, Snippet).
- Nicht belegt: Zuweisung von Zeichenwerten mit Leerzeichen, Zuweisung ungültiger Zeichenwerte, Zuweisung von
  Ganzzahlen (außer 0), Anzeige des Initialwerts, Anzeigeformat (in SAP benutzerabhängig).

## Umsetzung
- Compiler: neuer Typ `Ty::Date` und `Elem::Date` (`lower/ir.rs`), `DdicType::Date` für `DATS` (`ddic.rs`). `d` ist
  kein Zeichenfeld mehr. Speicher 8 Zeichen, Initialwert `00000000` bei Deklaration, Attribut, Strukturkomponente,
  Tabellenzeile (`codegen/layout.rs`, `codegen/decl.rs`).
- Zuweisung an `d`: `Dest::Date` schreibt wie an ein Zeichenfeld der Länge 8 und setzt danach die Regel für
  Leerzeichen (`abap_rt_date_normalize`). `CLEAR` setzt `00000000`.
- `IS INITIAL`: bei Variablen, Attributen und Strukturkomponenten über `abap_rt_is_initial_date`
  (`codegen/expr.rs`).
- `WRITE` eines Datums: `abap_rt_write_date`, immer 10 Zeichen. Auch ohne Konvertierungsroutine (`codegen/stmt.rs`).
- Konvertierungsroutine `DATUM` (FR-005-Mechanismus): In `SUPPORTED_CONVERSION_ROUTINES` eingetragen. Der CONVEXIT
  der Domäne wählt sie (Festlegung 6). Sie ruft dieselbe Funktion auf wie die Anzeige.
- Laufzeit (`abap-rt/src/date.rs`): Anzeige, Initialprüfung, Zuweisungsregel. Die Routine ist kein SAP-Standardname.
- SQL (`lower/sql.rs`, `abap-rt/src/sql/value.rs`): `d` ist `DATS` mit 8 Zeichen. Ein `DATS`-Wert aus der Datenbank,
  der Leerzeichen enthält, wird beim Lesen zu `00000000`.
- Dynpro (`dynpro/mod.rs`, `abap-rt/src/screen/`): Anzeigelänge fest 10 (`TT.MM.JJJJ`), Speicher 8 Zeichen. Die
  ABI bekommt die Länge 10 und prüft, dass sie 10 ist (`abi.rs`).
- poc-crm: Domäne `zd_datum` auf `DATS` mit `CONVEXIT` `DATUM` (`ddic/zd_datum.doma.xml`, Kopie in
  `tests/acceptance/m16_crm/ddic/`, identisch). Glue-Variable `zabschluss` ist `TYPE d` statt `c LENGTH 8`
  (Basistyp, damit fällt sie nicht unter FR-007). Die Beschriftung des Dynpro-Feldes ist `Abschluss TT.MM.JJJJ`.

## Festlegungen des Auftraggebers (2026-11-28, verbindlich)
1. `IS INITIAL` prüft auf den Initialwert des Typs: für `d` `00000000`. Kein Datum mit Leerzeichen.
2. Zuweisung eines Zeichenwerts mit Leerzeichen an `d` ergibt `00000000`. Leerer oder blanker Wert wird zum Initialwert.
3. Ausgabe und Dynpro: Ausgabelänge für `d` fest 10 (`TT.MM.JJJJ`). Dynpro-Felder bekommen eine explizite Länge.
4. Die Konvertierung erzeugt immer 10 Zeichen. Initialwert als 10 Leerzeichen, sonst `TT.MM.JJJJ`.
5. Datenbank: `d` ohne Wert wird als `00000000` geschrieben und gelesen. In poc-crm/db.sql (und der Kopie in
   `m16_crm`) ist `abschluss` für offene Chancen `00000000` statt `''`.
6. Konvertierungsroutine über die Domäne: `zd_datum` trägt CONVEXIT `DATUM`.

## Annahmen (nicht belegt, vom Compiler gesetzt)
- Eingabe im Dynpro: nur das Anzeigeformat `TT.MM.JJJJ` (zehn Zeichen) oder ein leeres Feld. Die Eingabe `20261120`
  wird abgewiesen (`Invalid date in field ...`). Die Festlegung 3 nennt nur die Ausgabe; diese Annahme folgt daraus,
  dass das Feld das Format anzeigt.
- Zuweisung eines Zeichenwerts ohne Leerzeichen, der kein gültiges Datum ist (z. B. `abcdefgh`): der Rohinhalt wird
  übernommen. Die Doku sagt nur, dass kein Laufzeitfehler entsteht.
- Ausgabe eines Werts ohne Ziffern (z. B. `abcdefgh`): unverändert, auf 10 Zeichen aufgefüllt.
- Zuweisung einer Ganzzahl an `d` ist ein Übersetzungsfehler (`Assignment of an integer to a date field is not
  supported yet`). Das Verhalten ist nur für den Wert 0 belegt.
- Das Anzeigeformat `TT.MM.JJJJ` ist eine Projektfestlegung. In SAP richtet es sich nach dem Benutzer.
- Die Routine `DATUM` ist ein Projektname. Ein SAP-Standard-CONVEXIT dieses Namens ist nicht bekannt.

## Erwartungsänderungen (mit Begründung je Zeile)
`tests/acceptance/m16_crm/expected_screen.txt` (je Bildschirmabzug):
- 15 Zeilen `Abschluss JJJJMMTT` → `Abschluss TT.MM.JJJJ`: Festlegung 3 (Anzeigeformat des Feldes). Die
  Beschriftung steht in `prog.dynp`.
- Zeile mit `20261120` → `20.11.2026`: Festlegung 3 und 4 (Ausgabe `TT.MM.JJJJ`). Die Eingabe im Akzeptanzskript
  `input.keys` ist entsprechend `20.11.2026` (Annahme oben).
- 3 Zeilen mit `20260201` → `01.02.2026`: Festlegung 3 und 4.
- Die Zeilen mit offenen Chancen (Abschluss leer) bleiben unverändert: `00000000` wird als 10 Leerzeichen angezeigt
  (Festlegung 4, Festlegung 5 für die Datenbank).
- `expected.txt` (Bericht) ist unverändert. Der Bericht gibt keine Datumsfelder aus.

## Testfälle
Neue Akzeptanzfälle (`tests/acceptance/m24_*`):
- `m24_date_initial_display`: `WRITE` eines frischen `d` gibt 10 Leerzeichen aus.
- `m24_date_is_initial`: `IS INITIAL` ist wahr für frisches `d`, nach Zuweisung von `20261120` nicht mehr.
- `m24_date_display_format`: `20261120` wird als `20.11.2026` ausgegeben, `d+4(2)` ergibt `11`.
- `m24_date_blank_assign`: Zuweisung von blankem Zeichenwert und von `2026 1120` ergibt `00000000` (Festlegung 2).
- `m24_date_struct_attr_table`: Datum in Struktur, Klassenattribut und Tabellenzeile ist initial.
- `m24_date_clear`: `CLEAR` setzt auf `00000000` zurück.
- `m24_date_ddic_convexit`: Element mit Domäne `DATS` und CONVEXIT `DATUM`: Ausgabe `20.11.2026`, danach 10 Leerzeichen.
- `m24_error_date_from_integer`: Übersetzungsfehler bei `d = 5.` (bewusst nicht umgesetzt, siehe Annahmen).
- Unit-Tests: `abap-rt/src/date.rs` (acht Tests), `abap-rt/src/screen/value.rs` (Datum-Tests),
  `abap-compiler/src/ddic.rs` (`dats_domain_is_a_date_with_datum_conversion`,
  `datum_is_a_supported_conversion_routine`).
- Headless-Lauf poc-crm: `m16_crm` (Bericht und alle Bildschirmabzüge) über den Akzeptanzlauf.

## Offen
- Eingabe im Dynpro in anderen Formaten (JJJJMMTT): nicht umgesetzt, Entscheidung nötig.
- Kalenderprüfung in poc-crm: die Validierung `lcl_validator` prüft nur die Ziffern. Die Dynpro-Eingabe prüft das
  Datum jetzt beim PAI. Die Texte `Abschlussdatum muss JJJJMMTT sein.` und `Abschlussdatum hat 8 Ziffern` sind durch
  das Format überholt. Sie sind im Programm noch vorhanden, aber nicht mehr erreichbar.
- `poc-crm/zu-pruefen.txt` beschreibt die Datumsprüfung noch im alten Stand (nur 8 Ziffern). Nicht geändert.
- `poc-crm/crm.sqlite` (lokal, nicht eingecheckt) enthält noch `''`. Beim Lesen wird das zu `00000000`. Neu
  erzeugen aus `db.sql` ist sinnvoll.
- `SUPPORTED_CONVERSION_ROUTINES` enthält `DATUM`. Die Eingabe-Konvertierung (FR-005 Stufe 2) ist weiter offen.
- Verhalten für ungültige Zeichenwerte in `d` (Rohinhalt) und für `WRITE` von Nicht-Ziffern: Annahme, keine SAP-Belege.
