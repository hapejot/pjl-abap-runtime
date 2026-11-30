REPORT ztest.
DATA c1 TYPE c LENGTH 4.
START-OF-SELECTION.
  IF c1 IS INITIAL.
    WRITE / 'initial'.
  ENDIF.
  c1 = '0000'.
  IF c1 IS INITIAL.
    WRITE / 'initial'.
  ENDIF.
  IF c1 IS NOT INITIAL.
    WRITE / 'filled'.
  ENDIF.
