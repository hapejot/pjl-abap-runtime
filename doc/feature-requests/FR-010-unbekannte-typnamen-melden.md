# FR-010: Unbekannte Typnamen als Übersetzungsfehler melden

Status: umgesetzt (Übersetzungsfehler für unbekannte Typnamen; Einschränkungen siehe unten)
Beispiel: keines direkt. Festgestellt mit zwei Proben am 2026-11-28 (siehe unten).
Stelle im Compiler: `abap-compiler/src/lower/decl.rs` (`ty_of`, `elem_of`, `elem_named`, `is_builtin_type_name`,
`is_unsupported_abap_type`, `is_system_type_owner`), `abap-compiler/src/lower/mod.rs` (`preload_ddic`, unverändert).

## Problem
Unbekannte Typnamen werden nicht als Fehler gemeldet. Zwei Proben:

1. `DATA x TYPE zfoo.` (kein DDIC-Objekt dieses Namens): übersetzt ohne Meldung, das Programm läuft.
2. `DATA x TYPE zcl_nix=>ty_foo.` (globale Klasse nicht vorhanden): übersetzt ohne Meldung, das Programm läuft.

Im zweiten Fall wird der Name als externer Typ übernommen (`ty_of`, Zeilen 883 bis 888). Der Typ ist dann nicht
prüfbar, und Fehler zeigen sich erst spät oder gar nicht. Das ist ein stiller Fehler im Sinne von B-1.

## Echtes ABAP
Ein unbekannter Typname ist ein Syntaxfehler zur Prüfzeit. Belegt durch die ABAP-Schlüsselwortdokumentation
(Stichwort „Syntax check“, „Type checking“). Die Fundstelle ist noch nicht im Repo festgehalten.

## Vorschlag für abapc
- Unbekannte Typnamen, einfach und qualifiziert, sind ein Übersetzungsfehler mit Zeilenangabe und Name.
- Ausnahme sind die bekannten Systemtypen, die schon im Fallback stehen (z. B. `any`, `clike`, `xstring`).
- Bis FR-007 und FR-008 umgesetzt sind, betrifft das alle Verweise auf DDIC- und Klassenobjekte, die der
  Compiler noch nicht liest. Diese Fälle werden dann als Fehler gemeldet, statt still zu laufen.

## Auswirkung
- `lower/decl.rs` (`ty_of`, Fallback), kleiner Eingriff, aber Auswirkung auf bestehende Akzeptanzfälle: Die Fälle,
  die einen externen Typ erwarten, müssen geprüft werden.
- Akzeptanzfälle: zwei Fehlerfälle (`expected_error.txt`) für einfache und qualifizierte unbekannte Typnamen.

## Umsetzung (2026-11-28)

Meldungen (englisch, mit Zeile):
- Einfacher Name ohne Definition: `Unknown type 'zfoo'`
- Qualifiziert ohne Definition (`=>` und `~`): `Type 'zcl_nix=>ty_foo' is not defined`
- `REF TO <name>` ohne Definition: `Class 'zcl_nix' not defined` (bestehende Meldung)
- Gilt für `TYPE`, für Elementtypen von Tabellen (`TABLE OF ...`), `TYPE LINE OF` und `TYPE RANGE OF`.

Bekannt bleiben: Typen, Klassen und Interfaces aus der Quelle und den Includes; Datenelemente und Strukturen aus
`--ddic` (und aus dem DDIC im ZIP, das `load_ddic` liest).

Nicht gemeldet, bleibt extern wie bisher:
- Systemfelder `sy-...` (feste Typen für die bekannten, sonst extern).
- Builtins und Generika: `i`, `int1`, `int2`, `int4`, `int8`, `p`, `f`, `string`, `c`, `n`, `d`, `t`, `x`,
  `abap_bool`, `any`, `clike`, `csequence`, `data`, `xstring`, `symsgid`, `symsgno`, `symsgv`, `scx_attrname`.
