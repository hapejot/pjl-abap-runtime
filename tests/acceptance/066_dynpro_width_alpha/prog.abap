REPORT zw_width.

* ZE_ALPHA: ALPHA-Routine, c10. ZE_DATUM: DATS mit DATUM.
DATA: BEGIN OF zs,
        nr  TYPE ze_alpha,
        dat TYPE ze_datum,
      END OF zs.
DATA zc TYPE ze_alpha.

START-OF-SELECTION.
  zs-nr = '123456789'.
  zs-dat = '20261120'.
  CALL SCREEN 0100.
  WRITE / zc.

MODULE status_0100 OUTPUT.
  SET PF-STATUS 'STATUS_0100'.
ENDMODULE.

MODULE user_command_0100 INPUT.
  CASE sy-ucomm.
    WHEN 'BACK'.
      LEAVE SCREEN.
  ENDCASE.
ENDMODULE.
