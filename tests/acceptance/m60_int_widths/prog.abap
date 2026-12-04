REPORT zt.
DATA: b TYPE int1,
      w TYPE int2,
      l TYPE int8,
      s TYPE i.
START-OF-SELECTION.
  b = 255.
  s = b.
  WRITE / s.
  w = -32768.
  s = w.
  WRITE / s.
  l = 9223372036854775807.
  IF l > 5000000000.
    WRITE / 'big'.
  ENDIF.
  l = l - 9223372036854775806.
  s = l.
  WRITE / s.
