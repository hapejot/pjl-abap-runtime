FUNCTION zf_check IMPORTING iv_val TYPE i EXCEPTIONS klein zu_gross.
  IF iv_val < 10.
    RAISE klein.
  ENDIF.
  IF iv_val > 100.
    RAISE zu_gross.
  ENDIF.
ENDFUNCTION.
