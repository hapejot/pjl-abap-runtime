REPORT ztest.
TYPES: BEGIN OF ty_row,
         name TYPE string,
       END OF ty_row.
CLASS lcl DEFINITION.
  PUBLIC SECTION.
    DATA mt TYPE STANDARD TABLE OF ty_row WITH EMPTY KEY.
    METHODS show.
ENDCLASS.
CLASS lcl IMPLEMENTATION.
  METHOD show.
    DATA ls TYPE ty_row.
    LOOP AT mt INTO ls.
      WRITE / ls-name.
    ENDLOOP.
  ENDMETHOD.
ENDCLASS.
DATA o1 TYPE REF TO lcl.
DATA o2 TYPE REF TO lcl.
DATA lw TYPE ty_row.
START-OF-SELECTION.
  CREATE OBJECT o1.
  CREATE OBJECT o2.
  lw-name = 'eins'.
  APPEND lw TO o1->mt.
  lw-name = 'zwei'.
  APPEND lw TO o1->mt.
  o1->show( ).
  WRITE / 'o2'.
  o2->show( ).
