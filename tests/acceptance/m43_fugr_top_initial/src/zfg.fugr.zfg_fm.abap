FUNCTION zf_initial EXPORTING ev_count TYPE i ev_blank TYPE c.
  ev_count = gv_count.
  IF gv_name IS INITIAL.
    ev_blank = 'X'.
  ENDIF.
ENDFUNCTION.
