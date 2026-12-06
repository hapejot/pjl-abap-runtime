REPORT ztest.
DATA lv_name TYPE c LENGTH 30.
DATA lt TYPE STANDARD TABLE OF c.
START-OF-SELECTION.
  lv_name = 'ZFG_FILL'.
  CALL FUNCTION lv_name
    TABLES
      t = lt.
  WRITE / 'nach'.
