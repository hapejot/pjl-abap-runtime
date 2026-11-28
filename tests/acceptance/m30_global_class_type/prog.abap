REPORT zm30_typ.
DATA lv_n TYPE zcl_x=>ty_n.
START-OF-SELECTION.
  lv_n = 42.
  WRITE / lv_n.
