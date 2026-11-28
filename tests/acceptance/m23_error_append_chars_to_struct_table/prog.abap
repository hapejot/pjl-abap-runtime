REPORT ztest.
TYPES: BEGIN OF ty_row,
         name TYPE string,
       END OF ty_row.
DATA lt TYPE STANDARD TABLE OF ty_row WITH EMPTY KEY.
DATA lv TYPE c LENGTH 5.
START-OF-SELECTION.
  lv = 'eins'.
  APPEND lv TO lt.
