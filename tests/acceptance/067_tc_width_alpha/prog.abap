REPORT ztc_width.

* Spalte mit ALPHA (ze_alpha, c10) und WIDTH 4: die Ausgabe wird abgeschnitten
TYPES: BEGIN OF ty_pos,
         matnr TYPE ze_alpha,
         menge TYPE i,
       END OF ty_pos.

DATA: gt_pos  TYPE TABLE OF ty_pos,
      gs_pos  TYPE ty_pos,
      ok_code TYPE sy-ucomm.

CONTROLS tc_pos TYPE TABLEVIEW USING SCREEN 0100.

START-OF-SELECTION.
  gs_pos-matnr = '123456789'.
  gs_pos-menge = 5.
  APPEND gs_pos TO gt_pos.
  gs_pos-matnr = '42'.
  gs_pos-menge = 12.
  APPEND gs_pos TO gt_pos.
  CALL SCREEN 0100.

MODULE status_0100 OUTPUT.
  SET PF-STATUS 'STATUS_0100'.
ENDMODULE.

MODULE pos_pbo OUTPUT.
ENDMODULE.

MODULE pos_pai INPUT.
ENDMODULE.

MODULE user_command_0100 INPUT.
  ok_code = sy-ucomm.
  CLEAR sy-ucomm.
  IF ok_code = 'BACK'.
    LEAVE TO SCREEN 0.
  ENDIF.
ENDMODULE.
