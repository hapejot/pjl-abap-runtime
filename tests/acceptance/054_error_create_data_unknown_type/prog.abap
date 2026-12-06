REPORT zt.
* CREATE DATA mit einem statischen Typnamen, den es nicht gibt: Übersetzungsfehler (FR-032, D4)
DATA dref TYPE REF TO data.
START-OF-SELECTION.
  CREATE DATA dref TYPE ty_nope.
