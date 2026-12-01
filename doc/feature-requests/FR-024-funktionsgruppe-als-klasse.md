# FR-024: Funktionsgruppe wie eine Klasse mit statischen Methoden (TOP-Daten für alle Bausteine)

Status: umgesetzt (Stufe 1, 2026-12-01). Stand, Abweichungen und Akzeptanzfälle stehen unten und in `doc/sprache.md`, Abschnitt 5n.
Beispiel: keines direkt. Schließt die Abweichung 7 aus FR-021 („TOP-Daten der Gruppe werden nicht geladen“).
Stelle im Beispiel: keine.
Voraussetzung: FR-021 (umgesetzt, Stufe 1).

## Problem

Eine Funktionsgruppe (FUGR) hat gruppenweite Daten im TOP-Include (`LZ<gruppe>TOP`). Alle Bausteine der
Gruppe sehen diese Daten. In abapc werden die Bausteine wie FORMs übersetzt und sehen nur die Programmdaten.
Damit fehlt der Gruppenkontext, und die Bausteine einer Gruppe lassen sich nicht sauber zusammenfassen.

## Echtes ABAP

- Eine Funktionsgruppe hat ein TOP-Include mit globalen Daten. Diese sind in allen Bausteinen der Gruppe sichtbar
  und bleiben über Aufrufe hinweg erhalten, solange das Hauptprogramm läuft.
- Bausteine sind über ihren Namen systemweit eindeutig.
- Die Doku nennt die Gruppe als Container für Bausteine. Die genaue Sichtbarkeit (TOP-Daten, Include-Reihenfolge)
  stützt sich auf die Keyword-Doku zu `FUNCTION-POOL` und die Funktionsgruppen-Doku (abapdocu_752). Nicht am System geprüft.

## Vorschlag für abapc

Eine Funktionsgruppe wird intern wie eine Klasse mit statischen Methoden übersetzt:

| ABAP | Entspricht in abapc |
|---|---|
| Funktionsgruppe (FUGR) | Klasse ohne Instanzen |
| TOP-Include (gruppenweite Daten) | statische Attribute (`CLASS-DATA`), wie `klasse=>attr` |
| Baustein | statische Methode der Gruppe |
| `CALL FUNCTION 'NAME'` | statischer Aufruf der Methode der Gruppe |

Festlegungen (vom Nutzer bestätigt, 2026-12-01):
1. **TOP-Daten sind für alle Bausteine der Gruppe sichtbar**, wie in ABAP.
2. Die statischen Attribute der Gruppe leben für die gesamte Programmlaufzeit.

Weitere Festlegungen (Vorschlag):
3. Bausteinnamen sind systemweit eindeutig. Die Auflösung bleibt global wie in FR-021. Doppelte Namen über
   Gruppen hinweg sind ein Übersetzungsfehler.
4. Die Zugehörigkeit eines Bausteins zur Gruppe steht in der Quelle (`FUNCTION-POOL`, `*.fugr.*` im Export).
   Ein Baustein ohne Gruppe ist ein Übersetzungsfehler.
5. Im Baustein sind Zugriffe auf statische Attribute der eigenen Gruppe unqualifiziert erlaubt, wie im eigenen
   Klassenrumpf. Fremde Gruppen werden qualifiziert angesprochen (`zfg=>attr`) oder gar nicht, Vorschlag: nicht.

## Abgrenzung

- Keine Instanzen von Gruppen. Keine Vererbung.
- Kein `CALL FUNCTION` mit Gruppenname als Präfix (ABAP kennt das nicht).
- Kein eigener Gruppen-Initialisierungs-Baustein. Initialwerte kommen aus der Deklaration im TOP-Include.

## Stufen

- **Stufe 1:** TOP-Include lesen (Deklarationen, `DATA`, `CONSTANTS`, `TYPES`), statische Attribute der Gruppe,
  unqualifizierter Zugriff aus den Bausteinen der Gruppe. Gruppenzuordnung aus dem Export.
- **Stufe 2:** Zugriff auf statische Attribute anderer Gruppen, qualifiziert. Vorschlag: nur wenn benötigt.

## Auswirkung

- `abap-compiler/src/project.rs` (Gruppen laden, TOP-Include mitnehmen), `lower/function.rs` (Gruppenzuordnung),
  `lower/mod.rs` (statische Attribute der Gruppe), `codegen/function.rs` (Rumpf mit Gruppenkontext).
