REPORT zt.
* ASSIGN COMPONENT mit Name oder Position aus einer Variablen auf eine Struktur mit festem Typ (FR-032, Stufe 1)
TYPES: BEGIN OF ty_pair,
         key TYPE c LENGTH 5,
         val TYPE i,
       END OF ty_pair.
DATA pair TYPE ty_pair.
DATA comp TYPE c LENGTH 10.
DATA pos TYPE i.
FIELD-SYMBOLS <f>.
FIELD-SYMBOLS <val> TYPE i.
START-OF-SELECTION.
  comp = 'key'.
  ASSIGN COMPONENT comp OF STRUCTURE pair TO <f>.
  <f> = 'abc'.
  pos = 2.
  ASSIGN COMPONENT pos OF STRUCTURE pair TO <val>.
  <val> = 9.
  WRITE pair-key.
  WRITE / pair-val.
  comp = 'NOPE'.
  ASSIGN COMPONENT comp OF STRUCTURE pair TO <f>.
  WRITE / sy-subrc.
