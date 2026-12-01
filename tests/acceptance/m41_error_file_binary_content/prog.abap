REPORT ztest.
DATA ls_flug TYPE zflug.
START-OF-SELECTION.
  SELECT SINGLE * FROM zflug INTO ls_flug WHERE carrid = 'LH' AND connid = '0400'.
  WRITE / 'not reached'.
