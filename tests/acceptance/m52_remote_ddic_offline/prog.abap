REPORT ztest.
* Schnittstelle von DDIF_FIELDINFO_GET und Zeilentyp DFIES aus dem DDIC-Ordner (FR-030, Stufe 1). Der Aufruf
* steht in einem Zweig, der nie läuft. Die Übersetzung braucht kein System.
DATA lv_tab TYPE zrfc_tabname.
DATA lt_dfies TYPE STANDARD TABLE OF dfies.
START-OF-SELECTION.
  lv_tab = 'VBAK'.
  IF 1 = 2.
    CALL FUNCTION 'DDIF_FIELDINFO_GET' DESTINATION 'ABAPC_OFFLINE'
      EXPORTING
        tabname = lv_tab
      TABLES
        dfies_tab = lt_dfies
      EXCEPTIONS
        internal_error = 1
        not_found = 2.
  ENDIF.
  WRITE / 'translated without a system'.
