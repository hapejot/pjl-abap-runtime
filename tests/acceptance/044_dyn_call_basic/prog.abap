REPORT ztest.
DATA lv_name TYPE c LENGTH 30.
DATA lv_sum TYPE i.
START-OF-SELECTION.
  lv_name = 'ZF_ADD'.
  CALL FUNCTION lv_name
    EXPORTING
      a = 2
      b = 40
    IMPORTING
      sum = lv_sum.
  IF lv_sum = 42.
    WRITE / 'sum ok'.
  ENDIF.
  IF sy-subrc = 0.
    WRITE / 'subrc 0'.
  ENDIF.
  lv_name = 'zf_add'.
  CALL FUNCTION lv_name EXPORTING a = 1 b = 1 IMPORTING sum = lv_sum.
  IF lv_sum = 2.
    WRITE / 'second call ok'.
  ENDIF.
