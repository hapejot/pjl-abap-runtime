REPORT zt.
* Datenreferenzen: dref->*, dref->komp, <fs>-komp, dref2 = dref, GET REFERENCE, REF #( ), IS BOUND, CX_ROOT
* (FR-032, Stufe 2, Teil 4, D20 bis D24)
TYPES: BEGIN OF ty_s,
         a TYPE i,
         b TYPE c LENGTH 5,
       END OF ty_s.
DATA dref TYPE REF TO data.
DATA dref2 TYPE REF TO data.
DATA x TYPE i.
DATA s TYPE ty_s.
DATA name TYPE string.
FIELD-SYMBOLS <r>.
START-OF-SELECTION.
  IF dref IS INITIAL.
    WRITE / 'initial'.
  ENDIF.
  IF dref IS NOT BOUND.
    WRITE / 'not bound'.
  ENDIF.
  CREATE DATA dref TYPE i.
  dref->* = 41.
  x = dref->* + 1.
  WRITE / x.
  IF dref IS BOUND.
    WRITE / 'bound'.
  ENDIF.
  dref2 = dref.
  dref2->* = 7.
  WRITE / dref->*.
  CREATE DATA dref TYPE ty_s.
  dref->a = 5.
  dref->b = 'abc'.
  x = dref->a * dref->a.
  WRITE / x.
  WRITE / dref->b.
  ASSIGN dref->* TO <r>.
  <r>-a = <r>-a + 1.
  WRITE / dref->a.
  s-a = 3.
  s-b = 'xyz'.
  GET REFERENCE OF s INTO dref.
  dref->a = 30.
  WRITE / s-a.
  WRITE / dref->b.
  dref = REF #( x ).
  dref->* = 99.
  WRITE / x.
  name = 'zt_head'.
  CREATE DATA dref TYPE (name).
  dref->name = 'Meier'.
  dref->zaehler = 12.
  WRITE / dref->name.
  WRITE / dref->zaehler.
  dref->nr = 12.
  WRITE / dref->nr.
  IF dref->zaehler = 12.
    WRITE / 'equal'.
  ENDIF.
  CLEAR dref.
  IF dref IS INITIAL.
    WRITE / 'cleared'.
  ENDIF.
  TRY.
      CREATE DATA dref TYPE ('ZT_NOPE').
    CATCH cx_root.
      WRITE / 'caught'.
  ENDTRY.
