CLASS zcl_quadrat DEFINITION PUBLIC CREATE PUBLIC.
  PUBLIC SECTION.
    INTERFACES zif_form.
    METHODS constructor IMPORTING iv_seite TYPE i.
  PRIVATE SECTION.
    DATA mv_seite TYPE i.
ENDCLASS.

CLASS zcl_quadrat IMPLEMENTATION.
  METHOD constructor.
    mv_seite = iv_seite.
  ENDMETHOD.
  METHOD zif_form~flaeche.
    rv = mv_seite * mv_seite.
  ENDMETHOD.
ENDCLASS.
