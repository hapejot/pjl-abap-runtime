REPORT zm30_konstruktor.
DATA lo_x TYPE REF TO zcl_x.
START-OF-SELECTION.
  CREATE OBJECT lo_x.
  WRITE 'ok'.
