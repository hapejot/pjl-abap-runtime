REPORT zt.
DATA: x2 TYPE x LENGTH 2,
      x4 TYPE x LENGTH 4,
      xs TYPE xstring.
START-OF-SELECTION.
  IF x2 IS INITIAL.
    WRITE / 'initial'.
  ENDIF.
  x2 = X'FF01'.
  WRITE / x2.
  x4 = x2.
  WRITE / x4.
  x2 = X'AABBCC'.
  WRITE / x2.
  xs = x4.
  WRITE / xs.
  IF xs IS INITIAL.
    WRITE / 'empty'.
  ENDIF.
  CLEAR xs.
  IF xs IS INITIAL.
    WRITE / 'cleared'.
  ENDIF.
  IF x2 = X'AABB'.
    WRITE / 'equal'.
  ENDIF.
  WRITE / xstrlen( xs ).
  WRITE / xstrlen( x4 ).
