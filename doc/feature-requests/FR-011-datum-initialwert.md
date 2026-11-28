# FR-011: Initialwert des Datumstyps `d` (DATS) wie in ABAP

Status: offen
Beispiel: poc-crm (Feld `abschluss` der Tabelle `zchance`, Domäne `zd_datum`). Die DDIC-Datei ist noch `CHAR 8`.
Stelle im Compiler: `abap-compiler/src/ddic.rs` (`base_type`: `DATS` wird heute `Char(8)`),
`abap-compiler/src/lower/decl.rs` (`d` wird `Elem::Char(8)`, Zeile 1152), `abap-compiler/src/codegen/emit.rs`
(Initialisierung mit Leerzeichen, Zeile 85), `abap-compiler/src/lower/screen.rs` (Dynpro `d` als `FieldType::Date`).

## Problem
Ein Datumsfeld wird wie ein Zeichenfeld mit 8 Stellen behandelt. Sein Anfangswert ist deshalb Leerzeichen
(`'        '`). In ABAP ist der Anfangswert eines Datums `00000000`. Folgen:

- Eine Variable `DATA d TYPE d.` enthält nach der Deklaration `        `, nicht `00000000`.
- `IS INITIAL` auf ein Datum ist heute wahr für Leerzeichen. Das stimmt mit ABAP nur zufällig überein.
- Ein Datum aus der Datenbank ohne Wert wird in ABAP zu `00000000`, hier zu Leerzeichen. Die Prüfung
  „Datum fehlt“ im Beispiel (`IS INITIAL`) würde sonst auf den Datenbankwert `00000000` nicht ansprechen.

## Echtes ABAP
Variablen werden bei der Deklaration mit dem typspezifischen Anfangswert gefüllt. Für `d` ist das `00000000`,
für `t` ist es `000000`, für Ganzzahlen `0`, für Zeichen Leerzeichen. Das gilt ebenso für Attribute, für
Komponenten von Strukturen und für Zeilen, die mit `INITIAL LINE` erzeugt werden. `CLEAR` setzt nur auf den
Anfangswert zurück und ist nicht nötig, um ihn zu erhalten. Belegt durch die ABAP-Schlüsselwortdokumentation
(Stichworte „Initial values“, „Data type d“, „CLEAR“). Die Fundstelle ist noch nicht im Repo festgehalten.

## Vorschlag für abapc
- `DATS` und `d` erhalten einen eigenen Typ im Compiler mit Anfangswert `00000000`, statt `Char(8)`.
- Der Anfangswert gilt bei der Deklaration für Variablen, Attribute, Strukturkomponenten, Tabellenzeilen
  (`INITIAL LINE`) und Parameter ohne Vorgabe. `CLEAR` setzt auf denselben Wert zurück.
- `IS INITIAL` vergleicht mit `00000000`.
- Datenbank (Festlegung des Nutzers, 2026-11-28): Die Datenbank bekommt den Wert der Variablen 1:1. Ein initiales
  `d` wird als acht Nullen geschrieben, und so wird es auch gelesen. Keine Sonderabbildung für leere Werte.
- Anzeige (Festlegung des Nutzers): Bei der Ausgabe (WRITE, Dynpro) setzt eine Konvertierungsroutine den Wert
  um. Der Initialwert `00000000` wird als Leerzeichen angezeigt. Andere Werte werden im Format `TT.MM.JJJJ`
  ausgegeben, also `20.11.2026` für `20261120`. Die Routine ist eine Konvertierungsroutine wie bei FR-005
  (`ALPHA`) und nutzt denselben Mechanismus.
- Sprachneutralität: Der Kern des Compilers bleibt ohne Sprachabhängigkeiten (`CLAUDE.md`). Eine sprach- oder
  locale-abhängige Ausgabe ist später über Konvertierungsroutinen denkbar, wird aber nicht in diesem FR umgesetzt.
  Das Format `TT.MM.JJJJ` ist fest.
- Abhängigkeit: Die DDIC-Domäne `zd_datum` wird dafür von `CHAR` auf `DATS` umgestellt (eine Datei). Das
  muss mit dieser FR gemeinsam erfolgen, sonst verhält sich das Datum vorher wie vorher.

## Auswirkung
- `ddic.rs` (`DATS` → neuer Typ), `lower/decl.rs` (`d`), `codegen/emit.rs` und `codegen/data.rs`
  (Initialisierung), `codegen/stmt.rs` (`IS INITIAL`), `lower/sql.rs` und `abap-rt/src/sql/` (Datenbankabbildung),
  `lower/screen.rs` und `abap-rt/src/screen/` (Anzeige).
- Beispiel `poc-crm`: `db.sql` enthält für offene Chancen `abschluss = ''`. Nach der Umstellung entsteht
  `00000000` oder die festgelegte Abbildung. `expected_screen.txt` ändert sich in den Zeilen mit offenen Chancen.
  Die Erwartung wird dann mit dem Nutzer abgestimmt, nicht stillschweigend angepasst.
- Akzeptanzfälle: Deklaration `d` ohne Wert ergibt `00000000` (Ausgabe); `IS INITIAL` auf frischem Datum ist wahr;
  Datum in Struktur, Attribut und Tabellenzeile initial; `CLEAR` setzt auf `00000000` zurück; Datenbankzeile ohne
  Datum.

## Offen
- Die Konvertierungsroutine für `DATS` ist Teil von FR-005. Abhängigkeit: FR-011 Anzeige setzt FR-005 voraus.
- Beispiel `poc-crm`: Die Datenbank bekommt für offene Chancen dann `00000000` statt `''`. `db.sql` und
  `expected_screen.txt` ändern sich. Das wird mit dem Nutzer abgestimmt, nicht stillschweigend angepasst.
- Erwartungen für die genannten Akzeptanzfälle: sind aus dem ABAP-Standard zu belegen, nicht aus der aktuellen Ausgabe.
