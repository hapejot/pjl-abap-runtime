REPORT ztest.
DATA itab TYPE i OCCURS 0.
DATA lv TYPE i.
APPEND 4 TO itab.
APPEND 7 TO itab.
LOOP AT itab INTO lv.
  WRITE / lv.
ENDLOOP.
