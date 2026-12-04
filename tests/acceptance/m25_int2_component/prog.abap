REPORT ztest.
DATA ls TYPE zs2.
START-OF-SELECTION.
  ls-menge = 123.
  IF ls-menge = 123.
    WRITE / 'ok'.
  ENDIF.
