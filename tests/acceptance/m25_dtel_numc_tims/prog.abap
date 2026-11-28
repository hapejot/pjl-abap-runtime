REPORT ztest.
DATA lv_nr TYPE ze_nummer.
DATA lv_t TYPE ze_zeit.
START-OF-SELECTION.
  lv_nr = '0042'.
  lv_t = '123456'.
  WRITE / lv_nr.
  WRITE / lv_t.
