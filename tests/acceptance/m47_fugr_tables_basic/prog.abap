REPORT ztest.
DATA lt TYPE STANDARD TABLE OF i.
DATA lv TYPE i.
DATA lsum TYPE i.
DATA ln TYPE i.
START-OF-SELECTION.
  CALL FUNCTION 'ZFG_FILL'
    TABLES
      t = lt.
  DESCRIBE TABLE lt LINES ln.
  IF ln = 2.
    WRITE / 'two rows'.
  ENDIF.
  LOOP AT lt INTO lv.
    lsum = lsum + lv.
  ENDLOOP.
  IF lsum = 3.
    WRITE / 'sum ok'.
  ENDIF.
  WRITE / 'done'.
