# FR-019: Konstanten übernehmen den deklarierten Typ (`CONSTANTS ... TYPE p ... VALUE '50.000'`)

Status: offen
Beispiel: cbam (neu, Berichtsbeispiel für den CBAM-Zertifikatsprozess)
Stelle im Beispiel: `cbam/prog.abap`, Konstanten `c_bagatell_t` und `c_quartal_prozent` (Kopf des Programms).
Workaround-Marker: `* WORKAROUND FR-019`

## Problem

Die Skizze des Nutzers deklariert zwei Konstanten gepackt mit Festkommawert:

```
CONSTANTS c_threshold_t TYPE ty_tco2 VALUE '50.000'.
CONSTANTS c_quarter_pct TYPE p DECIMALS 2 VALUE '0.50'.
```

abapc übernimmt den Wert als Zeichenliteral und ignoriert den deklarierten Typ. Die Konstante ist danach Text. Probe
(Fehlertexte, Zeilennummer aus der Probe):

```
CONSTANTS c TYPE p LENGTH 4 DECIMALS 2 VALUE '0.50'.
DATA x TYPE p LENGTH 4 DECIMALS 2.
x = c.                 -> Line 4: Text cannot be assigned to an integer field
IF x = '0.50'.         -> Line 5: Number cannot be compared (text only)

DATA x TYPE p LENGTH 15 DECIMALS 3.
x = '120.000'.         -> Line 5: Text cannot be assigned to an integer field
```

Die Meldung „integer field“ steht auch für gepackte Felder und ist irreführend. Außerdem meldet
`DATA x TYPE p DECIMALS 3.` den Fehler `Type 'p' is not supported yet` (die Form ohne `LENGTH` ist nicht umgesetzt).

Der Workaround im Beispiel: Konstanten als Ganzzahl (`CONSTANTS c_bagatell_t TYPE i VALUE 50.`). Der Quartalsanteil
wird als Prozent geführt (50 von 100). Der Wert bleibt fachlich gleich, der Typ ist aber nicht der der Skizze.

Auch ohne Konstante: Die Zuweisung `x = '120.000'` an ein gepacktes Feld ist abgelehnt. Das betrifft jede Eingabe aus Text.

## Echtes ABAP

Konstanten werden mit dem deklarierten Typ angelegt, der Literalwert wird in diesen Typ konvertiert. Ebenso wird ein
Zeichenliteral bei der Zuweisung an ein numerisches Feld konvertiert.
**Nicht belegt in dieser Sitzung:** Die Keyword-Dokumentation zu `CONSTANTS` und zur Konvertierung von Zeichen nach `p`
wurde nicht online gelesen (kein Zugriff in dieser Sitzung). Das ist eine Vermutung aus dem Standard. Vor einer Umsetzung
ist die Quelle nachzuholen.

## Vorschlag für abapc

- `CONSTANTS name TYPE <typ> VALUE '<literal>'` mit Konvertierung des Literals in `<typ>`, mindestens für `i`, `p` (mit
  `LENGTH` und `DECIMALS`) und `c`. Der Punkt ist der Dezimaltrenner (Projektfestlegung, `doc/sprache.md`).
- Die Zuweisung eines Zeichenliterals oder eines `c`-Feldes an ein `p`-Feld mit der gleichen Konvertierung.
- Abgrenzung: Keine Konstanten-Ausdrücke mit Rechnung, keine Konstanten mit Tabellen- oder Strukturtyp.

## Auswirkung

- Betroffen (grob): `abap-compiler/src/lower/stmt.rs` (Anweisung `CONSTANTS`, `parse_constant_expr` übernimmt nur das Literal),
  Typprüfung bei Zuweisung und Vergleich in `lower/`.
- Akzeptanzfälle, die dazukommen würden: `CONSTANTS` mit `TYPE p` und Festkommawert, Zuweisung an ein `p`-Feld und Vergleich,
  Fehlerfall für einen Wert, der nicht in den Typ passt.
- Das Beispiel `cbam` würde auf die Skizzen-Deklaration zurückgehen. Die Stellen sind mit `* WORKAROUND FR-019` markiert.
