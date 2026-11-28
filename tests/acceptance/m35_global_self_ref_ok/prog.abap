REPORT zm35_self_ref_ok.
DATA lo_a TYPE REF TO zcl_x.
DATA lo_b TYPE REF TO zcl_x.
DATA lo_next TYPE REF TO zcl_x.
START-OF-SELECTION.
  CREATE OBJECT lo_a.
  CREATE OBJECT lo_b.
  lo_a->mv_id = 1.
  lo_b->mv_id = 2.
  lo_a->set_next( io = lo_b ).
  lo_next = lo_a->mo_next.
  IF lo_next->mv_id = 2.
    WRITE 'ok'.
  ENDIF.
