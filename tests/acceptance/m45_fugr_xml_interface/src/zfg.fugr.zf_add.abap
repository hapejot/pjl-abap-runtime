FUNCTION ZF_ADD .
*"--------------------------------------------------------------------
*"*"Local Interface:
*"  IMPORTING
*"     VALUE(IV_A) TYPE  I
*"     VALUE(IV_B) TYPE  I OPTIONAL
*"  EXPORTING
*"     VALUE(EV_SUM) TYPE  I
*"  CHANGING
*"     VALUE(CV_X) TYPE  I
*"  EXCEPTIONS
*"      NOT_FOUND
*"--------------------------------------------------------------------

  IF iv_a < 0.
    RAISE not_found.
  ENDIF.
  ev_sum = iv_a + iv_b.
  cv_x = cv_x + 1.
ENDFUNCTION.
