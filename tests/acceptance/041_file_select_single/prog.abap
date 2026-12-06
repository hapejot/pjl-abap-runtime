REPORT ztest.
DATA ls_flug TYPE zflug.
START-OF-SELECTION.
  SELECT SINGLE * FROM zflug INTO ls_flug WHERE carrid = 'LH' AND connid = '0401'.
  IF sy-subrc = 0.
    WRITE / ls_flug-connid.
  ENDIF.
  IF ls_flug-fldate = '20261202' AND ls_flug-ort = 'FRA'.
    WRITE / 'fields ok'.
  ENDIF.
  SELECT SINGLE * FROM zflug INTO ls_flug WHERE carrid = 'LH' AND connid = '0499'.
  IF sy-subrc = 4.
    WRITE / 'not found'.
  ENDIF.
  SELECT SINGLE * FROM zflug INTO ls_flug WHERE carrid = 'XX' AND connid = '0400'.
  IF sy-subrc = 4.
    WRITE / 'other carrier not found'.
  ENDIF.
