REPORT ztest.
TYPES: BEGIN OF ty_info,
         rfcsysid TYPE c LENGTH 32,
       END OF ty_info.
START-OF-SELECTION.
  DATA ls_info TYPE ty_info.
  CALL FUNCTION 'RFC_SYSTEM_INFO' DESTINATION '@ABAPC_RFC_DESTINATION@'
    IMPORTING
      rfcsi_export = ls_info
    EXCEPTIONS
      others = 1.
  IF sy-subrc = 0 AND ls_info-rfcsysid IS NOT INITIAL.
    WRITE / 'system info ok'.
  ELSE.
    WRITE / 'system info failed'.
  ENDIF.
