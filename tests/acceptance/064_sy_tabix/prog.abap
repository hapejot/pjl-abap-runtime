REPORT ztabix.
DATA t TYPE TABLE OF i.
DATA wa TYPE i.
FIELD-SYMBOLS <x> TYPE i.
START-OF-SELECTION.
  " APPEND setzt SY-TABIX auf die Zeile der zuletzt angehängten Zeile
  wa = 10.
  APPEND wa TO t.
  wa = 20.
  APPEND wa TO t.
  WRITE / sy-tabix.
  " LOOP: SY-TABIX ist im Schleifenkörper der Zeilenindex, nach ENDLOOP wieder der Wert davor
  LOOP AT t INTO wa.
    WRITE / sy-tabix.
  ENDLOOP.
  WRITE / sy-tabix.
  " READ TABLE ... INDEX: SY-TABIX ist die gelesene Zeile
  READ TABLE t ASSIGNING <x> INDEX 1.
  WRITE / sy-tabix.
