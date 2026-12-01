REPORT ztest.
DATA lv_name TYPE c LENGTH 30.
START-OF-SELECTION.
  lv_name = 'ZF_HALLO'.
  CALL FUNCTION lv_name.
  IF sy-subrc = 0.
    WRITE / 'nach'.
  ENDIF.
