REPORT zt.
* ASSIGN dref->* an ein Feldsymbol mit anderem Typ: Laufzeitfehler wie bei ASSIGN (FR-032, Stufe 1)
DATA dref TYPE REF TO data.
FIELD-SYMBOLS <t> TYPE i.
START-OF-SELECTION.
  CREATE DATA dref TYPE ('STRING').
  ASSIGN dref->* TO <t>.
  WRITE 'not reached'.
