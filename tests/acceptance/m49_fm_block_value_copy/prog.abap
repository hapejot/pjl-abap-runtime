REPORT ztest.
DATA lv TYPE i.
START-OF-SELECTION.
  lv = 10.
  CALL FUNCTION 'ZF_SET_VALUE'
    IMPORTING
      ev_x = lv.
  IF lv = 99.
    WRITE / 'changed after normal end'.
  ENDIF.
