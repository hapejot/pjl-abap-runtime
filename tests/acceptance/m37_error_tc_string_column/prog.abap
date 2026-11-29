REPORT ztc_string.

TYPES: BEGIN OF ty_s,
         txt TYPE string,
       END OF ty_s.

DATA: gt_s    TYPE TABLE OF ty_s,
      gs_s    TYPE ty_s,
      ok_code TYPE sy-ucomm.

CONTROLS tc_s TYPE TABLEVIEW USING SCREEN 0100.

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
