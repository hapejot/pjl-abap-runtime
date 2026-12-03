# fugrgen

Erzeugt aus einer kurzen Beschreibung einer Funktionsgruppe die abapGit-Dateien für die Gruppe (`FUGR`) und ihre
Bausteine. Entwicklungswerkzeug, kein Teil der Laufzeit. Keine Abhängigkeiten, die XML-Ausgabe wird von Hand
geschrieben (wie bei `ddicgen`).

## Aufruf

    cargo run -p fugrgen -- gruppe.fgdef --out <Ordner> [--force]

| Option | Bedeutung |
|---|---|
| `<EINGABE>` | Gruppenbeschreibung (Textdatei, siehe unten) |
| `--out <ORDNER>` | Zielordner für die Dateien. Standard: `fugr` |
| `--force` | Vorhandene Dateien überschreiben. **Achtung:** Dabei gehen die Rümpfe der Bausteine verloren, die der Entwickler gefüllt hat. Ohne Option bricht das Tool ab, bevor es etwas schreibt |

Meldungen sind englisch. Ein Fehler in der Eingabe nennt die Zeile. Bei einem Fehler wird nichts geschrieben.

## Eingabeformat

- `#` leitet einen Kommentar ein. Leerzeilen sind erlaubt. Schlüsselwörter und Namen sind groß- und kleinschreibungsunabhängig.
- `GROUP <name>` beginnt eine Gruppe. Mehrere Gruppen dürfen in einer Datei stehen.
- `TEXT <text>` setzt den Gruppenkurztext (AREAT). Der Text ist der Rest der Zeile. Nur einmal je Gruppe, vor dem ersten Baustein.
- `TOP` beginnt den Kopf-Abschnitt. Alle folgenden Zeilen bis zur nächsten `GROUP`- oder `FUNCTION`-Zeile sind ABAP-Text
  und gehen **unverändert** in `<g>.fugr.l<g>top.abap`. Dort ist `#` kein Kommentar (ABAP nutzt `#` etwa in `VALUE #( )`).
- `FUNCTION <name>` beginnt einen Baustein. Vor dem Baustein ist `TOP` möglich, danach nicht mehr.
- `IMPORTING [VALUE] <name> TYPE <DDIC-Typ> [REFERENCE] [OPTIONAL]`
- `EXPORTING [VALUE] <name> TYPE <DDIC-Typ> [REFERENCE]`
- `CHANGING [VALUE] <name> TYPE <DDIC-Typ> [REFERENCE]`
- `EXCEPTIONS <name> [<name> ...]`. Mehrere Zeilen sind erlaubt.

Die Reihenfolge der Parameter in der Eingabe ist frei. Die XML-Ausgabe schreibt sie in fester Reihenfolge.

**`VALUE`** steht direkt nach der Richtung, vor dem Namen: `IMPORTING VALUE IV_A TYPE I`. Ohne `VALUE` schreibt der
Kommentarblock `REFERENCE(<name>)`, mit `VALUE` schreibt er `VALUE(<name>)` (FR-028, Stufe 2). Die Übergabe folgt
dem Kommentarblock: `VALUE` heißt Kopie, `REFERENCE` heißt Referenz. Ein Parameter namens `VALUE` bleibt möglich
(`IMPORTING VALUE TYPE I`), weil `VALUE` nur als Schlüsselwort gilt, wenn `<name> TYPE` danach folgt.

### Regeln

- Namen: A-Z, 0-9, `_`, Buchstabe am Anfang. Gruppenname höchstens 26 Zeichen, Bausteine, Parameter, Ausnahmen und Typen höchstens 30.
- `VALUE` und `REFERENCE` zusammen an einem Parameter sind ein Fehler. Der Kommentarblock nennt je Parameter nur eine der
  beiden Angaben.
- Schnittstellen kennen nur **DDIC-Typnamen** (z. B. `I`, `STRING`, `CHAR10`, `ZKUNDE`). `TYPE C LENGTH 10` ist ein Fehler, `LENGTH` wird abgelehnt.
- `OPTIONAL` gibt es nur bei `IMPORTING`.
- Bausteine stehen nur innerhalb einer Gruppe. Doppelte Bausteinnamen sind ein Fehler, auch über Gruppen hinweg.
- Ein Baustein darf nicht so heißen wie ein Include der eigenen Gruppe (`SAPL<g>`, `L<g>TOP`).
- Eine Gruppe ohne Bausteine ist nur mit `TOP`-Abschnitt gültig (siehe Annahmen).
- Die Reihenfolge der Bausteine im Ergebnis ist die Eingabereihenfolge.

