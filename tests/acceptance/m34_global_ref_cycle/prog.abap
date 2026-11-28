REPORT zm34_ref_cycle.
DATA lo_a TYPE REF TO zcl_a.
DATA lo_b TYPE REF TO zcl_b.
DATA lo_x TYPE REF TO zcl_b.
DATA lo_y TYPE REF TO zcl_a.
START-OF-SELECTION.
  CREATE OBJECT lo_a.
  CREATE OBJECT lo_b.
  lo_a->mv_id = 1.
  lo_b->mv_id = 2.
  lo_a->set_b( io = lo_b ).
  lo_b->set_a( io = lo_a ).
  lo_x = lo_a->mo.
  lo_y = lo_b->ma.
  IF lo_x->mv_id = 2 AND lo_y->mv_id = 1.
    WRITE 'ok'.
  ENDIF.
