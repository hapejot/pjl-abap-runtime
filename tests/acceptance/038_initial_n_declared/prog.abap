REPORT ztest.
DATA j TYPE n LENGTH 4.
START-OF-SELECTION.
  IF j IS INITIAL.
    WRITE / 'initial'.
  ENDIF.
  IF j = '0000'.
    WRITE / 'zeros'.
  ENDIF.
