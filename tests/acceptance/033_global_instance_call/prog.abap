REPORT zm33_instanz.
DATA lo TYPE REF TO zcl_zaehler.
START-OF-SELECTION.
  CREATE OBJECT lo.
  lo->add( iv = 3 ).
  lo->add( iv = 4 ).
  IF lo->mv_n = 7.
    WRITE 'ok'.
  ENDIF.
