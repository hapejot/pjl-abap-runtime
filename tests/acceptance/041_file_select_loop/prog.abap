REPORT ztest.
DATA ls_flug TYPE zflug.
START-OF-SELECTION.
  SELECT * FROM zflug INTO ls_flug WHERE carrid = 'LH' ORDER BY connid DESCENDING.
    IF sy-dbcnt = 1.
      WRITE / 'first'.
    ENDIF.
    WRITE / ls_flug-connid.
  ENDSELECT.
  IF sy-subrc = 0.
    WRITE / 'after loop'.
  ENDIF.
  SELECT * FROM zflug INTO ls_flug WHERE carrid = 'XX'.
    WRITE / 'never'.
  ENDSELECT.
  IF sy-subrc = 4.
    WRITE / 'empty loop'.
  ENDIF.
  SELECT * FROM zflug INTO ls_flug WHERE connid BETWEEN '0400' AND '0401' ORDER BY connid.
    WRITE / ls_flug-connid.
  ENDSELECT.
