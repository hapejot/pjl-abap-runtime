REPORT ztest.
DATA lv TYPE i.
FORM f CHANGING VALUE(x) TYPE i.
  x = x + 1.
ENDFORM.
START-OF-SELECTION.
  lv = 5.
  PERFORM f CHANGING lv.
  IF lv = 6.
    WRITE / 'caller changed'.
  ENDIF.
