CLASS failure DEFINITION INHERITING FROM cx_static_check.
ENDCLASS.
CLASS failure IMPLEMENTATION.
ENDCLASS.

CLASS lcl_c DEFINITION.
  PUBLIC SECTION.
    CLASS-METHODS run.
ENDCLASS.
CLASS lcl_c IMPLEMENTATION.
  METHOD run.
    DATA exc TYPE REF TO failure.
    CREATE OBJECT exc.
    RAISE EXCEPTION exc.
    WRITE / 'not reached in C'.
  ENDMETHOD.
ENDCLASS.

CLASS lcl_b DEFINITION.
  PUBLIC SECTION.
    CLASS-METHODS run.
ENDCLASS.
CLASS lcl_b IMPLEMENTATION.
  METHOD run.
    WRITE / 'in B'.
    lcl_c=>run( ).
    WRITE / 'not reached after C in B'.
  ENDMETHOD.
ENDCLASS.

DATA exc2 TYPE REF TO failure.
TRY.
  lcl_b=>run( ).
  WRITE / 'not reached after B in A'.
CATCH cx_static_check INTO exc2.
  WRITE / 'caught in A'.
ENDTRY.
WRITE / 'end'.
