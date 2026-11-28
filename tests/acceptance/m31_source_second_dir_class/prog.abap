REPORT zm31_quelle_klasse.
DATA lv_n TYPE zcl_x=>ty_n.
DATA lv_nr TYPE zn_nr.
START-OF-SELECTION.
  lv_n = 42.
  lv_nr = '0042'.
  WRITE / lv_nr.
  WRITE / lv_n.
