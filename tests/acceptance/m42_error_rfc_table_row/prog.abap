REPORT ztest.
TYPES: BEGIN OF ty_funint,
         funcname TYPE c LENGTH 30,
       END OF ty_funint.
DATA lv_name TYPE c LENGTH 30.
DATA lt_funcs TYPE STANDARD TABLE OF ty_funint.
START-OF-SELECTION.
  lv_name = 'RFC_PING'.
  CALL FUNCTION 'RFC_FUNCTION_SEARCH' DESTINATION '@ABAPC_RFC_DESTINATION@'
    EXPORTING
      funcname = lv_name
    TABLES
      functions = lt_funcs.
