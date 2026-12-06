REPORT ztest.
DATA lv_name TYPE c LENGTH 30.
DATA lv_txt TYPE c LENGTH 4.
DATA lv_sum TYPE i.
START-OF-SELECTION.
  lv_name = 'ZF_ADD'.
  lv_txt = '1'.
  CALL FUNCTION lv_name EXPORTING a = lv_txt b = 1 IMPORTING sum = lv_sum.
  WRITE / 'nach'.
