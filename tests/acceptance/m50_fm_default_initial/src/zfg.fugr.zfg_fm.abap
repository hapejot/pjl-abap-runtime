FUNCTION zf_init IMPORTING iv_c TYPE c OPTIONAL iv_i TYPE i OPTIONAL.
  IF iv_c IS INITIAL.
    WRITE / 'c initial'.
  ENDIF.
  IF iv_i = 0.
    WRITE / 'i zero'.
  ENDIF.
ENDFUNCTION.
