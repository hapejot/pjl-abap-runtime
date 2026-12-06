REPORT ztest.
DATA lv TYPE i.
START-OF-SELECTION.
  lv = 10.
  CALL FUNCTION 'ZF_BUMP' EXPORTING iv = 5 CHANGING cv = lv.
  IF lv = 15.
    WRITE / 'normal ok'.
  ENDIF.
  CALL FUNCTION 'ZF_BUMP' EXPORTING iv = 0 CHANGING cv = lv EXCEPTIONS klein = 1.
  IF sy-subrc = 1.
    WRITE / 'raised'.
  ENDIF.
  IF lv = 15.
    WRITE / 'caller unchanged'.
  ENDIF.
