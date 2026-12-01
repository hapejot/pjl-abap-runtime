REPORT ztest.
DATA lv TYPE i.
START-OF-SELECTION.
  CALL FUNCTION 'ZF_INC'.
  CALL FUNCTION 'ZF_INC'.
  CALL FUNCTION 'ZF_GET' IMPORTING ev_count = lv.
  IF lv = 2.
    WRITE / 'zwei ok'.
  ENDIF.
  CALL FUNCTION 'ZF_INC'.
  CALL FUNCTION 'ZF_GET' IMPORTING ev_count = lv.
  IF lv = 3.
    WRITE / 'drei ok'.
  ENDIF.
