REPORT zm33_statisch_attr.
START-OF-SELECTION.
  zcl_summe=>add( iv = 2 ).
  zcl_summe=>mv_summe = zcl_summe=>mv_summe + 1.
  IF zcl_summe=>mv_summe = 3.
    WRITE 'ok'.
  ENDIF.
