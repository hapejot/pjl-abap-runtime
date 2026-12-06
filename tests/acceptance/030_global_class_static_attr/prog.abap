REPORT zm30_stat.
DATA lv_n TYPE i.
START-OF-SELECTION.
  lv_n = zcl_x=>mv_stat.
  WRITE / lv_n.
