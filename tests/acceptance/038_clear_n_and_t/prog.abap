REPORT ztest.
DATA j TYPE n LENGTH 4.
DATA z TYPE t.
START-OF-SELECTION.
  j = '1234'.
  z = '120000'.
  CLEAR j.
  CLEAR z.
  IF j = '0000'.
    WRITE / 'n zeros'.
  ENDIF.
  IF j IS INITIAL.
    WRITE / 'n cleared'.
  ENDIF.
  IF z IS INITIAL.
    WRITE / 't cleared'.
  ENDIF.
