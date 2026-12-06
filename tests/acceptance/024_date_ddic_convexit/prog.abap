REPORT ztest.
DATA dd TYPE ztkv_datum.
START-OF-SELECTION.
  dd = '20261120'.
  WRITE / dd.
  CLEAR dd.
  WRITE / dd.
