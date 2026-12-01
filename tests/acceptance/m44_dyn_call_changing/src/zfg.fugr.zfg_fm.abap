FUNCTION zf_move CHANGING cs_pt TYPE ty_pt cv_n TYPE i.
  cs_pt-x = cs_pt-x + 1.
  cv_n = cv_n + 10.
ENDFUNCTION.
