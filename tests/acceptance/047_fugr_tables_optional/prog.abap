REPORT ztest.
DATA lt TYPE STANDARD TABLE OF i.
DATA lv TYPE i.
DATA ln TYPE i.
START-OF-SELECTION.
  CALL FUNCTION 'ZFG_OPT'.
  lv = 5.
  APPEND lv TO lt.
  CALL FUNCTION 'ZFG_OPT'
    TABLES
      t = lt.
  DESCRIBE TABLE lt LINES ln.
  IF ln = 2.
    WRITE / 'passed table'.
  ENDIF.
