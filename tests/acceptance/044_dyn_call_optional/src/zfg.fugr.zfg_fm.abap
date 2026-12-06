FUNCTION zf_opt IMPORTING a TYPE i OPTIONAL EXPORTING sum TYPE i.
  sum = 100.
  IF a = 0.
    sum = sum + 1.
  ENDIF.
ENDFUNCTION.
