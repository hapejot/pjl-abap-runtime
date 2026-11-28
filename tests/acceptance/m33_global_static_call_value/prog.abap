REPORT zm33_wertform.
DATA lv TYPE i.
START-OF-SELECTION.
  lv = zcl_calc=>double( iv = 4 ).
  IF lv = 8.
    WRITE 'ok'.
  ENDIF.
