REPORT ztest.
DATA lv_guid TYPE ze_guid16.
DATA lv_b TYPE x LENGTH 4.
START-OF-SELECTION.
  IF lv_guid IS INITIAL.
    WRITE / 'initial'.
  ENDIF.
  lv_guid = X'0102'.
  WRITE / lv_guid.
  lv_b = lv_guid.
  WRITE / lv_b.
  CLEAR lv_guid.
  IF lv_guid IS INITIAL.
    WRITE / 'cleared'.
  ENDIF.
