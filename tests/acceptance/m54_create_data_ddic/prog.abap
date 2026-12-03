REPORT zt.
* CREATE DATA mit DDIC-Struktur, Komponenten über Name und Position, typisiertes Feldsymbol (FR-032, Stufe 1)
DATA dref TYPE REF TO data.
DATA name TYPE string.
DATA comp TYPE c LENGTH 10.
FIELD-SYMBOLS <ls>.
FIELD-SYMBOLS <f>.
FIELD-SYMBOLS <head> TYPE zt_head.
START-OF-SELECTION.
  name = 'zt_head'.
  CREATE DATA dref TYPE (name).
  ASSIGN dref->* TO <ls>.
  ASSIGN COMPONENT 'NR' OF STRUCTURE <ls> TO <f>.
  WRITE <f>.
  <f> = '0042'.
  comp = 'NAME'.
  ASSIGN COMPONENT comp OF STRUCTURE <ls> TO <f>.
  <f> = 'Meier'.
  ASSIGN COMPONENT 5 OF STRUCTURE <ls> TO <f>.
  <f> = 7.
  <f> = <f> * 6.
  ASSIGN COMPONENT 'NOPE' OF STRUCTURE <ls> TO <f>.
  WRITE / sy-subrc.
  ASSIGN dref->* TO <head>.
  WRITE / <head>-nr.
  WRITE / <head>-name.
  WRITE / <head>-zaehler.
