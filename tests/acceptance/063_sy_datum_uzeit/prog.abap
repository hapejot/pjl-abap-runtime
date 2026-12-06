REPORT zsy_datum_uzeit.
START-OF-SELECTION.
  IF sy-datum IS INITIAL.
    WRITE / 'no date'.
  ELSEIF sy-datum < '20000101'.
    WRITE / 'date too old'.
  ELSE.
    WRITE / 'date ok'.
  ENDIF.
  IF sy-uzeit IS INITIAL.
    WRITE / 'no time'.
  ELSEIF sy-uzeit >= '240000'.
    WRITE / 'time out of range'.
  ELSE.
    WRITE / 'time ok'.
  ENDIF.
