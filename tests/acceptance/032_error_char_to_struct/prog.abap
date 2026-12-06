REPORT ztest.
TYPES: BEGIN OF ts,
         a TYPE c LENGTH 3,
         n TYPE i,
       END OF ts.
DATA ls TYPE ts.
START-OF-SELECTION.
  ls = 'abcde'.
