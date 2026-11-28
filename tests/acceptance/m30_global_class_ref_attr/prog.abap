REPORT zm30_ref.
DATA lo_x TYPE REF TO zcl_x.
START-OF-SELECTION.
  CREATE OBJECT lo_x.
  lo_x->mv_wert = 7.
  WRITE / lo_x->mv_wert.