- Elementartypen, die abapc nicht als eigene Typen führt: `b`, `s`, `sstring`, `decfloat16`, `decfloat34`, `utclong`,
  `timestamp`, `timestampl`, `accp`, `numeric`, `simple`. Festlegung: Die Liste ist aus der ABAP-Typübersicht
  abgeleitet, nicht im Volltext geprüft. Sie bleiben extern, damit nichts Bestehendes bricht. Ein Fehler wäre
  ehrlicher, aber das ist eine eigene Entscheidung.
- Systemklassen und -interfaces des SAP-Standards mit den Präfixen `cl_`, `if_`, `cx_`, `trwbo_`. Der Compiler liest
  sie nicht, sie werden nicht auf Existenz geprüft.

Entfernt aus der Ausnahmeliste für `REF TO`: die Präfixe `zif_`, `zcl_`, `zcx_`, `/` und `ty_` sowie `devclass`.
Kundenobjekte müssen bekannt sein.

Bestehende Erwartungen, die sich geändert haben (Festlegung: Die Erwartung war an einen Typ geknüpft, der nicht
im Programm definiert ist):
- Unit-Test `records_external_interface_reference` (`lower/mod.rs`) wurde zu `rejects_unknown_interface_reference`:
  `REF TO zif_external_log` ohne Definition ist jetzt ein Fehler.
- Unit-Test `resolves_like_qualified_class_attribute_and_external_ddic` wurde zu
  `resolves_like_qualified_class_attribute_of_known_type`: `progname` (SAP-DDIC, nicht im Export) wird im Test als
  `TYPES` definiert. Die LIKE-Auflösung bleibt Prüfgegenstand.
- Analyzer-Test `parameter_declared_in_source_is_a_compiler_gap` (`abap-compiler/tests/analyze_tests.rs`): Der
  Typname `zif_x` war undefiniert und verdeckte die Lücke bei `ri_x`. Die Eingabe nutzt jetzt `if_x`
  (SAP-Systemtyp). Die Erwartung ist unverändert.
- Keine Acceptance-Erwartung musste geändert werden. Alle bestehenden Fälle bestehen.

Testfälle:
- Unit-Tests in `abap-compiler/src/lower/mod.rs`: `rejects_unknown_interface_reference`,
  `rejects_unknown_simple_type_with_line_and_name`, `rejects_unknown_qualified_type`,
  `rejects_unknown_element_type_of_table`, `rejects_unknown_line_of_source`,
  `accepts_type_declared_in_source_and_class_type`, `accepts_builtins_system_fields_and_sap_system_types`.
- Akzeptanz: `m22_error_unknown_type` (`Unknown type 'zfoo'`), `m22_error_unknown_qualified_type`
  (`Type 'zcl_nix=>ty_foo' is not defined`), `m22_error_unknown_ref_to` (`Class 'zcl_nix' not defined`).

Einschränkungen:
- Lokale Typen und Klassen müssen vor ihrer Verwendung im Quelltext stehen. Ein `zcl=>typ` vor der
  Klassendefinition ist ein Fehler (Probe: `Type 'zcl_later=>ty_n' is not defined`). Festlegung: entspricht dem
  Deklarationsprinzip für lokale Typen in ABAP. Nicht im Volltext belegt; mit `DEFERRED` ist es in ABAP anders.
- Namen aus anderen Objekten des ZIP (eigene CLAS und PROG im Paket, keine Includes) kennt der Compiler nicht. Ein
  Verweis darauf ist jetzt ein Fehler, bis FR-008 umgesetzt ist (wie im Vorschlag beschrieben).
- Aus `--ddic` werden nur Datenelemente und Strukturen geladen (FR-007). Tabellentypen und Ranges auf nicht
  geladene DDIC-Objekte sind jetzt Fehler.
- `LIKE` ist nicht Teil dieser Änderung. Ein unbekannter `LIKE`-Name wird wie bisher behandelt, einschließlich des
  Sonderfalls „Attribut der externen Oberklasse“.
- Die Analyse (`abapc analyze`) meldet für Programme mit unbekannten Typnamen jetzt diese Fehler. Auswertungen
  über echte Pakete können dadurch mehr Namen zeigen.
