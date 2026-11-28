REPORT zm33_gegenseitig.
DATA lv TYPE i.
START-OF-SELECTION.
  lv = zcl_ping=>start( ).
  IF lv = 5.
    WRITE 'ok'.
  ENDIF.
