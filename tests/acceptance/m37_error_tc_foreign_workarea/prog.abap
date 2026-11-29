REPORT ztc_foreign.

TYPES: BEGIN OF ty_pos,
         matnr TYPE c LENGTH 10,
         menge TYPE i,
       END OF ty_pos.
TYPES: BEGIN OF ty_other,
         kunnr TYPE c LENGTH 10,
       END OF ty_other.

DATA: gt_pos   TYPE TABLE OF ty_pos,
      gs_pos   TYPE ty_pos,
      gs_other TYPE ty_other,
      ok_code  TYPE sy-ucomm.

CONTROLS tc_pos TYPE TABLEVIEW USING SCREEN 0100.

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
