REPORT ztest.
DATA lt_rows TYPE STANDARD TABLE OF zm47_row.
DATA lt_tt TYPE zm47_tt.
DATA ls TYPE zm47_row.
START-OF-SELECTION.
  CALL FUNCTION 'ZFG_FILL'
    TABLES
      it_rows = lt_rows
      it_tt = lt_tt.
  LOOP AT lt_rows INTO ls.
    WRITE / ls-kunnr.
  ENDLOOP.
  LOOP AT lt_tt INTO ls.
    WRITE / ls-kunnr.
  ENDLOOP.
  WRITE / 'done'.
