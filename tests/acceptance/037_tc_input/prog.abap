REPORT ztc_input.

TYPES: BEGIN OF ty_pos,
         matnr TYPE c LENGTH 10,
         menge TYPE i,
       END OF ty_pos.

DATA: gt_pos   TYPE TABLE OF ty_pos,
      gs_pos   TYPE ty_pos,
      ok_code  TYPE sy-ucomm,
      changed  TYPE i.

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
  CALL SCREEN 0100.
  WRITE / changed.

MODULE status_0100 OUTPUT.
  SET PF-STATUS 'STATUS_0100'.
ENDMODULE.

MODULE pos_pbo OUTPUT.
  " Die Zeile steht in gs_pos und wird angezeigt.
ENDMODULE.

MODULE pos_pai INPUT.
  " Die Eingabe der Zeile 2 steht in gs_pos. Die Tabelle selbst bleibt ohne MODIFY unverändert.
  IF gs_pos-matnr = 'XYZ02'.
    changed = changed + 1.
  ENDIF.
ENDMODULE.

MODULE user_command_0100 INPUT.
  ok_code = sy-ucomm.
  CLEAR sy-ucomm.
  LEAVE TO SCREEN 0.
ENDMODULE.
