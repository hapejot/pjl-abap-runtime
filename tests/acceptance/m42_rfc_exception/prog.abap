REPORT ztest.
TYPES: BEGIN OF ty_funint,
         funcname TYPE c LENGTH 30,
         groupname TYPE c LENGTH 26,
         appl TYPE c LENGTH 1,
         host TYPE c LENGTH 32,
         stext TYPE c LENGTH 74,
       END OF ty_funint.
DATA lv_name TYPE c LENGTH 30.
DATA lt_funcs TYPE STANDARD TABLE OF ty_funint.
DATA lv_lines TYPE i.
START-OF-SELECTION.
  lv_name = 'ZABAPC_NO_SUCH_FM'.
  CALL FUNCTION 'RFC_FUNCTION_SEARCH' DESTINATION '@ABAPC_RFC_DESTINATION@'
    EXPORTING
      funcname = lv_name
    TABLES
      functions = lt_funcs
    EXCEPTIONS
      no_function_found = 2
      others = 1.
  CASE sy-subrc.
    WHEN 0.
      WRITE / 'found'.
    WHEN 2.
      DESCRIBE TABLE lt_funcs LINES lv_lines.
      IF lv_lines = 0.
        WRITE / 'not found'.
      ELSE.
        WRITE / 'unexpected rows'.
      ENDIF.
    WHEN OTHERS.
      WRITE / 'other exception'.
  ENDCASE.
