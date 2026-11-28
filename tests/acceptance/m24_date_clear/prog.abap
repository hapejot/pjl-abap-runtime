REPORT ztest.
DATA d TYPE d.
START-OF-SELECTION.
  d = '20261120'.
  CLEAR d.
  IF d = '00000000'.
    WRITE / 'zeros'.
  ENDIF.
  IF d IS INITIAL.
    WRITE / 'initial'.
  ENDIF.
