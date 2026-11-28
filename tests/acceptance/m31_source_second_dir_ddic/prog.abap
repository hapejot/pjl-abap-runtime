REPORT zm31_quelle_ddic.
DATA ls_kunde TYPE zs_kunde.
DATA lv_nr TYPE zn_nr.
START-OF-SELECTION.
  ls_kunde-name = 'Anna'.
  ls_kunde-nr = '0042'.
  lv_nr = ls_kunde-nr.
  WRITE / ls_kunde-name.
  WRITE / lv_nr.
