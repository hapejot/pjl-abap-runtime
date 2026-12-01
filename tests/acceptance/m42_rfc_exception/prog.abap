REPORT ztest.
DATA lv_name TYPE c LENGTH 30.
START-OF-SELECTION.
  lv_name = 'ZABAPC_NO_SUCH_FM'.
  CALL FUNCTION 'RFC_FUNCTION_SEARCH' DESTINATION '@ABAPC_RFC_DESTINATION@'
    EXPORTING
      funcname = lv_name
    EXCEPTIONS
      no_function_found = 2
      others = 1.
  CASE sy-subrc.
    WHEN 0.
      WRITE / 'found'.
    WHEN 2.
      WRITE / 'not found'.
    WHEN OTHERS.
      WRITE / 'other exception'.
  ENDCASE.
