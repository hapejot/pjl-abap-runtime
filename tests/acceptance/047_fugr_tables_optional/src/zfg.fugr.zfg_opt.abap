FUNCTION zfg_opt TABLES t TYPE STANDARD TABLE OF i OPTIONAL.
  DATA fm_n TYPE i.
  DATA fm_lv TYPE i.
  DESCRIBE TABLE t LINES fm_n.
  IF fm_n = 0.
    WRITE / 'optional empty'.
  ENDIF.
  fm_lv = 7.
  APPEND fm_lv TO t.
ENDFUNCTION.
