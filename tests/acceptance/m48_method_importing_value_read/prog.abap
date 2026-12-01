REPORT ztest.
CLASS lcl DEFINITION.
  PUBLIC SECTION.
    METHODS show
      IMPORTING VALUE(iv) TYPE string.
ENDCLASS.
CLASS lcl IMPLEMENTATION.
  METHOD show.
    WRITE / iv.
    IF iv = 'hallo'.
      WRITE / 'read ok'.
    ENDIF.
  ENDMETHOD.
ENDCLASS.

DATA o TYPE REF TO lcl.
DATA s TYPE string.
START-OF-SELECTION.
  CREATE OBJECT o.
  s = 'hallo'.
  o->show( EXPORTING iv = s ).
