REPORT ztest.
TYPES: BEGIN OF ts,
         a TYPE c LENGTH 3,
         b TYPE c LENGTH 2,
       END OF ts.
TYPES: BEGIN OF td,
         k TYPE c LENGTH 2,
         dt TYPE d,
       END OF td.
DATA ls TYPE ts.
DATA ld TYPE td.
START-OF-SELECTION.
  ls = 'abcde'.
  IF ls-a = 'abc'.
    WRITE / 'a ok'.
  ENDIF.
  IF ls-b = 'de'.
    WRITE / 'b ok'.
  ENDIF.
  ls = 'xy'.
  IF ls-a = 'xy'.
    WRITE / 'short a'.
  ENDIF.
  IF ls-b IS INITIAL.
    WRITE / 'short b empty'.
  ENDIF.
  ld = 'AB20261128'.
  IF ld-k = 'AB'.
    WRITE / 'k ok'.
  ENDIF.
  IF ld-dt = '20261128'.
    WRITE / 'date ok'.
  ENDIF.
