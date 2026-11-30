REPORT ztest.
TYPES: BEGIN OF ts,
         code TYPE n LENGTH 4,
       END OF ts.
DATA tab TYPE TABLE OF ts.
DATA wa TYPE ts.
START-OF-SELECTION.
  APPEND INITIAL LINE TO tab.
  LOOP AT tab INTO wa.
    IF wa-code IS INITIAL.
      WRITE / 'row initial'.
    ENDIF.
    IF wa-code = '0000'.
      WRITE / 'row zeros'.
    ENDIF.
  ENDLOOP.
