REPORT ztest.
DATA z TYPE t.
START-OF-SELECTION.
  IF z IS INITIAL.
    WRITE / 'initial'.
  ENDIF.
  IF z = '000000'.
    WRITE / 'zero time'.
  ENDIF.
  z = '120000'.
  IF z IS NOT INITIAL.
    WRITE / 'filled'.
  ENDIF.
