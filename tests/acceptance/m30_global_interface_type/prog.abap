REPORT zm30_intf.
DATA lv_k TYPE zif_x=>ty_kuerzel.
START-OF-SELECTION.
  lv_k = 'abc'.
  WRITE / lv_k.
