REPORT zm34_intf_cycle.
DATA lo_impl TYPE REF TO zcl_impl.
DATA lo_own TYPE zif_node=>ty_owner.
START-OF-SELECTION.
  CREATE OBJECT lo_impl.
  lo_impl->mv_id = 5.
  lo_own = lo_impl.
  IF lo_own->mv_id = 5.
    WRITE 'ok'.
  ENDIF.
