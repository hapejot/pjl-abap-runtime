REPORT zbetrag_dec.

DATA: fsoll   TYPE ze_betrag,
      fhaben  TYPE ze_betrag,
      ok_code TYPE sy-ucomm.

START-OF-SELECTION.
  CALL SCREEN 0100.
  IF fhaben = 12.
    WRITE / 'haben ok'.
  ENDIF.
  IF fsoll = 0.
    WRITE / 'soll null'.
  ENDIF.

MODULE status_0100 OUTPUT.
  SET PF-STATUS 'STATUS_0100'.
  fhaben = 12.
ENDMODULE.

MODULE user_command_0100 INPUT.
  ok_code = sy-ucomm.
  CLEAR sy-ucomm.
  CASE ok_code.
    WHEN 'BACK'.
      LEAVE TO SCREEN 0.
  ENDCASE.
ENDMODULE.

MODULE exit_0100 INPUT.
  LEAVE PROGRAM.
ENDMODULE.
