REPORT ztest.
DATA lv_name TYPE c LENGTH 30.
DATA lt TYPE STANDARD TABLE OF i.
DATA lv TYPE i.
DATA lsum TYPE i.
START-OF-SELECTION.
  lv_name = 'ZFG_FILL'.
  CALL FUNCTION lv_name
    TABLES
      t = lt.
  LOOP AT lt INTO lv.
    lsum = lsum + lv.
  ENDLOOP.
  IF lsum = 3.
    WRITE / 'dyn sum ok'.
  ENDIF.
