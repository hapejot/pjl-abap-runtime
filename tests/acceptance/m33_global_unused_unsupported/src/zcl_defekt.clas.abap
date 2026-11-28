CLASS zcl_defekt DEFINITION PUBLIC.
  PUBLIC SECTION.
    CLASS-METHODS ok_m.
    CLASS-METHODS kaputt.
    CLASS-METHODS huelle.
ENDCLASS.

CLASS zcl_defekt IMPLEMENTATION.
  METHOD ok_m.
  ENDMETHOD.
  METHOD kaputt.
    CALL METHOD zcl_defekt=>ok_m.
  ENDMETHOD.
  METHOD huelle.
    zcl_defekt=>kaputt( ).
  ENDMETHOD.
ENDCLASS.
