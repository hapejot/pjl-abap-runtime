FUNCTION ZF_ADD .
  IF iv_a < 0.
    RAISE not_found.
  ENDIF.
  ev_sum = iv_a + iv_b.
  cv_x = cv_x + 1.
ENDFUNCTION.
