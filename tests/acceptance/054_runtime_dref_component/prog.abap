REPORT zt.
* Komponente fehlt im referenzierten Datenobjekt: Laufzeitfehler (FR-032, Stufe 2, Teil 4, D22)
DATA dref TYPE REF TO data.
DATA x TYPE i.
START-OF-SELECTION.
  CREATE DATA dref TYPE ('ZT_HEAD').
  x = dref->nope.
  WRITE 'not reached'.
