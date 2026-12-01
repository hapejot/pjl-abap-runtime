REPORT ztest.
FUNCTION zf_check IMPORTING iv_val TYPE i EXCEPTIONS klein zu_gross.
  IF iv_val < 10.
    RAISE klein.
  ENDIF.
  IF iv_val > 100.
    RAISE zu_gross.
  ENDIF.
ENDFUNCTION.
DATA lv_val TYPE i.
START-OF-SELECTION.
  lv_val = 50.
  CALL FUNCTION 'ZF_CHECK' EXPORTING iv_val = lv_val EXCEPTIONS klein = 1 zu_gross = 2.
  IF sy-subrc = 0.
    WRITE / 'mittel: 0'.
  ENDIF.
  lv_val = 5.
  CALL FUNCTION 'ZF_CHECK' EXPORTING iv_val = lv_val EXCEPTIONS klein = 1 zu_gross = 2.
  IF sy-subrc = 1.
    WRITE / 'klein: 1'.
  ENDIF.
  lv_val = 500.
  CALL FUNCTION 'ZF_CHECK' EXPORTING iv_val = lv_val EXCEPTIONS klein = 1 zu_gross = 2.
  IF sy-subrc = 2.
    WRITE / 'gross: 2'.
  ENDIF.
  CALL FUNCTION 'ZF_CHECK' EXPORTING iv_val = lv_val EXCEPTIONS klein = 1 OTHERS = 9.
  IF sy-subrc = 9.
    WRITE / 'others: 9'.
  ENDIF.
  CALL FUNCTION 'ZF_CHECK' EXPORTING iv_val = lv_val EXCEPTIONS zu_gross = 4 klein = 3.
  IF sy-subrc = 4.
    WRITE / 'nummer aus der Liste: 4'.
  ENDIF.