### Beispiel

    # Beispiel: Funktionsgruppe ZFG mit zwei Bausteinen
    GROUP ZFG
      TEXT Versandhilfen
      TOP
        DATA gv_count TYPE I.
    FUNCTION ZF_ADD
      IMPORTING IV_A TYPE I
      IMPORTING IV_B TYPE I OPTIONAL
      EXPORTING EV_SUM TYPE I
      CHANGING CV_X TYPE I
      EXCEPTIONS NOT_FOUND
    FUNCTION ZF_INC
      CHANGING CV_N TYPE I

## Ausgabe

Je Gruppe `<g>` (klein geschrieben):

| Datei | Inhalt |
|---|---|
| `<g>.fugr.xml` | Gruppe: `AREAT` (nur wenn `TEXT` angegeben), `INCLUDES`, `FUNCTIONS` (nur mit Bausteinen) |
| `<g>.fugr.sapl<g>.abap` | `INCLUDE L<G>TOP.` und `INCLUDE L<G>UXX.` (Name: `SAPL` plus Gruppenname, klein, z. B. `zfg.fugr.saplzfg.abap`) |
| `<g>.fugr.l<g>top.abap` | `FUNCTION-POOL <G>.` und danach der TOP-Text |
| `<g>.fugr.<fm>.abap` | je Baustein `FUNCTION <FM> .`, der Kommentarblock der Schnittstelle, eine Leerzeile und `ENDFUNCTION.` |

Die Schnittstelle eines Bausteins steht in der FUGR-XML **und** als Kommentarblock (`*"`) in der `.abap`-Datei des
Bausteins (Form siehe unten). Der Rumpf ist ein Platzhalter, den der Entwickler füllt.

Nicht erzeugt werden: `f01`/`o01`/`i01`-Includes, `LxxUXX` (wird von SAP beim Anlegen erzeugt und steht nicht im Export),
die Include-XML-Dateien mit `PROGDIR` und `TABLES`, `DEFAULT`, `DBFIELD`, `DOCUMENTATION`, `SHORT_TEXT`, `GLOBAL_FLAG`
und `UPDATE_TASK`/`REMOTE_CALL`.

## XML-Format

- UTF-8 ohne BOM, LF-Zeilenenden, Rahmen wie bei `ddicgen`. Dateinamen klein.
- Reihenfolge der Tags im Item: `FUNCNAME`, `IMPORT`, `CHANGING`, `EXPORT`, `EXCEPTION`. Die Stellung von `CHANGING`
  ist nicht belegt, siehe Vermutet.
- Reihenfolge der Parameterfelder: `PARAMETER`, `REFERENCE` (nur bei Referenz), `OPTIONAL` (nur bei `IMPORT`), `TYP`.
- Ausnahmen: `<EXCEPTION>` mit je einem `<RSEXC>` und `<EXCEPTION>NAME</EXCEPTION>`.
- Leere Werte werden nicht geschrieben. Ohne Gruppentext fehlt `AREAT`, ohne Bausteine fehlt `FUNCTIONS`.

## Kommentarblock der Schnittstelle

Die `.abap`-Datei eines Bausteins hat nach der `FUNCTION`-Zeile nur den Namen, danach den Kommentarblock, eine Leerzeile
und `ENDFUNCTION.`. Beispiel für einen Baustein mit je einem Parameter in Import und Ausnahme (Form, nicht Vorlage):

    FUNCTION ZF_X .
    *"----------------------------------------------------------------------
    *"*"Local Interface:
    *"  IMPORTING
    *"     REFERENCE(IV_A) TYPE  I
    *"  EXCEPTIONS
    *"      NOT_FOUND
    *"----------------------------------------------------------------------

    ENDFUNCTION.

- Trennzeile: `*"` plus 68 Bindestriche (70 Zeichen). Oben und unten gleich.
- `*"*"Local Interface:` steht direkt darunter.
- Je Richtung eine Zeile `*"  IMPORTING`, `*"  EXPORTING`, `*"  CHANGING` (nur wenn der Baustein Parameter dieser Richtung hat).
  Darunter je Parameter `*"     <Angabe>(<name>) TYPE  <typ>`: zwei Leerzeichen nach `TYPE`, bei `OPTIONAL` ein Leerzeichen
  davor und `OPTIONAL` dahinter.
