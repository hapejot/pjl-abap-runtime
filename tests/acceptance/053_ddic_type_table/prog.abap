REPORT ztest.
* Typtabelle des Projekt-DDIC (FR-030, Stufe 3a). Das Programm deklariert nur. Die Beschreibung zur Laufzeit prueft
* der Integrationstest abap-compiler/tests/type_table_tests.rs mit ABAPRT_TYPE_INFO.
DATA ls_head TYPE zt_head.
DATA lt_items TYPE zt_items.
START-OF-SELECTION.
  WRITE / 'type table embedded'.
