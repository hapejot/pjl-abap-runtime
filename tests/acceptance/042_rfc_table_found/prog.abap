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
DATA ls_func TYPE ty_funint.
DATA lv_lines TYPE i.
START-OF-SELECTION.
  ls_func-funcname = 'OLD'.
  APPEND ls_func TO lt_funcs.
  lv_name = 'RFC_PING'.
  CALL FUNCTION 'RFC_FUNCTION_SEARCH' DESTINATION '@ABAPC_RFC_DESTINATION@'
    EXPORTING
      funcname = lv_name
    TABLES
      functions = lt_funcs
    EXCEPTIONS
      no_function_found = 2
      others = 1.
  DESCRIBE TABLE lt_funcs LINES lv_lines.
  IF sy-subrc = 0 AND lv_lines = 1.
    LOOP AT lt_funcs INTO ls_func.
      IF ls_func-funcname = 'RFC_PING'.
        WRITE / 'found'.
      ENDIF.
    ENDLOOP.
  ELSE.
    WRITE / 'not found'.
  ENDIF.
