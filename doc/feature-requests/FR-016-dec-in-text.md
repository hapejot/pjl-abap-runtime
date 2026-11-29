# FR-016: Gepackte Zahlen (DEC, `p`) in Zeichenketten umwandeln (Template, WRITE TO, Zuweisung)

Status: offen
Beispiel: poc-finance
Stelle im Beispiel: `poc-finance/prog.abap`, Methoden `kontoauszug` und `bilanz` (Klasse `lcl_report`), Workaround-Marker: `* WORKAROUND FR-016`

## Problem

Der Kontoauszug und die Gesamtbilanz geben Beträge (`ze_betrag`, DDIC `DEC`) als Teil einer Zeile aus. Die naheliegende
Form ist ein String-Template: `|{ ls_buchung-betrag }|`. abapc lehnt das ab:

```
abapc: Line 6: Number cannot be compared (text only)
```

Die Meldung ist irreführend, denn es geht um die Umwandlung, nicht um einen Vergleich. Zwei Alternativen sind ebenfalls nicht
brauchbar:

- `WRITE lv_p TO lv_c.` wird übersetzt, bricht aber zur Laufzeit ab: `abapc runtime: external function module 'write_to' not implemented`,
  Exit 78 (siehe B-11 in `doc/feature-requests/README.md`).
- `lv_c = lv_p.` lehnt der Compiler ab: `Number cannot be assigned to a character field (not supported yet)`.

Der Workaround ist, die Zeile als `WRITE: / text, betrag, ...` (WRITE-Kette) auszugeben. Das reicht für eine Berichtszeile.
Es reicht nicht, wenn die Zeile als Text weiterverarbeitet werden muss (Meldung, Dynpro-Text, Schlüssel).

## Echtes ABAP

Die Belege sind Spiegelseiten der ABAP-Keyword-Dokumentation (Release 7.54, `eduardocopat.github.io/abap-docs`), nicht die
SAP-Originalseite. Am SAP-System ist das nicht geprüft.

- String-Templates mit eingebetteter Zahl: `abenstring_templates` (Spiegelseite, Stichwort „String templates“) und das Beispiel
  `abenstring_template_number_abexa`: `DATA number TYPE p DECIMALS 2 ...` und `|{ number COUNTRY = land }|`.
  Quelle: https://eduardocopat.github.io/abap-docs/7.54/abenstring_template_number_abexa/
- WRITE TO: „The statement WRITE TO prepares the content of a source ... as a character string and assigns the formatted content
  to the character-like data object destination.“ Quelle: https://eduardocopat.github.io/abap-docs/7.54/abapwrite_to/
- Zuweisung `p` nach `c`: „The value of the packed number is formatted in commercial notation and passed to the target field,
  flush left.“ Vorzeichen: „-“ hinten bei negativen Werten, Leerzeichen bei positiven. Quelle:
  https://eduardocopat.github.io/abap-docs/7.54/abenconversion_type_p/

Nicht belegt (Vermutung): Die Ausgabe des Templates für `p` mit Dezimalstellen (Tausendertrenner, Vorzeichenstelle, Breite) im
echten System. Das hängt vom Benutzerformat ab. Sie ist im Beispiel nicht festgelegt, siehe `poc-finance/zu-pruefen.txt`.

## Vorschlag für abapc

Eine Umwandlung gepackter Zahlen in Text, in der Reihenfolge der Stufen:

1. Stufe 1: Template-Ausdruck `|{ x }|` mit einem `p`- oder DEC-Feld, ohne Format-Optionen. Ausgabe wie `WRITE` (Dezimalpunkt
   fest, Negativ mit nachgestelltem `-`), damit die Projektfestlegung (`doc/sprache.md`, Abschnitt 7) gilt.
2. Stufe 2: `WRITE x TO c.` ohne Format-Optionen, mit demselben Ergebnis wie Stufe 1.
3. Stufe 3: Zuweisung `c = p` nach der Regel „commercial notation, flush left“.

Abgrenzung: Länderformate (`COUNTRY`), Format-Optionen (`ALPHA`, `DECIMALS` im Template) und Tausendertrenner gehören nicht dazu.
Die Umwandlung in die andere Richtung (Text nach `p`, z. B. `'1250.50'`) ist eine eigene Lücke und hier nicht gemeint.

## Auswirkung

- `abap-compiler/src/lower/` (Template-Ausdrücke mit numerischen Typen, bisher nur `i`, `c`, `string`, Datum),
  `abap-compiler/src/codegen/` (Umwandlung `p` nach Text), `abap-rt/src/` (Funktion für die Ausgabe in einen Zeichenwert).
- Akzeptanzfälle, die dazukommen würden: Template mit `p`, `WRITE TO` mit `p`, Zuweisung `p` nach `c` (je eine Ausgabe, eine
  Fehlerfälle für unbekannte Format-Optionen).
- Der Workaround in `poc-finance` (WRITE-Ketten) würde danach durch Templates ersetzt.
