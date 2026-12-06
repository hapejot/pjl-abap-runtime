REPORT ztest.
DATA lv_name TYPE c LENGTH 30.
DATA lv_val TYPE i.
START-OF-SELECTION.
  lv_name = 'ZF_CHECK'.
  lv_val = 50.
  CALL FUNCTION lv_name EXPORTING iv_val = lv_val EXCEPTIONS klein = 1 zu_gross = 2.
  IF sy-subrc = 0.
    WRITE / 'mittel: 0'.
  ENDIF.
  lv_val = 5.
  CALL FUNCTION lv_name EXPORTING iv_val = lv_val EXCEPTIONS klein = 1 zu_gross = 2.
  IF sy-subrc = 1.
    WRITE / 'klein: 1'.
  ENDIF.
  lv_val = 500.
  CALL FUNCTION lv_name EXPORTING iv_val = lv_val EXCEPTIONS zu_gross = 4 klein = 3.
  IF sy-subrc = 4.
    WRITE / 'nummer aus der liste: 4'.
  ENDIF.
