REPORT ztest.
CLASS failure DEFINITION INHERITING FROM cx_static_check.
ENDCLASS.
CLASS failure IMPLEMENTATION.
ENDCLASS.

CLASS lcl DEFINITION.
  PUBLIC SECTION.
    METHODS run
      CHANGING cv TYPE i.
ENDCLASS.
CLASS lcl IMPLEMENTATION.
  METHOD run.
    DATA exc TYPE REF TO failure.
    cv = 99.
    CREATE OBJECT exc.
    RAISE EXCEPTION exc.
  ENDMETHOD.
ENDCLASS.

DATA o TYPE REF TO lcl.
DATA cv TYPE i.
DATA exc2 TYPE REF TO failure.
START-OF-SELECTION.
  CREATE OBJECT o.
  cv = 1.
  TRY.
    o->run( CHANGING cv = cv ).
    WRITE / 'not reached'.
  CATCH cx_static_check INTO exc2.
    WRITE / 'caught'.
  ENDTRY.
  IF cv = 99.
    WRITE / 'caller changed'.
  ENDIF.
