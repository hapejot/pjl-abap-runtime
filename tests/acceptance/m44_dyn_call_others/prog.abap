REPORT ztest.
DATA lv_name TYPE c LENGTH 30.
DATA lv_val TYPE i.
START-OF-SELECTION.
  lv_name = 'zf_check'.
  lv_val = 500.
  CALL FUNCTION lv_name EXPORTING iv_val = lv_val EXCEPTIONS klein = 1 OTHERS = 9.
  IF sy-subrc = 9.
    WRITE / 'others: 9'.
  ENDIF.
  lv_val = 5.
  CALL FUNCTION lv_name EXPORTING iv_val = lv_val EXCEPTIONS zu_gross = 2 others = 7.
  IF sy-subrc = 7.
    WRITE / 'others: 7'.
  ENDIF.
