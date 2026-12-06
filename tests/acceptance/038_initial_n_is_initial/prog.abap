REPORT ztest.
DATA j TYPE n LENGTH 4.
START-OF-SELECTION.
  j = '0000'.
  IF j IS INITIAL.
    WRITE / 'initial'.
  ENDIF.
  j = '0001'.
  IF j IS INITIAL.
    WRITE / 'initial'.
  ENDIF.
  IF j IS NOT INITIAL.
    WRITE / 'filled'.
  ENDIF.
