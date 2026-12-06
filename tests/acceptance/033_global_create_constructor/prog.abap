REPORT zm33_konstruktor.
DATA lo TYPE REF TO zcl_rahmen.
START-OF-SELECTION.
  CREATE OBJECT lo EXPORTING iv_breite = 5.
  IF lo->mv_breite = 5.
    WRITE 'ok'.
  ENDIF.
