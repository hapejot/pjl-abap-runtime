REPORT ztest.
TYPES: BEGIN OF ts,
         a TYPE i,
         b TYPE string,
       END OF ts.
DATA lt TYPE TABLE OF i.
DATA ls TYPE ts.
DATA lines TYPE i.
FORM f CHANGING VALUE(it) TYPE TABLE OF i VALUE(st) TYPE ts.
  APPEND 7 TO it.
  st-a = 5.
  st-b = 'x'.
ENDFORM.
START-OF-SELECTION.
  ls-a = 1.
  ls-b = 'orig'.
  PERFORM f CHANGING lt ls.
  DESCRIBE TABLE lt LINES lines.
  IF lines = 1.
    WRITE / 'table copied back'.
  ENDIF.
  IF ls-a = 5.
    WRITE / 'struct copied back'.
  ENDIF.
