REPORT ztest.
DATA lv TYPE i.
START-OF-SELECTION.
  lv = 10.
  CALL FUNCTION 'ZF_SET_MISS'
    IMPORTING
      ev_x = lv.
  IF lv = 99.
    WRITE / 'normal end visible'.
  ENDIF.
  lv = 10.
  CALL FUNCTION 'ZF_SET_MISS_EXC'
    IMPORTING
      ev_x = lv
    EXCEPTIONS
      klein = 1.
  IF sy-subrc = 1.
    WRITE / 'raised'.
  ENDIF.
  IF lv = 99.
    WRITE / 'raise visible'.
  ENDIF.
