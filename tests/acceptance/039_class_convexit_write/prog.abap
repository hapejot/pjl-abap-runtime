REPORT zgjahr_conv.

CLASS lcl_conv_gjahr DEFINITION.
  PUBLIC SECTION.
    CLASS-METHODS output IMPORTING iv_intern TYPE ze_gjahr RETURNING VALUE(rv_anzeige) TYPE c LENGTH 4.
    CLASS-METHODS input IMPORTING iv_anzeige TYPE c LENGTH 4 RETURNING VALUE(rv_intern) TYPE ze_gjahr.
ENDCLASS.
CLASS lcl_conv_gjahr IMPLEMENTATION.
  METHOD output.
    DATA lv_off TYPE i.
    DATA lv_len TYPE i.
    lv_off = 0.
    WHILE lv_off < 3.
      IF iv_intern+lv_off(1) = '0'.
        lv_off = lv_off + 1.
      ELSE.
        EXIT.
      ENDIF.
    ENDWHILE.
    lv_len = 4 - lv_off.
    rv_anzeige = iv_intern+lv_off(lv_len).
  ENDMETHOD.
  METHOD input.
    DATA lv_len TYPE i.
    lv_len = 0.
    WHILE lv_len < 4.
      IF iv_anzeige+lv_len(1) = ' '.
        EXIT.
      ENDIF.
      lv_len = lv_len + 1.
    ENDWHILE.
    rv_intern = '0000'.
    IF lv_len = 1.
      rv_intern+3(1) = iv_anzeige+0(1).
    ELSEIF lv_len = 2.
      rv_intern+2(2) = iv_anzeige+0(2).
    ELSEIF lv_len = 3.
      rv_intern+1(3) = iv_anzeige+0(3).
    ELSEIF lv_len = 4.
      rv_intern = iv_anzeige.
    ENDIF.
  ENDMETHOD.
ENDCLASS.

DATA lv_jahr TYPE ze_gjahr.

START-OF-SELECTION.
  lv_jahr = '0042'.
  WRITE / lv_jahr.
  lv_jahr = '0000'.
  WRITE / lv_jahr.
