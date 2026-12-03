REPORT ztest.
* Der Zeilentyp DFIES fehlt im DDIC-Ordner (keine dfies.tabl.xml). Der Übersetzer meldet den Typ und die Datei.
TYPES: BEGIN OF ty_row,
         tabname TYPE c LENGTH 30,
       END OF ty_row.
DATA lv_tab TYPE zrfc_tabname.
DATA lt_rows TYPE STANDARD TABLE OF ty_row.
START-OF-SELECTION.
  lv_tab = 'VBAK'.
  IF 1 = 2.
    CALL FUNCTION 'DDIF_FIELDINFO_GET' DESTINATION 'ABAPC_OFFLINE'
      EXPORTING
        tabname = lv_tab
      TABLES
        dfies_tab = lt_rows
      EXCEPTIONS
        internal_error = 1
        not_found = 2.
  ENDIF.
  WRITE / 'not translated'.
