REPORT ztest.
DATA lv_name TYPE c LENGTH 30.
START-OF-SELECTION.
  WRITE / 'vor'.
  lv_name = 'ZF_NICHT_DA'.
  CALL FUNCTION lv_name.
  WRITE / 'nach'.
