REPORT ztest.
START-OF-SELECTION.
  DATA lv_datum TYPE d.
  lv_datum = '20240229'.
  CALL FUNCTION 'DATE_CHECK_PLAUSIBILITY' DESTINATION '@ABAPC_RFC_DESTINATION@'
    EXPORTING
      date = lv_datum
    EXCEPTIONS
      plausibility_check_failed = 1
      others = 2.
  IF sy-subrc = 0.
    WRITE / 'plausible'.
  ELSE.
    WRITE / 'not plausible'.
  ENDIF.
