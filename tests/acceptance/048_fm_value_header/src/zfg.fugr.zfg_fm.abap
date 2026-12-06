FUNCTION zf_bump IMPORTING VALUE(iv) TYPE i CHANGING VALUE(cv) TYPE i EXCEPTIONS klein.
  IF iv = 0.
    cv = 999.
    RAISE klein.
  ENDIF.
  cv = cv + iv.
ENDFUNCTION.
