REPORT ztest.
* Der Parameter TABNAM gibt es nicht. Die Meldung kommt aus der Schnittstelle im DDIC-Ordner.
DATA lv_tab TYPE zrfc_tabname.
DATA lt_dfies TYPE STANDARD TABLE OF dfies.
START-OF-SELECTION.
  lv_tab = 'VBAK'.
  IF 1 = 2.
    CALL FUNCTION 'DDIF_FIELDINFO_GET' DESTINATION 'ABAPC_OFFLINE'
      EXPORTING
        tabnam = lv_tab
      TABLES
        dfies_tab = lt_dfies.
  ENDIF.
  WRITE / 'not translated'.
