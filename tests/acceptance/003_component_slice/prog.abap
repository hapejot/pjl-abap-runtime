REPORT ztest.
DATA lx_sy TYPE syst.
DATA lv_off TYPE i VALUE 3.
DATA lv_txt TYPE c LENGTH 6.
START-OF-SELECTION.
  lx_sy-arg0 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'.
  lx_sy-datum = '20261206'.
  lv_txt = 'abcdef'.
  WRITE lx_sy-arg0(5).
  WRITE / lx_sy-arg0+3(4).
  WRITE / lx_sy-datum(4).
  WRITE / lx_sy-datum+4(2).
  WRITE / lx_sy-arg0+lv_off(2).
  WRITE / lv_txt(2).
