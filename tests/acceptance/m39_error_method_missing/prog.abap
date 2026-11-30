REPORT zgjahr_fehlt_methode.

CLASS lcl_conv_gjahr DEFINITION.
  PUBLIC SECTION.
    CLASS-METHODS output IMPORTING iv_intern TYPE ze_gjahr RETURNING VALUE(rv_anzeige) TYPE c LENGTH 4.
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
ENDCLASS.

DATA lv_jahr TYPE ze_gjahr.
