REPORT ztc_scroll.

TYPES: BEGIN OF ty_pos,
         matnr TYPE c LENGTH 10,
         menge TYPE i,
       END OF ty_pos.

DATA: gt_pos  TYPE TABLE OF ty_pos,
      gs_pos  TYPE ty_pos,
      ok_code TYPE sy-ucomm,
      loopc   TYPE i.

CONTROLS tc_pos TYPE TABLEVIEW USING SCREEN 0100.

START-OF-SELECTION.
  gs_pos-matnr = 'M-001'.
  gs_pos-menge = 10.
  APPEND gs_pos TO gt_pos.
  gs_pos-matnr = 'M-002'.
  gs_pos-menge = 20.
  APPEND gs_pos TO gt_pos.
  gs_pos-matnr = 'M-003'.
  gs_pos-menge = 30.
  APPEND gs_pos TO gt_pos.
  gs_pos-matnr = 'M-004'.
  gs_pos-menge = 40.
  APPEND gs_pos TO gt_pos.
  gs_pos-matnr = 'M-005'.
  gs_pos-menge = 50.
  APPEND gs_pos TO gt_pos.
  gs_pos-matnr = 'M-006'.
  gs_pos-menge = 60.
  APPEND gs_pos TO gt_pos.
  CALL SCREEN 0100.
  WRITE / loopc.
  WRITE / tc_pos-top_line.
  WRITE / tc_pos-lines.

MODULE status_0100 OUTPUT.
  SET PF-STATUS 'STATUS_0100'.
ENDMODULE.

MODULE pos_pbo OUTPUT.
  " SY-LOOPC ist die Zahl der sichtbaren Zeilen.
  loopc = sy-loopc.
ENDMODULE.

MODULE pos_pai INPUT.
  " Die Eingaben der Zeile stehen in gs_pos.
ENDMODULE.

MODULE user_command_0100 INPUT.
  ok_code = sy-ucomm.
  CLEAR sy-ucomm.
  IF ok_code = 'BACK'.
    LEAVE TO SCREEN 0.
  ENDIF.
ENDMODULE.
