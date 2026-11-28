REPORT ztest.
TYPES: BEGIN OF ty_row,
         name TYPE string,
       END OF ty_row.
TYPES: BEGIN OF ty_other,
         nr TYPE i,
       END OF ty_other.
CLASS lcl DEFINITION.
  PUBLIC SECTION.
    DATA mt TYPE STANDARD TABLE OF ty_row WITH EMPTY KEY.
ENDCLASS.
CLASS lcl IMPLEMENTATION.
ENDCLASS.
DATA o TYPE REF TO lcl.
DATA lw TYPE ty_other.
START-OF-SELECTION.
  CREATE OBJECT o.
  lw-nr = 1.
  APPEND lw TO o->mt.
