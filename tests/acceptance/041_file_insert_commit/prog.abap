REPORT ztest.
DATA: ls_flug TYPE zflug,
      lt_flug TYPE TABLE OF zflug.
DATA lv_n TYPE i.
START-OF-SELECTION.
  ls_flug-carrid = 'BA'.
  ls_flug-connid = '0900'.
  ls_flug-fldate = '20261210'.
  ls_flug-ort = 'LHR'.
  INSERT INTO zflug VALUES ls_flug.
  IF sy-subrc = 0.
    WRITE / 'inserted'.
  ENDIF.
  COMMIT WORK.
  SELECT * FROM zflug INTO TABLE lt_flug ORDER BY connid.
  DESCRIBE TABLE lt_flug LINES lv_n.
  IF lv_n = 5.
    WRITE / 'five rows'.
  ENDIF.
  LOOP AT lt_flug INTO ls_flug.
    WRITE / ls_flug-connid.
  ENDLOOP.
