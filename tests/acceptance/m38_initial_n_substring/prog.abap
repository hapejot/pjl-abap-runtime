REPORT ztest.
DATA j TYPE n LENGTH 4.
START-OF-SELECTION.
  j = '0000'.
  IF j+0(2) IS INITIAL.
    WRITE / 'part initial'.
  ENDIF.
  j = '0100'.
  IF j+0(2) IS INITIAL.
    WRITE / 'part initial'.
  ENDIF.
  IF j+2(2) IS INITIAL.
    WRITE / 'tail initial'.
  ENDIF.
