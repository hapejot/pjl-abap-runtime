REPORT zt.
* Zugriff über eine initiale Datenreferenz: Laufzeitfehler DATREF_NOT_ASSIGNED (FR-032, Stufe 2, Teil 4, D21)
DATA dref TYPE REF TO data.
DATA x TYPE i.
START-OF-SELECTION.
  x = dref->* + 1.
  WRITE 'not reached'.
