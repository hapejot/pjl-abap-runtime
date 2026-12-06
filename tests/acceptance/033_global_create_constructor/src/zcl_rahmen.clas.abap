CLASS zcl_rahmen DEFINITION PUBLIC CREATE PUBLIC.
  PUBLIC SECTION.
    DATA mv_breite TYPE i.
    METHODS constructor IMPORTING iv_breite TYPE i.
ENDCLASS.

CLASS zcl_rahmen IMPLEMENTATION.
  METHOD constructor.
    mv_breite = iv_breite.
  ENDMETHOD.
ENDCLASS.
