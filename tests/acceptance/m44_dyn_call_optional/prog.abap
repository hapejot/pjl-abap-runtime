REPORT ztest.
DATA lv_name TYPE c LENGTH 30.
DATA lv_sum TYPE i.
START-OF-SELECTION.
  lv_name = 'ZF_OPT'.
  CALL FUNCTION lv_name IMPORTING sum = lv_sum.
  IF lv_sum = 101.
    WRITE / 'default ok'.
  ENDIF.
  CALL FUNCTION lv_name EXPORTING a = 5 IMPORTING sum = lv_sum.
  IF lv_sum = 100.
    WRITE / 'given ok'.
  ENDIF.
