REPORT zt.
* CREATE DATA mit einem Programmtyp ist in Stufe 1 nicht unterstützt (FR-032)
TYPES ty_x TYPE i.
DATA dref TYPE REF TO data.
START-OF-SELECTION.
  CREATE DATA dref TYPE ty_x.
