REPORT ztest.
START-OF-SELECTION.
  DATA lv_datum TYPE d.
  lv_datum = '20240230'.
  CALL FUNCTION 'DATE_CHECK_PLAUSIBILITY' DESTINATION '@ABAPC_RFC_DESTINATION@'
    EXPORTING
      date = lv_datum
    EXCEPTIONS
      plausibility_check_failed = 1
      others = 2.
  CASE sy-subrc.
    WHEN 0.
      WRITE / 'no exception'.
    WHEN 1.
      WRITE / 'plausibility check failed'.
    WHEN OTHERS.
      WRITE / 'other exception'.
  ENDCASE.
