REPORT ztest.
DATA lv_name TYPE c LENGTH 30.
START-OF-SELECTION.
  lv_name = 'ZF_PICK'.
  CALL FUNCTION lv_name.
  CALL FUNCTION lv_name EXPORTING iv_x = 'Y'.
