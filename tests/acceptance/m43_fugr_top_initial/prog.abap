REPORT ztest.
DATA lv_count TYPE i.
DATA lv_blank TYPE c.
START-OF-SELECTION.
  CALL FUNCTION 'ZF_INITIAL' IMPORTING ev_count = lv_count ev_blank = lv_blank.
  IF lv_count = 0.
    WRITE / 'count 0'.
  ENDIF.
  IF lv_blank = 'X'.
    WRITE / 'name initial'.
  ENDIF.
