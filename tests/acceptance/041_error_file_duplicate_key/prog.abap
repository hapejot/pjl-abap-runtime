REPORT ztest.
DATA: ls_flug TYPE zflug,
      lt_flug TYPE TABLE OF zflug.
START-OF-SELECTION.
  ls_flug-carrid = 'LH'.
  ls_flug-connid = '0400'.
  ls_flug-fldate = '20261201'.
  ls_flug-ort = 'HAM'.
  INSERT INTO zflug VALUES ls_flug.
  IF sy-subrc = 4.
    WRITE / 'duplicate single'.
  ENDIF.
  ls_flug-connid = '0403'.
  APPEND ls_flug TO lt_flug.
  ls_flug-connid = '0401'.
  APPEND ls_flug TO lt_flug.
  INSERT zflug FROM TABLE lt_flug.
  WRITE / 'not reached'.
