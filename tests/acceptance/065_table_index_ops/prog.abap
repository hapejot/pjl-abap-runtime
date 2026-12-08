REPORT ztabidx.
DATA t TYPE TABLE OF i.
DATA wa TYPE i.
DATA x TYPE i.
START-OF-SELECTION.
  wa = 1.
  APPEND wa TO t.
  wa = 2.
  APPEND wa TO t.
  wa = 3.
  APPEND wa TO t.
  " t = [1, 2, 3]
  DELETE t INDEX 2.
  WRITE / sy-subrc.
  " Zeile 5 gibt es nicht: SY-SUBRC 4
  DELETE t INDEX 5.
  WRITE / sy-subrc.
  " t = [1, 3]; Einfügen vor Position 1
  wa = 7.
  INSERT wa INTO t INDEX 1.
  WRITE / sy-tabix.
  WRITE / sy-subrc.
  " t = [7, 1, 3]; Zeile 3 ersetzen
  wa = 9.
  MODIFY t FROM wa INDEX 3.
  WRITE / sy-subrc.
  LOOP AT t INTO x.
    WRITE / x.
  ENDLOOP.
  " READ TABLE ... INDEX ... INTO: Zeile 2 ist 1
  READ TABLE t INDEX 2 INTO x.
  WRITE / x.
  WRITE / sy-subrc.
  WRITE / sy-tabix.
  " Zeile 9 gibt es nicht: x bleibt unverändert, SY-TABIX bleibt
  x = 42.
  READ TABLE t INDEX 9 INTO x.
  WRITE / sy-subrc.
  WRITE / x.
  WRITE / sy-tabix.
  " Anfügen über INSERT an Position Zeilenzahl + 1 ist gültig
  wa = 9.
  INSERT wa INTO t INDEX 4.
  WRITE / sy-subrc.
  WRITE / sy-tabix.
  " Position 9 gibt es nicht
  MODIFY t FROM wa INDEX 9.
  WRITE / sy-subrc.
