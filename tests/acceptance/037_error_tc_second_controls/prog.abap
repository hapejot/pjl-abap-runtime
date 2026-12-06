REPORT ztc_two_controls.

TYPES: BEGIN OF ty_pos,
         matnr TYPE c LENGTH 10,
         menge TYPE i,
       END OF ty_pos.

DATA: gt_pos  TYPE TABLE OF ty_pos,
      gs_pos  TYPE ty_pos,
      ok_code TYPE sy-ucomm.

CONTROLS tc_pos TYPE TABLEVIEW USING SCREEN 0100.
CONTROLS tc_zwei TYPE TABLEVIEW USING SCREEN 0100.

START-OF-SELECTION.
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
  LEAVE TO SCREEN 0.
ENDMODULE.
