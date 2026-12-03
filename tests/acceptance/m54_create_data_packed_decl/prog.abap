REPORT zt.
* p LENGTH n DECIMALS d in DATA: gepackte Zahl mit Stellen 2·Länge−1, Standard 8 Bytes / 0 Nachkommastellen (FR-032 Stufe 2, Teil 5)
DATA p1 TYPE p LENGTH 6 DECIMALS 2.
DATA p2 TYPE p DECIMALS 1.
DATA p3 TYPE p.
DATA i TYPE i.
START-OF-SELECTION.
  i = 5.
  p1 = i.
  WRITE / p1.
  p1 = p1 * 2.
  WRITE / p1.
  p2 = i.
  WRITE / p2.
  p3 = 7.
  WRITE / p3.
  IF p1 = 10.
    WRITE / 'ten'.
  ENDIF.
