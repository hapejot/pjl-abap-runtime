REPORT zt.
* CREATE DATA mit eingebauten Typen und dynamischem Namen (FR-032, Stufe 1)
DATA dref TYPE REF TO data.
DATA name TYPE c LENGTH 10.
FIELD-SYMBOLS <v>.
START-OF-SELECTION.
  CREATE DATA dref TYPE ('I').
  ASSIGN dref->* TO <v>.
  <v> = 41.
  <v> = <v> + 1.
  WRITE <v>.
  name = 'string'.
  CREATE DATA dref TYPE (name).
  ASSIGN dref->* TO <v>.
  <v> = 'abc'.
  WRITE / <v>.
  CREATE DATA dref TYPE p.
  ASSIGN dref->* TO <v>.
  WRITE / <v>.
  TRY.
    CREATE DATA dref TYPE ('ZZ_UNKNOWN').
    WRITE / 'not reached'.
  CATCH cx_sy_create_data_error.
    WRITE / 'caught'.
  ENDTRY.
  ASSIGN dref->* TO <v>.
  WRITE / <v>.