- `<Angabe>` ist `VALUE`, wenn die Eingabe `VALUE` nennt (Kopie beim Aufruf). Sonst ist es `REFERENCE` (Übergabe per
  Referenz). Das gilt auch für Parameter mit dem Kennzeichen `REFERENCE` in der Eingabe.
- Ausnahmen: `*"  EXCEPTIONS`, darunter je Name `*"      <name>` (sechs Leerzeichen).

Die Belege und Vermutungen zum Format stehen in den Hinweisen unten.

## Hinweise zum Format

**Belegt** durch abapGit-Exporte in `sample-archives/` (nur die Struktur gelesen, keine Inhalte übernommen):

- Wurzel `<abapGit version="v1.0.0" serializer="LCL_OBJECT_FUGR" serializer_version="v1.0.0">`, darin `asx:abap`, `asx:values`.
- Reihenfolge in `asx:values`: `AREAT`, `INCLUDES`, `FUNCTIONS`.
- `INCLUDES` enthält `SOBJ_NAME` direkt, ohne `<item>`-Wrapper. `FUNCTIONS` enthält `<item>`-Elemente.
- Reihenfolge im Item über die Exporte der Vorlage: `FUNCNAME`, Kennzeichen (`GLOBAL_FLAG` oder `REMOTE_CALL`),
  `SHORT_TEXT`, `IMPORT`, `EXPORT`, `TABLES`, `EXCEPTION`, `DOCUMENTATION`. `CHANGING` kommt in der Vorlage nicht vor.
- Im Parameterblock steht `OPTIONAL` vor `TYP` (`RSIMP`: `PARAMETER`, `OPTIONAL`, `TYP`). `RSTBL`: `PARAMETER`, `DBSTRUCT`,
  `OPTIONAL`, `TYP`. `RSEXP`: `PARAMETER`, `TYP`.
- Ausnahmen: `<EXCEPTION><RSEXC><EXCEPTION>NAME</EXCEPTION></RSEXC></EXCEPTION>`.
- Der Kommentarblock der Vorlage hat die Trennzeile oben und unten gleich lang, `*"*"Local Interface:` direkt darunter, die
  Richtungszeile `*"  IMPORTING` vor `*"  EXPORTING` und Parameterzeilen `*"     VALUE(<name>) TYPE  <typ>` mit zwei Leerzeichen
  nach `TYPE`. Vor `OPTIONAL` steht ein Leerzeichen.
- Die `saplz`-Datei der Vorlage bindet `L<g>TOP` und `L<g>UXX` ein (in dieser Reihenfolge). Eine `L<g>UXX`-Datei gibt es in
  der Vorlage nicht.
- Gruppen-XML der Vorlage: Reihenfolge unter `asx:values` ist `AREAT`, `INCLUDES`, `FUNCTIONS`. `INCLUDES` ist alphabetisch
  sortiert, hier also `L<g>TOP` vor `SAPL<g>`.
- Zeilenenden der Vorlage sind LF, in den Bausteindateien ohne BOM.
- Die Include-Datei heißt `<g>.fugr.sapl<g>.abap` (Beispiel: `zsd_shipping.fugr.saplzsd_shipping.xml`, also `SAPL` plus Gruppenname).
- Die `saplz`-Datei bindet `LxxTOP` und `LxxUXX` ein. Einen `LxxUXX`-Export gibt es nicht.

**Vermutet** (in den Exporten nicht eindeutig belegt):

- Die Stellung von `CHANGING` im Item. Die Auftragsbeschreibung nennt `IMPORT`, `CHANGING`, `EXPORT`. Die Vorlage belegt nur
  `IMPORT` vor `EXPORT` vor `TABLES`, `CHANGING` kommt dort nicht vor. Die ABAP-Schnittstellenreihenfolge
  (`IMPORTING`, `EXPORTING`, `CHANGING`) wäre `IMPORT`, `EXPORT`, `CHANGING`. Offen, bitte am SAP-System prüfen.
- Die Stellung von `CHANGING` im Kommentarblock. Gewählt: nach `EXPORTING` (ABAP-Schnittstellenreihenfolge). Die Vorlage
  zeigt nur `IMPORTING` vor `EXPORTING` und `TABLES` danach.
- Ausnahmen im Kommentarblock: `*"  EXCEPTIONS` mit `*"      <name>` (sechs Leerzeichen). Die Vorlage zeigt Ausnahmen nur
  in der XML, nicht im Block.
