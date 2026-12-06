FUNCTION zfg_fill TABLES t TYPE STANDARD TABLE OF i.
  DATA lv_fm TYPE i.
  lv_fm = 1.
  APPEND lv_fm TO t.
  lv_fm = 2.
  APPEND lv_fm TO t.
ENDFUNCTION.
