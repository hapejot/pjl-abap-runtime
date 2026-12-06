REPORT ztest.
TYPES: BEGIN OF ts,
         a TYPE c LENGTH 3,
         b TYPE c LENGTH 2,
       END OF ts.
DATA ls TYPE ts.
DATA lv_s TYPE string.
START-OF-SELECTION.
  lv_s = 'abcde'.
  ls = lv_s.
