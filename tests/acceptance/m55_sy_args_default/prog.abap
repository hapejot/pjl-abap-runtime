REPORT zsy_args.
DATA lv_arg TYPE sy-arg9.
DATA lv_n TYPE i.
START-OF-SELECTION.
  lv_n = sy-argc.
  WRITE / lv_n.
  IF sy-arg0 IS INITIAL.
    WRITE / 'no arg0'.
  ENDIF.
  lv_arg = sy-arg9.
  IF lv_arg IS INITIAL.
    WRITE / 'no arg9'.
  ENDIF.
