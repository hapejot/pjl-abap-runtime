* ---------------------------------------------------------------
* Mock fuer lif_dao_konto (Testhilfe).
*
* WICHTIG: Diese Datei wird vom Programm poc-finance/prog.abap NICHT verwendet und darf dort nicht eingebunden werden.
* Sie wartet auf ABAP Unit (FOR TESTING), das abapc noch nicht kennt. Erst dann wird sie zusammen mit einem
* Testfall uebersetzt, der einen Service mit diesem Mock aufbaut.
*
* Voraussetzung: Struktur zkonto (DDIC, Verzeichnis ddic/) und INTERFACE lif_dao_konto aus prog.abap (gleicher Vertrag).
* Die Daten liegen in mt_konten. read_all liefert sie in Reihenfolge der Kontonummer, wie der echte DAO
* (ORDER BY konto). add haengt an und sortiert nicht; der Testfall fuegt sortiert ein.
* ---------------------------------------------------------------
CLASS lcl_dao_konto_mock DEFINITION.
  PUBLIC SECTION.
    INTERFACES lif_dao_konto.
    DATA mt_konten TYPE TABLE OF zkonto.
    METHODS add
      IMPORTING is_konto TYPE zkonto.
ENDCLASS.

CLASS lcl_dao_konto_mock IMPLEMENTATION.
  METHOD add.
    APPEND is_konto TO mt_konten.
  ENDMETHOD.

  METHOD lif_dao_konto~read.
    DATA ls_konto TYPE zkonto.
    ev_found = ' '.
    LOOP AT mt_konten INTO ls_konto.
      IF ls_konto-konto = iv_konto.
        es_konto = ls_konto.
        ev_found = 'X'.
      ENDIF.
    ENDLOOP.
  ENDMETHOD.

  METHOD lif_dao_konto~read_all.
    et_konten = mt_konten.
  ENDMETHOD.

  METHOD lif_dao_konto~insert.
    DATA ls_konto TYPE zkonto.
    ev_ok = 'X'.
    LOOP AT mt_konten INTO ls_konto.
      IF ls_konto-konto = is_konto-konto.
        ev_ok = ' '.
      ENDIF.
    ENDLOOP.
    IF ev_ok = 'X'.
      APPEND is_konto TO mt_konten.
    ENDIF.
  ENDMETHOD.

  METHOD lif_dao_konto~update.
    DATA lt_neu TYPE TABLE OF zkonto.
    DATA ls_konto TYPE zkonto.
    ev_ok = ' '.
    LOOP AT mt_konten INTO ls_konto.
      IF ls_konto-konto = is_konto-konto.
        ls_konto = is_konto.
        ev_ok = 'X'.
      ENDIF.
      APPEND ls_konto TO lt_neu.
    ENDLOOP.
    mt_konten = lt_neu.
  ENDMETHOD.

  METHOD lif_dao_konto~delete.
    DATA lt_neu TYPE TABLE OF zkonto.
    DATA ls_konto TYPE zkonto.
    ev_ok = ' '.
    LOOP AT mt_konten INTO ls_konto.
      IF ls_konto-konto = iv_konto.
        ev_ok = 'X'.
      ELSE.
        APPEND ls_konto TO lt_neu.
      ENDIF.
    ENDLOOP.
    mt_konten = lt_neu.
  ENDMETHOD.
ENDCLASS.
