REPORT zt.
* Zuweisung, die der Codegen für den Typ nicht übersetzt: Regeln der Laufzeit (FR-032, Stufe 2, D11 und D13)
DATA dref TYPE REF TO data.
DATA text TYPE string.
FIELD-SYMBOLS <s>.
START-OF-SELECTION.
  CREATE DATA dref TYPE ('STRING').
  ASSIGN dref->* TO <s>.
  <s> = 5.
  CONCATENATE '[' <s> ']' INTO text.
  WRITE text.
  <s> = -17.
  CONCATENATE '[' <s> ']' INTO text.
  WRITE / text.
  <s> = 'abc  '.
  CONCATENATE '[' <s> ']' INTO text.
  WRITE / text.
