* ---------------------------------------------------------------
* Mock fuer lif_dao_buchung (Testhilfe).
*
* WICHTIG: Diese Datei wird vom Programm poc-finance/prog.abap NICHT verwendet und darf dort nicht eingebunden werden.
* Sie wartet auf ABAP Unit (FOR TESTING), das abapc noch nicht kennt. Erst dann wird sie zusammen mit einem
* Testfall uebersetzt, der einen Service mit diesem Mock aufbaut.
*
* Voraussetzung: Struktur zbuchung (DDIC, Verzeichnis ddic/) und INTERFACE lif_dao_buchung aus prog.abap (gleicher Vertrag).
* Die Daten liegen in mt_buchungen. read_all_for liefert in Einfuegereihenfolge; der echte DAO sortiert nach
* Datum und Belegnummer. Der Testfall fuegt deshalb in dieser Reihenfolge ein.
* ---------------------------------------------------------------
CLASS lcl_dao_buchung_mock DEFINITION.
  PUBLIC SECTION.
    INTERFACES lif_dao_buchung.
    DATA mt_buchungen TYPE TABLE OF zbuchung.
    METHODS add
      IMPORTING is_buchung TYPE zbuchung.
ENDCLASS.

CLASS lcl_dao_buchung_mock IMPLEMENTATION.
  METHOD add.
    APPEND is_buchung TO mt_buchungen.
  ENDMETHOD.

  METHOD lif_dao_buchung~read.
    DATA ls_buchung TYPE zbuchung.
    ev_found = ' '.
    LOOP AT mt_buchungen INTO ls_buchung.
      IF ls_buchung-belegnr = iv_belegnr.
        es_buchung = ls_buchung.
        ev_found = 'X'.
      ENDIF.
    ENDLOOP.
  ENDMETHOD.

  METHOD lif_dao_buchung~read_last.
    DATA ls_buchung TYPE zbuchung.
    ev_found = ' '.
    LOOP AT mt_buchungen INTO ls_buchung.
      IF ev_found = ' ' OR ls_buchung-belegnr > es_buchung-belegnr.
        es_buchung = ls_buchung.
        ev_found = 'X'.
      ENDIF.
    ENDLOOP.
  ENDMETHOD.

  METHOD lif_dao_buchung~read_all_for.
    DATA ls_buchung TYPE zbuchung.
    LOOP AT mt_buchungen INTO ls_buchung.
      IF ls_buchung-soll = iv_konto OR ls_buchung-haben = iv_konto.
        APPEND ls_buchung TO et_buchungen.
      ENDIF.
    ENDLOOP.
  ENDMETHOD.

  METHOD lif_dao_buchung~insert.
    DATA ls_buchung TYPE zbuchung.
    ev_ok = 'X'.
    LOOP AT mt_buchungen INTO ls_buchung.
      IF ls_buchung-belegnr = is_buchung-belegnr.
        ev_ok = ' '.
      ENDIF.
    ENDLOOP.
    IF ev_ok = 'X'.
      APPEND is_buchung TO mt_buchungen.
    ENDIF.
  ENDMETHOD.
ENDCLASS.
