FUNCTION ZFG_FILL .
  DATA ls_fm TYPE zm47_row.
  ls_fm-kunnr = '001'.
  APPEND ls_fm TO it_rows.
  ls_fm-kunnr = '002'.
  APPEND ls_fm TO it_rows.
  ls_fm-kunnr = '003'.
  APPEND ls_fm TO it_tt.
ENDFUNCTION.
