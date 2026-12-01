FUNCTION ZF_SET_VALUE_EXC .
*"--------------------------------------------------------------------
*"*"Local Interface:
*"  EXPORTING
*"     VALUE(EV_X) TYPE  I
*"  EXCEPTIONS
*"      KLEIN
*"--------------------------------------------------------------------

  ev_x = 99.
  RAISE klein.
ENDFUNCTION.
