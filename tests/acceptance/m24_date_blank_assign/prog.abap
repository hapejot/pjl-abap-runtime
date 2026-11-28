REPORT ztest.
DATA d TYPE d.
DATA s TYPE c LENGTH 8.
START-OF-SELECTION.
  d = '20261120'.
  s = '        '.
  d = s.
  IF d IS INITIAL.
    WRITE / 'initial'.
  ENDIF.
  d = '2026 1120'.
  IF d IS INITIAL.
    WRITE / 'inside'.
  ENDIF.
  WRITE / d.
