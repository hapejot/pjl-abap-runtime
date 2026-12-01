REPORT ztest.
DATA lv_name TYPE c LENGTH 30.
DATA lv_sum TYPE i.
START-OF-SELECTION.
  lv_name = 'ZF_ADD'.
  CALL FUNCTION lv_name EXPORTING a = 1 b = 2 IMPORTING sum = lv_sum.
  IF lv_sum = 3.
    WRITE / 'upper ok'.
  ENDIF.
  lv_name = 'Zf_Add'.
  CALL FUNCTION lv_name EXPORTING a = 2 b = 2 IMPORTING sum = lv_sum.
  IF lv_sum = 4.
    WRITE / 'mixed ok'.
  ENDIF.
