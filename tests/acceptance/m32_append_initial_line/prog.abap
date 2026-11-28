REPORT ztest.
TYPES: BEGIN OF ts,
         a TYPE c LENGTH 3,
         n TYPE i,
       END OF ts.
DATA t TYPE TABLE OF i.
DATA td TYPE TABLE OF d.
DATA tsx TYPE TABLE OF ts.
DATA lv TYPE i.
DATA wd TYPE d.
DATA wa TYPE ts.
START-OF-SELECTION.
  APPEND INITIAL LINE TO t.
  APPEND 7 TO t.
  APPEND INITIAL LINE TO t.
  DESCRIBE TABLE t LINES lv.
  IF lv = 3.
    WRITE / 'three lines'.
  ENDIF.
  LOOP AT t INTO lv.
    IF lv = 0.
      WRITE / 'zero'.
    ELSE.
      WRITE / 'value'.
    ENDIF.
  ENDLOOP.
  APPEND INITIAL LINE TO td.
  LOOP AT td INTO wd.
    IF wd = '00000000'.
      WRITE / 'date initial'.
    ENDIF.
  ENDLOOP.
  APPEND INITIAL LINE TO tsx.
  LOOP AT tsx INTO wa.
    IF wa-a IS INITIAL.
      WRITE / 'char initial'.
    ENDIF.
    IF wa-n = 0.
      WRITE / 'int initial'.
    ENDIF.
  ENDLOOP.
