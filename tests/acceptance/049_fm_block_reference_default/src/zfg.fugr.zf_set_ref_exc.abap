FUNCTION ZF_SET_REF_EXC .
*"--------------------------------------------------------------------
*"*"Local Interface:
*"  EXPORTING
*"     REFERENCE(EV_X) TYPE  I
*"  EXCEPTIONS
*"      KLEIN
*"--------------------------------------------------------------------

  ev_x = 99.
  RAISE klein.
ENDFUNCTION.
