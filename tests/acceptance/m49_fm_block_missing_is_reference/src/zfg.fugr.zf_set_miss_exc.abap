FUNCTION ZF_SET_MISS_EXC EXPORTING VALUE(EV_X) TYPE I EV_Y TYPE I EXCEPTIONS KLEIN.
*"--------------------------------------------------------------------
*"*"Local Interface:
*"  EXPORTING
*"     REFERENCE(EV_Y) TYPE  I
*"  EXCEPTIONS
*"      KLEIN
*"--------------------------------------------------------------------

  ev_x = 99.
  RAISE klein.
ENDFUNCTION.
