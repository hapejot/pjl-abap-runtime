REPORT zm30_konst.
DATA lv_n TYPE i.
START-OF-SELECTION.
  lv_n = zcl_x=>c_konst.
  WRITE / lv_n.
