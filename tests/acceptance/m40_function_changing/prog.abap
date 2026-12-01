REPORT ztest.
TYPES: BEGIN OF ty_pt,
         x TYPE i,
         y TYPE i,
       END OF ty_pt.
FUNCTION zf_move CHANGING cs_pt TYPE ty_pt cv_n TYPE i.
  cs_pt-x = cs_pt-x + 1.
  cv_n = cv_n + 10.
ENDFUNCTION.
DATA ls_pt TYPE ty_pt.
DATA lv_n TYPE i.
START-OF-SELECTION.
  ls_pt-x = 1.
  ls_pt-y = 7.
  lv_n = 5.
  CALL FUNCTION 'ZF_MOVE' CHANGING cs_pt = ls_pt cv_n = lv_n.
  IF ls_pt-x = 2.
    WRITE / 'x ok'.
  ENDIF.
  IF ls_pt-y = 7.
    WRITE / 'y unchanged'.
  ENDIF.
  IF lv_n = 15.
    WRITE / 'n ok'.
  ENDIF.
