REPORT ztest.
CLASS failure DEFINITION INHERITING FROM cx_static_check.
ENDCLASS.
CLASS failure IMPLEMENTATION.
ENDCLASS.

CLASS lcl DEFINITION.
  PUBLIC SECTION.
    METHODS run
      EXPORTING VALUE(ev) TYPE i
      CHANGING VALUE(cv) TYPE i.
ENDCLASS.
CLASS lcl IMPLEMENTATION.
  METHOD run.
    DATA exc TYPE REF TO failure.
    ev = 99.
    cv = 99.
    CREATE OBJECT exc.
    RAISE EXCEPTION exc.
  ENDMETHOD.
ENDCLASS.

DATA o TYPE REF TO lcl.
DATA ev TYPE i.
DATA cv TYPE i.
DATA exc2 TYPE REF TO failure.
START-OF-SELECTION.
  CREATE OBJECT o.
  ev = 1.
  cv = 1.
  TRY.
    o->run( EXPORTING ev = ev CHANGING cv = cv ).
    WRITE / 'not reached'.
  CATCH cx_static_check INTO exc2.
    WRITE / 'caught'.
  ENDTRY.
  IF ev = 1.
    WRITE / 'export unchanged'.
  ENDIF.
  IF cv = 1.
    WRITE / 'changing unchanged'.
  ENDIF.
