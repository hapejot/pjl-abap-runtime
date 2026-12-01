FUNCTION zf_inc.
  gv_count = gv_count + 1.
ENDFUNCTION.

FUNCTION zf_get EXPORTING ev_count TYPE i.
  ev_count = gv_count.
ENDFUNCTION.
