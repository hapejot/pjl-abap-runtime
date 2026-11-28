REPORT ztest.
TYPES: BEGIN OF ts,
         k TYPE i,
         d TYPE d,
       END OF ts.
CLASS lcl DEFINITION.
  PUBLIC SECTION.
    DATA d TYPE d.
ENDCLASS.
CLASS lcl IMPLEMENTATION.
ENDCLASS.
DATA o TYPE REF TO lcl.
DATA s TYPE ts.
DATA t TYPE TABLE OF ts.
DATA wa TYPE ts.
START-OF-SELECTION.
  CREATE OBJECT o.
  IF s-d IS INITIAL.
    WRITE / 'struct'.
  ENDIF.
  IF o->d IS INITIAL.
    WRITE / 'attr'.
  ENDIF.
  wa-k = 1.
  APPEND wa TO t.
  LOOP AT t INTO wa.
    IF wa-d IS INITIAL.
      WRITE / 'row'.
    ENDIF.
  ENDLOOP.