- `abap-compiler/src/inspect/` (abapGit-Objekte FUGR): prüfen, ob die TOP-Datei dort schon erkannt wird.
- `doc/sprache.md`, neuer Abschnitt, und Abschnitt 5m (Abweichung 7 aufheben).
- FR-021, Stand der Umsetzung: Abweichung 7 als behoben markieren.
- Akzeptanzfälle (Präfix `m43_`, Zahl vorläufig): `m43_fugr_top_shared` (Daten aus dem TOP-Include in zwei
  Bausteinen, Wert bleibt zwischen Aufrufen erhalten), `m43_fugr_top_initial` (Initialwert aus der Deklaration),
  `m43_error_duplicate_function_name` (Übersetzungsfehler), `m43_error_function_without_group` (Übersetzungsfehler).
- Unit-Tests für die Gruppenzuordnung.

## Offene Punkte

- Reihenfolge der Includes (TOP vor den Bausteinen, auch im ZIP-Export mit anderer Dateireihenfolge).
- Ob der Gruppenname in der Ausgabe oder in Fehlermeldungen vorkommt (Projektfestlegung). Umgesetzt: Er kommt in der
  Übersetzungsmeldung zu doppelten Bausteinnamen vor. Laufzeitmeldungen nennen ihn nicht.
- Reihenfolge der Includes: umgesetzt, das TOP-Include wird vor den Bausteinköpfen übersetzt, unabhängig von der
  Dateireihenfolge im Export.

## Stand der Umsetzung (Stufe 1)

Umgesetzt: TOP-Include (`DATA`, `TYPES`, `CONSTANTS`) als statische Attribute der Gruppe, intern als Klasse
`fugr:<gruppe>` ohne Methoden. Unqualifizierter Zugriff aus allen Bausteinen der Gruppe. Initialwerte aus dem Typ.
Zuordnung aus dem abapGit-Objekt und dem `FUNCTION-POOL`. Doppelte Bausteinnamen über Gruppen hinweg und Bausteine
ohne Gruppe sind Übersetzungsfehler.

Code: `abap-compiler/src/project.rs` (`load_function_groups`, `load_function_groups_dir`, `collect_function_groups`),
`abap-compiler/src/inspect/abap/parser.rs` (`FunctionGroup`), `abap-compiler/src/lower/function.rs`
(`define_function_group`), `abap-compiler/src/lower/mod.rs` (`parse_l2_program`), `abap-compiler/src/codegen/routines.rs`,
`codegen/function.rs`, `codegen/expr.rs`.

Abweichungen (Einzelheiten in `doc/sprache.md`, Abschnitt 5n):

- Festlegung 3 (Doppelname): die Meldung nennt beide Gruppen.
- Festlegung 4: die Gruppe kommt aus dem Dateinamen. Ein `FUNCTION-POOL` in derselben Gruppe muss sie bestätigen,
  sonst bricht das Laden mit einer Fehlermeldung ab.
- Festlegung 5: eigene Gruppe unqualifiziert. Fremde Gruppen sind nicht ansprechbar (Stufe 2).
- Das Hauptprogramm sieht die Attribute der Gruppe nicht (Fehler `Field '...' is not declared`). Typen und Konstanten
  des Hauptprogramms bleiben in den Bausteinen sichtbar; das ist die Abweichung aus FR-021.
- Im TOP-Include sind `VALUE` bei `DATA`, `DATA BEGIN OF` und andere Anweisungen Übersetzungsfehler. Der Startwert ist
  der Initialwert des Typs.
- Die Akzeptanzfälle `m40_*` lagen mit `FUNCTION` im Hauptprogramm. Nach der Festlegung „Baustein ohne Gruppe“ liegen
  die Bausteine jetzt in `src/` (Funktionsgruppe `zfg`), die Erwartungswerte sind unverändert.

Akzeptanzfälle: `m43_fugr_top_shared`, `m43_fugr_top_initial`, `m43_error_duplicate_function_name`,
`m43_error_function_without_group`, `m43_error_top_not_visible_in_program`. Unit-Tests: `lower/function.rs` (Gruppe,
TOP-Include, `VALUE`, `FORM`, Doppelname), `project.rs` (Modul `function_group_tests`). Der ZIP-Pfad wurde von Hand mit
einem selbst gebauten Export geprüft, nicht im Repo.

Offen: Stufe 2 (Zugriff auf Attribute fremder Gruppen, qualifiziert). Vorschlag: nur wenn benötigt.
