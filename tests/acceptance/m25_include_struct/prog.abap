REPORT ztest.
DATA ls TYPE zout.
START-OF-SELECTION.
  ls-a = 'A'.
  ls-x = 'XY'.
  ls-y = 42.
  ls-c = 'CCC'.
  WRITE / ls-a.
  WRITE / ls-x.
  IF ls-y = 42.
    WRITE / 'Y ist 42'.
  ENDIF.
  WRITE / ls-c.
