REPORT ztest.
DATA d TYPE d.
START-OF-SELECTION.
  IF d IS INITIAL.
    WRITE / 'initial'.
  ENDIF.
  d = '20261120'.
  IF d IS NOT INITIAL.
    WRITE / 'filled'.
  ENDIF.