- Leerzeile zwischen Block und `ENDFUNCTION.`. Gewählt, weil die Vorlage in 9 von 13 Fällen eine Leerzeile hat, sonst folgt
  der Rumpf direkt.
- Länge der Trennzeile: 70 Zeichen gewählt. Die Vorlage hat in 11 Fällen 70 und in 2 Fällen 72 Zeichen, eine Regel dafür
  ist nicht gefunden.
- Baustein ohne Parameter: Gewählt ist der Block nur mit Rahmen und `*"*"Local Interface:`. Die Vorlage hat keinen belegten Fall.
- Die Vorlage hat vier Bausteine mit Parametern in der XML und ohne Kommentarblock in der Quelldatei. Warum, ist nicht geklärt.
- Die Stellung von `REFERENCE` in der XML. Geschrieben wird es direkt nach `PARAMETER`, vor `OPTIONAL` und `TYP`. Die Vorlage
  zeigt kein `REFERENCE`-Feld, also auch nicht die Stellung.
- Die Bedeutung von `REFERENCE`: `X` soll Übergabe per Referenz bedeuten. Die Belege zeigen nur das Vorkommen des Tags, nicht die Semantik.
- Die Ablage von `EXPORT` und `CHANGING` als eigene Blöcke mit `RSEXP` und `RSCHA` folgt dem Muster von `RSIMP`. Der Export zeigt dieses Muster, aber nicht jeden Einzelfall.
- Die Include-Dateien `*.fugr.<include>.xml` (PROGDIR) fehlen. Die Gruppe sollte mit abapGit trotzdem importierbar sein. Das ist nicht geprüft.

**Projektfestlegungen** (nicht aus abapGit):

- Schnittstellen nur mit DDIC-Typnamen. `LENGTH` und Längenangaben sind Fehler.
- Gruppenname höchstens 26 Zeichen, damit `SAPL<g>` und `L<g>TOP` in 30 Zeichen passen.
- Eine Gruppe ohne Bausteine ist nur mit `TOP` gültig. Das ist die Auslegung von "Kopf" in der Vorgabe.
- Gruppenkurztext höchstens 60 Zeichen (Annahme, Feldlänge nicht geprüft).
- Die Quelldatei enthält den Kommentarblock der Schnittstelle in der oben beschriebenen Form. Ob SAP ihn beim Speichern neu
  aus der Schnittstelle erzeugt, ist nicht geprüft.
- Die Gruppen-XML ist **ohne BOM** (Nutzerentscheidung). Die Vorlage hat ein BOM in der Gruppen-XML (`EF BB BF`) und
  `<?xml ...?>` in der ersten Zeile. Ob SAP beim Import ohne BOM zufrieden ist, ist nicht geprüft.
- Übergabe (FR-028, Stufe 2): Der Kommentarblock ist die Quelle. Ohne `VALUE` in der Eingabe steht `REFERENCE(...)` im
  Block, also Übergabe per Referenz (Festlegung P1). Mit `VALUE` steht `VALUE(...)`. Das Tool schreibt den Block so, weil
  der Standard der Bausteine die Referenz ist. Das ist eine Festlegung, nicht gegen ein SAP-System geprüft.
- Das Kennzeichen `REFERENCE` in der Eingabe schreibt weiter `<REFERENCE>X</REFERENCE>` in die XML. Es hat keinen Einfluss
  auf den Block. Die Eingabe `REFERENCE` ist also ohne Wirkung auf die Übergabe, weil der Standard schon Referenz ist.
  Ob das Kennzeichen der XML in SAP dieselbe Bedeutung hat, ist nicht belegt (Annahme, abapc wertet es nicht aus).

## Grenzen

- Nicht unterstützt im Eingabeformat: Tabellenparameter (`TABLES`; sie entstehen nur über `abapc ddic-fetch`, FR-030),
  `DEFAULT`, `DBFIELD`, Dokumentation, Kurztexte je Baustein, Remote-Aufrufe, Namensräume (`/ABC/...`).
- Bausteintypen werden nicht auf Generik geprüft. `TYPE C` ohne Länge wird akzeptiert.
- `GLOBAL_FLAG` wird nicht geschrieben. Ob die Bausteine nach dem Import global sichtbar sind, ist nicht geprüft.
- Die Prüfung ist fachlich, nicht gegen ein SAP-System. Die Ausgabe vor produktiver Verwendung prüfen.
