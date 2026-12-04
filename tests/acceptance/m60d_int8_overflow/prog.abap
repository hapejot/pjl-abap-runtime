REPORT zt.
DATA l TYPE int8.
START-OF-SELECTION.
  l = 9223372036854775807.
  l = l + 1.
  WRITE 'unreachable'.
