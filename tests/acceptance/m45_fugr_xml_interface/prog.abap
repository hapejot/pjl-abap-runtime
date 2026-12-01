REPORT ztest.
DATA lv_sum TYPE i.
DATA lv_x TYPE i.
DATA lv_n TYPE i.
START-OF-SELECTION.
  lv_x = 5.
  CALL FUNCTION 'ZF_ADD'
    EXPORTING
      iv_a = 2
      iv_b = 40
    IMPORTING
      ev_sum = lv_sum
    CHANGING
      cv_x = lv_x.
  IF lv_sum = 42.
    WRITE / 'sum ok'.
  ENDIF.
  IF lv_x = 6.
    WRITE / 'changing ok'.
  ENDIF.
  CALL FUNCTION 'ZF_ADD'
    EXPORTING
      iv_a = -1
      iv_b = 0
    IMPORTING
      ev_sum = lv_sum
    CHANGING
      cv_x = lv_x
    EXCEPTIONS
      not_found = 4.
  IF sy-subrc = 4.
    WRITE / 'not found ok'.
  ENDIF.
  lv_n = 5.
  CALL FUNCTION 'ZF_INC'
    CHANGING
      cv_n = lv_n.
  IF lv_n = 6.
    WRITE / 'inc ok'.
  ENDIF.
