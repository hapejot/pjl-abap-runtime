REPORT ztest.
DATA lv_name TYPE c LENGTH 30.
DATA lv_sum TYPE i.
START-OF-SELECTION.
  lv_name = 'ZF_ADD'.
  CALL FUNCTION lv_name EXPORTING a = 1 IMPORTING sum = lv_sum.
  WRITE / 'nach'.
