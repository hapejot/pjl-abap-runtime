REPORT zt.
* Tabellen aus CREATE DATA: TYPE TABLE OF, DDIC-Tabellentyp, LOOP, APPEND, READ, lines( ) (FR-032, Stufe 2, D14 bis D16)
DATA dref TYPE REF TO data.
DATA name TYPE string.
DATA wa TYPE i.
DATA n TYPE i.
FIELD-SYMBOLS <t>.
FIELD-SYMBOLS <r>.
FIELD-SYMBOLS <f>.
START-OF-SELECTION.
  CREATE DATA dref TYPE TABLE OF i.
  ASSIGN dref->* TO <t>.
  APPEND 3 TO <t>.
  wa = 4.
  APPEND wa TO <t>.
  APPEND INITIAL LINE TO <t>.
  n = lines( <t> ).
  WRITE n.
  LOOP AT <t> ASSIGNING <r>.
    <r> = <r> * 10.
  ENDLOOP.
  LOOP AT <t> INTO wa.
    WRITE / wa.
  ENDLOOP.
  READ TABLE <t> INDEX 2 ASSIGNING <r>.
  WRITE / sy-subrc.
  WRITE <r>.
  READ TABLE <t> INDEX 9 ASSIGNING <r>.
  WRITE / sy-subrc.
  name = 'zt_head'.
  CREATE DATA dref TYPE STANDARD TABLE OF (name).
  ASSIGN dref->* TO <t>.
  APPEND INITIAL LINE TO <t>.
  APPEND INITIAL LINE TO <t>.
  LOOP AT <t> ASSIGNING <r>.
    ASSIGN COMPONENT 'NAME' OF STRUCTURE <r> TO <f>.
    <f> = 'Meier'.
  ENDLOOP.
  LOOP AT <t> ASSIGNING <r>.
    ASSIGN COMPONENT 'NAME' OF STRUCTURE <r> TO <f>.
    WRITE / <f>.
    ASSIGN COMPONENT 'NR' OF STRUCTURE <r> TO <f>.
    WRITE <f>.
  ENDLOOP.
  CREATE DATA dref TYPE ('ZT_HEADS').
  ASSIGN dref->* TO <t>.
  APPEND INITIAL LINE TO <t>.
  DESCRIBE TABLE <t> LINES n.
  WRITE / n.
  CLEAR <t>.
  n = lines( <t> ).
  WRITE / n.
