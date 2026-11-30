REPORT ztest.
TYPES: BEGIN OF ts,
         code TYPE n LENGTH 4,
         name TYPE c LENGTH 3,
       END OF ts.
DATA wa TYPE ts.
START-OF-SELECTION.
  IF wa-code IS INITIAL.
    WRITE / 'code initial'.
  ENDIF.
  IF wa-name IS INITIAL.
    WRITE / 'name initial'.
  ENDIF.
  wa-code = '0007'.
  IF wa-code IS NOT INITIAL.
    WRITE / 'filled'.
  ENDIF.
  CLEAR wa.
  IF wa-code IS INITIAL.
    WRITE / 'cleared'.
  ENDIF.
