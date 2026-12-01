FUNCTION zf_xml.
  WRITE / iv_x.
  IF iv_n = 0.
    WRITE / 'n zero'.
  ENDIF.
  IF iv_s IS INITIAL.
    WRITE / 'space'.
  ENDIF.
ENDFUNCTION.
