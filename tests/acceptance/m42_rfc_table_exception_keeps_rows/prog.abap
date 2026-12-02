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
START-OF-SELECTION.
  ls_func-funcname = 'OLD'.
  APPEND ls_func TO lt_funcs.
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
      WRITE / 'not found'.
      LOOP AT lt_funcs INTO ls_func.
        IF ls_func-funcname = 'OLD'.
          WRITE / 'kept'.
        ENDIF.
      ENDLOOP.
    WHEN OTHERS.
      WRITE / 'other exception'.
  ENDCASE.
