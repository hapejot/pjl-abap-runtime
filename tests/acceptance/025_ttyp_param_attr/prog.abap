REPORT ztest.
CLASS lcl DEFINITION.
  PUBLIC SECTION.
    DATA mt TYPE zt_kunden.
    METHODS add IMPORTING it TYPE zt_kunden.
    METHODS show.
ENDCLASS.
CLASS lcl IMPLEMENTATION.
  METHOD add.
    DATA lm TYPE zs.
    LOOP AT it INTO lm.
      APPEND lm TO mt.
    ENDLOOP.
  ENDMETHOD.
  METHOD show.
    DATA lm TYPE zs.
    LOOP AT mt INTO lm.
      WRITE / lm-kunnr.
    ENDLOOP.
  ENDMETHOD.
ENDCLASS.
DATA o TYPE REF TO lcl.
DATA lt TYPE zt_kunden.
DATA ls TYPE zs.
START-OF-SELECTION.
  CREATE OBJECT o.
  ls-kunnr = '001'.
  APPEND ls TO lt.
  ls-kunnr = '002'.
  APPEND ls TO lt.
  o->add( it = lt ).
  o->show( ).
  WRITE / 'fertig'.
