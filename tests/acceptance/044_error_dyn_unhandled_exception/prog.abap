REPORT ztest.
DATA lv_name TYPE c LENGTH 30.
DATA lv_val TYPE i.
START-OF-SELECTION.
  lv_name = 'ZF_CHECK'.
  lv_val = 5.
  WRITE / 'vor'.
  CALL FUNCTION lv_name EXPORTING iv_val = lv_val.
  WRITE / 'nach'.
