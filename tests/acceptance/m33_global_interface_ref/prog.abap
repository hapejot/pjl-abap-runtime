REPORT zm33_schnittstelle.
DATA li TYPE REF TO zif_form.
DATA lv TYPE i.
START-OF-SELECTION.
  CREATE OBJECT li TYPE zcl_quadrat EXPORTING iv_seite = 4.
  lv = li->flaeche( ).
  IF lv = 16.
    WRITE 'ok'.
  ENDIF.
