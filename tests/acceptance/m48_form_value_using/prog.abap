REPORT ztest.
DATA lv TYPE i.
FORM f USING VALUE(x) TYPE i.
  x = x + 1.
  IF x = 6.
    WRITE / 'copy changed'.
  ENDIF.
ENDFORM.
START-OF-SELECTION.
  lv = 5.
  PERFORM f USING lv.
  IF lv = 5.
    WRITE / 'caller unchanged'.
  ENDIF.
