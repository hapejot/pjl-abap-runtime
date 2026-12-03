REPORT zt.
* Unbekannter Typname ohne TRY: CX_SY_CREATE_DATA_ERROR bleibt ungefangen (FR-032, Stufe 1)
DATA dref TYPE REF TO data.
START-OF-SELECTION.
  CREATE DATA dref TYPE ('ZZ_NONE').
  WRITE 'not reached'.
