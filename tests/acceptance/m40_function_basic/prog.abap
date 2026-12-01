REPORT ztest.
DATA lv_sum TYPE i.
START-OF-SELECTION.
  CALL FUNCTION 'ZF_ADD'
    EXPORTING
      a = 2
      b = 40
    IMPORTING
      sum = lv_sum.
  IF lv_sum = 42.
    WRITE / 'sum ok'.
  ENDIF.
  IF sy-subrc = 0.
    WRITE / 'subrc 0'.
  ENDIF.
  CALL FUNCTION 'zf_add' EXPORTING a = 1 b = 1 IMPORTING sum = lv_sum.
  IF lv_sum = 2.
    WRITE / 'lower case name ok'.
  ENDIF.
