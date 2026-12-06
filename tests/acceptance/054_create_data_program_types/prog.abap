REPORT zt.
* Programmtypen, LIKE, LENGTH, DECIMALS und TYPE REF TO bei CREATE DATA (FR-032, Stufe 2, D17 bis D19)
TYPES: BEGIN OF ty_pair,
         key TYPE c LENGTH 3,
         val TYPE i,
       END OF ty_pair.
TYPES ty_code TYPE c LENGTH 6.
CLASS lcl_a DEFINITION.
  PUBLIC SECTION.
    DATA id TYPE i.
ENDCLASS.
CLASS lcl_a IMPLEMENTATION.
ENDCLASS.
DATA dref TYPE REF TO data.
DATA name TYPE string.
DATA len TYPE i.
DATA text TYPE c LENGTH 5.
DATA obj TYPE REF TO lcl_a.
FIELD-SYMBOLS <v>.
FIELD-SYMBOLS <f>.
FIELD-SYMBOLS <o> TYPE REF TO lcl_a.
START-OF-SELECTION.
  CREATE DATA dref TYPE ty_pair.
  ASSIGN dref->* TO <v>.
  ASSIGN COMPONENT 'KEY' OF STRUCTURE <v> TO <f>.
  <f> = 'abc'.
  WRITE <f>.
  name = 'TY_CODE'.
  CREATE DATA dref TYPE (name).
  ASSIGN dref->* TO <v>.
  <v> = 'abcdefgh'.
  WRITE / <v>.
  CREATE DATA dref LIKE text.
  ASSIGN dref->* TO <v>.
  <v> = 'abcdefg'.
  WRITE / <v>.
  len = 3.
  CREATE DATA dref TYPE n LENGTH len.
  ASSIGN dref->* TO <v>.
  <v> = 7.
  WRITE / <v>.
  CREATE DATA dref TYPE p LENGTH len DECIMALS 1.
  ASSIGN dref->* TO <v>.
  <v> = '2.25'.
  WRITE / <v>.
  CREATE DATA dref TYPE p LENGTH 6 DECIMALS 2.
  ASSIGN dref->* TO <v>.
  <v> = '-12.345'.
  WRITE / <v>.
  TRY.
      len = 0.
      CREATE DATA dref TYPE c LENGTH len.
    CATCH cx_sy_create_data_error.
      WRITE / 'length 0 rejected'.
  ENDTRY.
  CREATE DATA dref TYPE REF TO lcl_a.
  ASSIGN dref->* TO <o>.
  CREATE OBJECT obj.
  obj->id = 5.
  <o> = obj.
  obj = <o>.
  WRITE / obj->id.
