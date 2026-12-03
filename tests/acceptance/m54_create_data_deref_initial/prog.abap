REPORT zt.
* ASSIGN dref->* mit initialer Referenz: SY-SUBRC 4, das Feldsymbol bleibt (FR-032, Annahme A2)
DATA dref TYPE REF TO data.
DATA x TYPE i.
FIELD-SYMBOLS <v>.
START-OF-SELECTION.
  x = 5.
  ASSIGN x TO <v>.
  ASSIGN dref->* TO <v>.
  WRITE sy-subrc.
  WRITE / <v>.
