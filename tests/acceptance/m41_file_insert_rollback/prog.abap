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
  ROLLBACK WORK.
  SELECT * FROM zflug INTO TABLE lt_flug.
  DESCRIBE TABLE lt_flug LINES lv_n.
  IF lv_n = 4.
    WRITE / 'four rows'.
  ENDIF.
  SELECT SINGLE * FROM zflug INTO ls_flug WHERE carrid = 'BA' AND connid = '0900'.
  IF sy-subrc = 4.
    WRITE / 'insert rolled back'.
  ENDIF.
