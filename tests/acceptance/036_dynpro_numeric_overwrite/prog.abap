REPORT zoverwrite_numeric.

DATA: fi      TYPE i,
      fp      TYPE ze_betrag,
      ok_code TYPE sy-ucomm.

START-OF-SELECTION.
  fi = 12340.
  fp = 0.
  CALL SCREEN 0100.
  IF fi = 7.
    WRITE / 'int 7'.
  ENDIF.
  IF fp = 1.
    WRITE / 'dec 1'.
  ENDIF.

MODULE status_0100 OUTPUT.
  SET PF-STATUS 'STATUS_0100'.
ENDMODULE.

MODULE user_command_0100 INPUT.
  ok_code = sy-ucomm.
  CLEAR sy-ucomm.
  CASE ok_code.
    WHEN 'BACK'.
      LEAVE TO SCREEN 0.
  ENDCASE.
ENDMODULE.
