REPORT zfin.

* Finanz-Demo: Sachkonten und Buchungen. Konten und Buchungen liegen in der Datenbank (db.sql).
* Typen kommen aus dem DDIC (Verzeichnis ddic/, abapc --ddic). Details: README.md.

* Maske: Zustand der Dynpros 0100 (Konto) und 0200 (Buchung). Die Dynpro-Felder (unten) sind nur die Brücke dorthin.
TYPES: BEGIN OF ty_maske,
         konto       TYPE ze_konto,
         bezeichnung TYPE ze_kbez,
         kontoart    TYPE ze_kart,
         anzahl      TYPE i,
         soll        TYPE ze_betrag,
         haben       TYPE ze_betrag,
         saldo       TYPE ze_betrag,
         info        TYPE c LENGTH 70,
         belegnr     TYPE ze_belegnr,
         buchdat     TYPE ze_buchdat,
         btext       TYPE ze_btext,
         bsoll       TYPE ze_konto,
         bhaben      TYPE ze_konto,
         betrag      TYPE ze_betrag,
         bpos        TYPE c LENGTH 20,
         frage       TYPE c LENGTH 56,
       END OF ty_maske.

* Eine Zeile der Kontoseite (Tabellenkontrolle in Dynpro 0400). Der Buchungstext ist auf 20 Zeichen gekürzt,
* damit die Tabelle in 80 Spalten passt. Betrag und Saldo sind aus Sicht des Kontos: Soll positiv, Haben negativ.
TYPES: BEGIN OF ty_kzeile,
         buchdat TYPE ze_buchdat,
         belegnr TYPE ze_belegnr,
         btext   TYPE c LENGTH 20,
         gegen   TYPE ze_konto,
         art     TYPE c LENGTH 5,
         betrag  TYPE ze_betrag,
       END OF ty_kzeile.

* Ausnahme der Validierung. Der Text steht im Attribut.
CLASS lcx_fin DEFINITION INHERITING FROM cx_static_check.
  PUBLIC SECTION.
    DATA mv_text TYPE c LENGTH 70.
ENDCLASS.

CLASS lcx_fin IMPLEMENTATION.
ENDCLASS.

* Validierung der Eingaben. Reine Prüfungen, keine Datenbank, kein Dynpro.
CLASS lcl_validator DEFINITION.
  PUBLIC SECTION.
    METHODS check_konto
      IMPORTING iv_konto TYPE ze_konto
                iv_bezeichnung TYPE ze_kbez
                iv_kontoart TYPE ze_kart
      RAISING lcx_fin.
    METHODS check_buchung
      IMPORTING iv_datum TYPE ze_buchdat
                iv_text TYPE ze_btext
                iv_soll TYPE ze_konto
                iv_haben TYPE ze_konto
                iv_betrag TYPE ze_betrag
      RAISING lcx_fin.
ENDCLASS.

CLASS lcl_validator IMPLEMENTATION.
  METHOD check_konto.
    DATA lx TYPE REF TO lcx_fin.
    IF iv_konto IS INITIAL.
      CREATE OBJECT lx.
      lx->mv_text = 'Kontonummer fehlt.'.
      RAISE EXCEPTION lx.
    ENDIF.
    IF iv_bezeichnung IS INITIAL.
      CREATE OBJECT lx.
      lx->mv_text = 'Bezeichnung fehlt.'.
      RAISE EXCEPTION lx.
    ENDIF.
    IF iv_kontoart <> 'A' AND iv_kontoart <> 'P'.
      CREATE OBJECT lx.
      lx->mv_text = 'Kontoart muss A (Aktiv) oder P (Passiv) sein.'.
      RAISE EXCEPTION lx.
    ENDIF.
  ENDMETHOD.

  METHOD check_buchung.
    DATA lx TYPE REF TO lcx_fin.
    IF iv_datum IS INITIAL.
      CREATE OBJECT lx.
      lx->mv_text = 'Buchungsdatum fehlt.'.
      RAISE EXCEPTION lx.
    ENDIF.
    IF iv_text IS INITIAL.
      CREATE OBJECT lx.
      lx->mv_text = 'Buchungstext fehlt.'.
      RAISE EXCEPTION lx.
    ENDIF.
    IF iv_soll IS INITIAL.
      CREATE OBJECT lx.
      lx->mv_text = 'Soll-Konto fehlt.'.
      RAISE EXCEPTION lx.
    ENDIF.
    IF iv_haben IS INITIAL.
      CREATE OBJECT lx.
      lx->mv_text = 'Haben-Konto fehlt.'.
      RAISE EXCEPTION lx.
    ENDIF.
    IF iv_soll = iv_haben.
      CREATE OBJECT lx.
      lx->mv_text = 'Soll- und Haben-Konto müssen verschieden sein.'.
      RAISE EXCEPTION lx.
    ENDIF.
    IF iv_betrag <= 0.
      CREATE OBJECT lx.
      lx->mv_text = 'Betrag muss größer 0 sein.'.
      RAISE EXCEPTION lx.
    ENDIF.
  ENDMETHOD.
ENDCLASS.

* ---------------------------------------------------------------
* Vertrag der DAOs: je Tabelle ein Interface. Services kennen nur diese Interfaces.
* Listen kommen als Tabellenparameter, Konten sortiert nach der Kontonummer,
* Buchungen nach Datum und Belegnummer. Kein COMMIT WORK in den DAOs.
* ---------------------------------------------------------------
INTERFACE lif_dao_konto.
  METHODS read
    IMPORTING iv_konto TYPE ze_konto
    EXPORTING es_konto TYPE zkonto
              ev_found TYPE c.
  METHODS read_all
    EXPORTING et_konten TYPE TABLE OF zkonto.
  METHODS insert
    IMPORTING is_konto TYPE zkonto
    EXPORTING ev_ok TYPE c.
  METHODS update
    IMPORTING is_konto TYPE zkonto
    EXPORTING ev_ok TYPE c.
  METHODS delete
    IMPORTING iv_konto TYPE ze_konto
    EXPORTING ev_ok TYPE c.
ENDINTERFACE.

INTERFACE lif_dao_buchung.
  METHODS read
    IMPORTING iv_belegnr TYPE ze_belegnr
    EXPORTING es_buchung TYPE zbuchung
              ev_found TYPE c.
  METHODS read_last
    EXPORTING es_buchung TYPE zbuchung
              ev_found TYPE c.
  METHODS read_all_for
    IMPORTING iv_konto TYPE ze_konto
    EXPORTING et_buchungen TYPE TABLE OF zbuchung.
  METHODS insert
    IMPORTING is_buchung TYPE zbuchung
    EXPORTING ev_ok TYPE c.
ENDINTERFACE.

* ---------------------------------------------------------------
* DAO-Implementierungen: das einzige SQL. Jede implementiert ein Interface.
* Buchungen werden nur angelegt, nie geändert oder gelöscht (Festschreibung).
* ---------------------------------------------------------------
CLASS lcl_dao_konto_sql DEFINITION.
  PUBLIC SECTION.
    INTERFACES lif_dao_konto.
ENDCLASS.

CLASS lcl_dao_konto_sql IMPLEMENTATION.
  METHOD lif_dao_konto~read.
    SELECT SINGLE * FROM zkonto INTO es_konto WHERE konto = @iv_konto.
    IF sy-subrc = 0.
      ev_found = 'X'.
    ELSE.
      ev_found = ' '.
    ENDIF.
  ENDMETHOD.

  METHOD lif_dao_konto~read_all.
    SELECT * FROM zkonto INTO TABLE et_konten ORDER BY konto.
  ENDMETHOD.

  METHOD lif_dao_konto~insert.
    INSERT zkonto FROM is_konto.
    IF sy-subrc = 0.
      ev_ok = 'X'.
    ELSE.
      ev_ok = ' '.
    ENDIF.
  ENDMETHOD.

  METHOD lif_dao_konto~update.
    UPDATE zkonto FROM is_konto.
    IF sy-subrc = 0.
      ev_ok = 'X'.
    ELSE.
      ev_ok = ' '.
    ENDIF.
  ENDMETHOD.

  METHOD lif_dao_konto~delete.
    DELETE FROM zkonto WHERE konto = @iv_konto.
    IF sy-subrc = 0.
      ev_ok = 'X'.
    ELSE.
      ev_ok = ' '.
    ENDIF.
  ENDMETHOD.
ENDCLASS.

CLASS lcl_dao_buchung_sql DEFINITION.
  PUBLIC SECTION.
    INTERFACES lif_dao_buchung.
ENDCLASS.

CLASS lcl_dao_buchung_sql IMPLEMENTATION.
  METHOD lif_dao_buchung~read.
    SELECT SINGLE * FROM zbuchung INTO es_buchung WHERE belegnr = @iv_belegnr.
    IF sy-subrc = 0.
      ev_found = 'X'.
    ELSE.
      ev_found = ' '.
    ENDIF.
  ENDMETHOD.

  METHOD lif_dao_buchung~read_last.
    SELECT SINGLE * FROM zbuchung INTO es_buchung ORDER BY belegnr DESCENDING.
    IF sy-subrc = 0.
      ev_found = 'X'.
    ELSE.
      ev_found = ' '.
    ENDIF.
  ENDMETHOD.

  METHOD lif_dao_buchung~read_all_for.
    SELECT * FROM zbuchung INTO TABLE et_buchungen WHERE soll = @iv_konto OR haben = @iv_konto ORDER BY buchdat belegnr.
  ENDMETHOD.

  METHOD lif_dao_buchung~insert.
    INSERT zbuchung FROM is_buchung.
    IF sy-subrc = 0.
      ev_ok = 'X'.
    ELSE.
      ev_ok = ' '.
    ENDIF.
  ENDMETHOD.
ENDCLASS.

* ---------------------------------------------------------------
* Factory: liefert die DAOs als Interface-Referenz. Das Hauptprogramm holt sie hierüber.
* ---------------------------------------------------------------
CLASS lcl_dao_factory DEFINITION.
  PUBLIC SECTION.
    CLASS-METHODS get_konto_dao
      RETURNING VALUE(ro_dao) TYPE REF TO lif_dao_konto.
    CLASS-METHODS get_buchung_dao
      RETURNING VALUE(ro_dao) TYPE REF TO lif_dao_buchung.
ENDCLASS.

CLASS lcl_dao_factory IMPLEMENTATION.
  METHOD get_konto_dao.
    CREATE OBJECT ro_dao TYPE lcl_dao_konto_sql.
  ENDMETHOD.

  METHOD get_buchung_dao.
    CREATE OBJECT ro_dao TYPE lcl_dao_buchung_sql.
  ENDMETHOD.
ENDCLASS.

* ---------------------------------------------------------------
* Service: Anwendungsfälle und Transaktionsgrenzen (LUW). Ruft die DAOs.
* Eine schreibende Methode prüft die Konten in der Datenbank, schreibt dann und setzt COMMIT WORK am Ende.
* Status-Codes beim Speichern eines Kontos: 'O' = ok, 'U' = Konto fehlt beim Ändern,
* 'I' = Kontonummer ist schon vergeben. Beim Löschen zusätzlich 'B' = Konto hat Buchungen.
* Status-Codes bei einer Buchung: 'O' = ok, 'S' = Soll-Konto fehlt, 'H' = Haben-Konto fehlt,
* 'I' = Belegnummer schon vergeben.
* Der Service prüft die Eingaben vor dem ersten Schreibzugriff (lcl_validator). Eine Ausnahme lcx_fin
* geht unverändert an das View-Model, das sie am TRY fängt. Dabei wird nichts geschrieben.
* ---------------------------------------------------------------
CLASS lcl_fin_service DEFINITION.
  PUBLIC SECTION.
    METHODS constructor
      IMPORTING io_konto_dao TYPE REF TO lif_dao_konto
                io_buchung_dao TYPE REF TO lif_dao_buchung.
    METHODS list_konten
      EXPORTING et_konten TYPE TABLE OF zkonto.
    METHODS read_konto
      IMPORTING iv_konto TYPE ze_konto
      EXPORTING es_konto TYPE zkonto
                ev_found TYPE c.
    METHODS save_konto
      IMPORTING is_konto TYPE zkonto
                iv_neu TYPE c
      EXPORTING ev_status TYPE c
      RAISING lcx_fin.
    METHODS delete_konto
      IMPORTING iv_konto TYPE ze_konto
      EXPORTING ev_status TYPE c.
    METHODS list_buchungen
      IMPORTING iv_konto TYPE ze_konto
      EXPORTING et_buchungen TYPE TABLE OF zbuchung.
    METHODS saldo_for_konto
      IMPORTING iv_konto TYPE ze_konto
      EXPORTING ev_soll TYPE ze_betrag
                ev_haben TYPE ze_betrag
                ev_anzahl TYPE i.
    METHODS post_buchung
      IMPORTING is_buchung TYPE zbuchung
      EXPORTING ev_status TYPE c
                ev_belegnr TYPE ze_belegnr
      RAISING lcx_fin.
  PRIVATE SECTION.
    DATA mo_konto TYPE REF TO lif_dao_konto.
    DATA mo_buchung TYPE REF TO lif_dao_buchung.
    DATA mo_val TYPE REF TO lcl_validator.
ENDCLASS.

CLASS lcl_fin_service IMPLEMENTATION.
  METHOD constructor.
    mo_konto = io_konto_dao.
    mo_buchung = io_buchung_dao.
    CREATE OBJECT mo_val.
  ENDMETHOD.

  METHOD list_konten.
    mo_konto->read_all( IMPORTING et_konten = et_konten ).
  ENDMETHOD.

  METHOD read_konto.
    mo_konto->read( EXPORTING iv_konto = iv_konto IMPORTING es_konto = es_konto ev_found = ev_found ).
  ENDMETHOD.

  METHOD save_konto.
    DATA lv_ok TYPE c.
    mo_val->check_konto( iv_konto = is_konto-konto iv_bezeichnung = is_konto-bezeichnung
                         iv_kontoart = is_konto-kontoart ).
    IF iv_neu = 'X'.
      mo_konto->insert( EXPORTING is_konto = is_konto IMPORTING ev_ok = lv_ok ).
      IF lv_ok = 'X'.
        COMMIT WORK.
        ev_status = 'O'.
      ELSE.
        ev_status = 'I'.
      ENDIF.
    ELSE.
      mo_konto->update( EXPORTING is_konto = is_konto IMPORTING ev_ok = lv_ok ).
      IF lv_ok = 'X'.
        COMMIT WORK.
        ev_status = 'O'.
      ELSE.
        ev_status = 'U'.
      ENDIF.
    ENDIF.
  ENDMETHOD.

  METHOD delete_konto.
    DATA lt_buchungen TYPE TABLE OF zbuchung.
    DATA lv_n TYPE i.
    DATA lv_ok TYPE c.
    list_buchungen( EXPORTING iv_konto = iv_konto IMPORTING et_buchungen = lt_buchungen ).
    DESCRIBE TABLE lt_buchungen LINES lv_n.
    IF lv_n > 0.
      ev_status = 'B'.
    ELSE.
      mo_konto->delete( EXPORTING iv_konto = iv_konto IMPORTING ev_ok = lv_ok ).
      IF lv_ok = 'X'.
        COMMIT WORK.
        ev_status = 'O'.
      ELSE.
        ROLLBACK WORK.
        ev_status = 'U'.
      ENDIF.
    ENDIF.
  ENDMETHOD.

  METHOD list_buchungen.
    mo_buchung->read_all_for( EXPORTING iv_konto = iv_konto IMPORTING et_buchungen = et_buchungen ).
  ENDMETHOD.

  METHOD saldo_for_konto.
    DATA lt_buchungen TYPE TABLE OF zbuchung.
    DATA ls_buchung TYPE zbuchung.
    ev_soll = 0.
    ev_haben = 0.
    ev_anzahl = 0.
    list_buchungen( EXPORTING iv_konto = iv_konto IMPORTING et_buchungen = lt_buchungen ).
    LOOP AT lt_buchungen INTO ls_buchung.
      ev_anzahl = ev_anzahl + 1.
      IF ls_buchung-soll = iv_konto.
        ev_soll = ev_soll + ls_buchung-betrag.
      ENDIF.
      IF ls_buchung-haben = iv_konto.
        ev_haben = ev_haben + ls_buchung-betrag.
      ENDIF.
    ENDLOOP.
  ENDMETHOD.

  METHOD post_buchung.
    DATA ls_konto TYPE zkonto.
    DATA ls_buchung TYPE zbuchung.
    DATA lv_found TYPE c.
    DATA lv_ok TYPE c.
    mo_val->check_buchung( iv_datum = is_buchung-buchdat iv_text = is_buchung-btext
                           iv_soll = is_buchung-soll iv_haben = is_buchung-haben
                           iv_betrag = is_buchung-betrag ).
    read_konto( EXPORTING iv_konto = is_buchung-soll IMPORTING es_konto = ls_konto ev_found = lv_found ).
    IF lv_found <> 'X'.
      ev_status = 'S'.
    ELSE.
      read_konto( EXPORTING iv_konto = is_buchung-haben IMPORTING es_konto = ls_konto ev_found = lv_found ).
      IF lv_found <> 'X'.
        ev_status = 'H'.
      ELSE.
        " Belegnummer: höchste vorhandene Nummer plus 1 (kein Nummernkreis, siehe README).
        mo_buchung->read_last( IMPORTING es_buchung = ls_buchung ev_found = lv_found ).
        IF lv_found = 'X'.
          ev_belegnr = ls_buchung-belegnr + 1.
        ELSE.
          ev_belegnr = 1.
        ENDIF.
        ls_buchung = is_buchung.
        ls_buchung-belegnr = ev_belegnr.
        mo_buchung->insert( EXPORTING is_buchung = ls_buchung IMPORTING ev_ok = lv_ok ).
        IF lv_ok = 'X'.
          COMMIT WORK.
          ev_status = 'O'.
        ELSE.
          ROLLBACK WORK.
          ev_status = 'I'.
        ENDIF.
      ENDIF.
    ENDIF.
  ENDMETHOD.
ENDCLASS.

* ---------------------------------------------------------------
* View-Model: Zustand der Bildschirme und Entscheidungen zu Tasten. Kein SQL, kein Dynpro.
* Rückgabe 'E' = Eingabefehler; das Modul gibt dann die Meldung aus.
* Die Position in der Buchungsliste wird aus den Daten berechnet, nicht gespeichert.
* Prüfungen laufen im Service (lcl_fin_service); das View-Model fängt lcx_fin am TRY.
* Das Dynpro liest und schreibt ms_maske direkt (Komponentenzugriff).
* ---------------------------------------------------------------
CLASS lcl_fin_view DEFINITION.
  PUBLIC SECTION.
    DATA ms_maske TYPE ty_maske.

    METHODS constructor
      IMPORTING io_service TYPE REF TO lcl_fin_service.
    METHODS start.
    METHODS current_konto
      RETURNING VALUE(rv_konto) TYPE ze_konto.
    METHODS set_info
      IMPORTING iv_info TYPE c LENGTH 70.
    METHODS clear_info.
    METHODS handle_0100
      IMPORTING iv_ucomm TYPE c LENGTH 70
      RETURNING VALUE(rv_error) TYPE c.
    METHODS can_delete_konto
      RETURNING VALUE(rv_ok) TYPE c.
    METHODS delete_konto.
    METHODS refresh_saldo.
    METHODS open_buchungen
      RETURNING VALUE(rv_ok) TYPE c.
    METHODS kontoseite_ok
      RETURNING VALUE(rv_ok) TYPE c.
    METHODS kontoseite_zeilen
      EXPORTING et_zeilen TYPE TABLE OF ty_kzeile.
    METHODS neue_buchung.
    METHODS handle_0200
      IMPORTING iv_ucomm TYPE c LENGTH 70
      RETURNING VALUE(rv_error) TYPE c.
  PRIVATE SECTION.
    DATA mo_service TYPE REF TO lcl_fin_service.
    DATA mv_konto TYPE ze_konto.
    DATA mv_kmode TYPE c LENGTH 1.
    DATA mv_bnew TYPE c LENGTH 1.
    DATA mv_belegnr TYPE ze_belegnr.

    METHODS read_konto
      IMPORTING iv_konto TYPE ze_konto.
    METHODS new_konto.
    METHODS save_0100
      RETURNING VALUE(rv_error) TYPE c.
    METHODS move_konto
      IMPORTING iv_step TYPE i.
    METHODS show_buchung
      IMPORTING iv_belegnr TYPE ze_belegnr.
    METHODS new_buchung.
    METHODS move_buchung
      IMPORTING iv_step TYPE i.
    METHODS save_0200
      RETURNING VALUE(rv_error) TYPE c.
ENDCLASS.

CLASS lcl_fin_view IMPLEMENTATION.
  METHOD constructor.
    mo_service = io_service.
    mv_konto = ' '.
    mv_kmode = 'N'.
    mv_bnew = ' '.
    mv_belegnr = 0.
  ENDMETHOD.

  METHOD start.
    DATA lt_konten TYPE TABLE OF zkonto.
    DATA ls_konto TYPE zkonto.
    DATA lv_konto TYPE ze_konto.
    mo_service->list_konten( IMPORTING et_konten = lt_konten ).
    LOOP AT lt_konten INTO ls_konto.
      lv_konto = ls_konto-konto.
      EXIT.
    ENDLOOP.
    read_konto( lv_konto ).
  ENDMETHOD.

  METHOD current_konto.
    rv_konto = mv_konto.
  ENDMETHOD.

  METHOD set_info.
    ms_maske-info = iv_info.
  ENDMETHOD.

  METHOD clear_info.
    ms_maske-info = ' '.
  ENDMETHOD.

  METHOD read_konto.
    DATA ls_konto TYPE zkonto.
    DATA lv_found TYPE c.
    mo_service->read_konto( EXPORTING iv_konto = iv_konto IMPORTING es_konto = ls_konto ev_found = lv_found ).
    mv_konto = iv_konto.
    ms_maske-konto = iv_konto.
    IF lv_found = 'X'.
      mv_kmode = 'L'.
      ms_maske-bezeichnung = ls_konto-bezeichnung.
      ms_maske-kontoart = ls_konto-kontoart.
      ms_maske-info = ' '.
    ELSE.
      mv_kmode = 'N'.
      CLEAR ms_maske-bezeichnung.
      CLEAR ms_maske-kontoart.
      ms_maske-info = 'Konto nicht vorhanden: Daten eingeben und mit F2 anlegen.'.
    ENDIF.
    refresh_saldo( ).
  ENDMETHOD.

  METHOD new_konto.
    mv_kmode = 'N'.
    mv_konto = ' '.
    CLEAR ms_maske-konto.
    CLEAR ms_maske-bezeichnung.
    CLEAR ms_maske-kontoart.
    refresh_saldo( ).
    ms_maske-info = 'Neues Konto: Daten eingeben, dann F2 sichern.'.
  ENDMETHOD.

  METHOD refresh_saldo.
    DATA lv_soll TYPE ze_betrag.
    DATA lv_haben TYPE ze_betrag.
    DATA lv_anz TYPE i.
    ms_maske-soll = 0.
    ms_maske-haben = 0.
    ms_maske-saldo = 0.
    ms_maske-anzahl = 0.
    IF mv_kmode = 'L'.
      mo_service->saldo_for_konto( EXPORTING iv_konto = mv_konto
                                   IMPORTING ev_soll = lv_soll ev_haben = lv_haben ev_anzahl = lv_anz ).
      ms_maske-soll = lv_soll.
      ms_maske-haben = lv_haben.
      ms_maske-saldo = lv_soll - lv_haben.
      ms_maske-anzahl = lv_anz.
    ENDIF.
  ENDMETHOD.

  METHOD save_0100.
    DATA ls_konto TYPE zkonto.
    DATA lv_status TYPE c.
    DATA lx TYPE REF TO lcx_fin.
    rv_error = ' '.
    IF mv_kmode = 'L' AND ms_maske-konto <> mv_konto.
      ms_maske-info = 'Kontonummer nicht änderbar: neues Konto mit F7 anlegen.'.
    ELSE.
      TRY.
          ls_konto-konto = ms_maske-konto.
          ls_konto-bezeichnung = ms_maske-bezeichnung.
          ls_konto-kontoart = ms_maske-kontoart.
          IF mv_kmode = 'L'.
            mo_service->save_konto( EXPORTING is_konto = ls_konto iv_neu = ' ' IMPORTING ev_status = lv_status ).
          ELSE.
            mo_service->save_konto( EXPORTING is_konto = ls_konto iv_neu = 'X' IMPORTING ev_status = lv_status ).
          ENDIF.
          IF lv_status = 'O'.
            read_konto( ms_maske-konto ).
            ms_maske-info = 'Konto gespeichert.'.
          ELSEIF lv_status = 'U'.
            ms_maske-info = 'Konto ist nicht mehr vorhanden.'.
          ELSE.
            ms_maske-info = 'Kontonummer ist bereits vergeben.'.
          ENDIF.
        CATCH lcx_fin INTO lx.
          ms_maske-info = lx->mv_text.
          rv_error = 'E'.
      ENDTRY.
    ENDIF.
  ENDMETHOD.

  METHOD can_delete_konto.
    IF mv_kmode = 'L'.
      ms_maske-frage = 'Konto wirklich löschen?'.
      rv_ok = 'X'.
    ELSE.
      ms_maske-info = 'Kein gespeichertes Konto ausgewählt.'.
      rv_ok = ' '.
    ENDIF.
  ENDMETHOD.

  METHOD delete_konto.
    DATA lv_status TYPE c.
    mo_service->delete_konto( EXPORTING iv_konto = mv_konto IMPORTING ev_status = lv_status ).
    IF lv_status = 'O'.
      new_konto( ).
      ms_maske-info = 'Konto gelöscht.'.
    ELSEIF lv_status = 'B'.
      ms_maske-info = 'Konto hat Buchungen und kann nicht gelöscht werden.'.
    ELSE.
      ms_maske-info = 'Konto nicht gefunden, nichts gelöscht.'.
    ENDIF.
  ENDMETHOD.

  METHOD move_konto.
    DATA lt_konten TYPE TABLE OF zkonto.
    DATA ls_konto TYPE zkonto.
    DATA lv_found TYPE c.
    DATA lv_konto TYPE ze_konto.
    lv_found = ' '.
    mo_service->list_konten( IMPORTING et_konten = lt_konten ).
    IF iv_step > 0.
      " Nächstes Konto: erstes mit größerer Nummer.
      LOOP AT lt_konten INTO ls_konto.
        IF ls_konto-konto > mv_konto.
          lv_konto = ls_konto-konto.
          lv_found = 'X'.
          EXIT.
        ENDIF.
      ENDLOOP.
    ELSE.
      " Vorheriges Konto: letztes mit kleinerer Nummer.
      LOOP AT lt_konten INTO ls_konto.
        IF ls_konto-konto < mv_konto.
          lv_konto = ls_konto-konto.
          lv_found = 'X'.
        ENDIF.
      ENDLOOP.
    ENDIF.
    IF lv_found = 'X'.
      read_konto( lv_konto ).
    ELSE.
      ms_maske-info = 'Kein weiteres Konto in dieser Richtung.'.
    ENDIF.
  ENDMETHOD.

  METHOD open_buchungen.
    DATA lt_buchungen TYPE TABLE OF zbuchung.
    DATA ls_buchung TYPE zbuchung.
    DATA lv_n TYPE i.
    DATA lv_belegnr TYPE ze_belegnr.
    IF mv_kmode = 'L'.
      mo_service->list_buchungen( EXPORTING iv_konto = mv_konto IMPORTING et_buchungen = lt_buchungen ).
      DESCRIBE TABLE lt_buchungen LINES lv_n.
      IF lv_n = 0.
        new_buchung( ).
        ms_maske-info = 'Noch keine Buchungen. Neue Buchung erfassen, dann F2 buchen.'.
      ELSE.
        LOOP AT lt_buchungen INTO ls_buchung.
          lv_belegnr = ls_buchung-belegnr.
          EXIT.
        ENDLOOP.
        show_buchung( lv_belegnr ).
      ENDIF.
      rv_ok = 'X'.
    ELSE.
      ms_maske-info = 'Konto zuerst mit F2 anlegen.'.
      rv_ok = ' '.
    ENDIF.
  ENDMETHOD.

  METHOD show_buchung.
    DATA lt_buchungen TYPE TABLE OF zbuchung.
    DATA ls_buchung TYPE zbuchung.
    DATA lv_pos TYPE i.
    DATA lv_n TYPE i.
    DATA lv_gefunden TYPE c.
    mo_service->list_buchungen( EXPORTING iv_konto = mv_konto IMPORTING et_buchungen = lt_buchungen ).
    DESCRIBE TABLE lt_buchungen LINES lv_n.
    lv_pos = 0.
    lv_gefunden = ' '.
    LOOP AT lt_buchungen INTO ls_buchung.
      lv_pos = lv_pos + 1.
      IF ls_buchung-belegnr = iv_belegnr.
        lv_gefunden = 'X'.
        EXIT.
      ENDIF.
    ENDLOOP.
    IF lv_gefunden = 'X'.
      mv_bnew = ' '.
      mv_belegnr = ls_buchung-belegnr.
      ms_maske-belegnr = ls_buchung-belegnr.
      ms_maske-buchdat = ls_buchung-buchdat.
      ms_maske-btext = ls_buchung-btext.
      ms_maske-bsoll = ls_buchung-soll.
      ms_maske-bhaben = ls_buchung-haben.
      ms_maske-betrag = ls_buchung-betrag.
      ms_maske-bpos = |{ lv_pos } von { lv_n }|.
      ms_maske-info = ' '.
    ELSE.
      new_buchung( ).
      ms_maske-info = 'Buchung nicht gefunden.'.
    ENDIF.
  ENDMETHOD.

  METHOD new_buchung.
    mv_bnew = 'X'.
    mv_belegnr = 0.
    ms_maske-belegnr = 0.
    CLEAR ms_maske-buchdat.
    CLEAR ms_maske-btext.
    ms_maske-bsoll = mv_konto.
    CLEAR ms_maske-bhaben.
    ms_maske-betrag = 0.
    ms_maske-bpos = 'neu'.
    ms_maske-info = ' '.
  ENDMETHOD.

  METHOD move_buchung.
    DATA lt_buchungen TYPE TABLE OF zbuchung.
    DATA ls_buchung TYPE zbuchung.
    DATA lv_n TYPE i.
    DATA lv_idx TYPE i.
    DATA lv_cur TYPE i.
    DATA lv_ziel TYPE i.
    DATA lv_belegnr TYPE ze_belegnr.
    mo_service->list_buchungen( EXPORTING iv_konto = mv_konto IMPORTING et_buchungen = lt_buchungen ).
    DESCRIBE TABLE lt_buchungen LINES lv_n.
    " Position der angezeigten Buchung in der Liste (0 bei einer neuen Buchung).
    lv_cur = 0.
    lv_idx = 0.
    LOOP AT lt_buchungen INTO ls_buchung.
      lv_idx = lv_idx + 1.
      IF mv_bnew = ' ' AND ls_buchung-belegnr = mv_belegnr.
        lv_cur = lv_idx.
      ENDIF.
    ENDLOOP.
    " Neue Buchung steht hinter der Liste: rückwärts die letzte, vorwärts nichts.
    IF mv_bnew = 'X'.
      IF iv_step < 0.
        lv_ziel = lv_n.
      ELSE.
        lv_ziel = 0.
      ENDIF.
    ELSE.
      lv_ziel = lv_cur + iv_step.
    ENDIF.
    IF lv_ziel >= 1 AND lv_ziel <= lv_n.
      lv_idx = 0.
      LOOP AT lt_buchungen INTO ls_buchung.
        lv_idx = lv_idx + 1.
        IF lv_idx = lv_ziel.
          lv_belegnr = ls_buchung-belegnr.
          EXIT.
        ENDIF.
      ENDLOOP.
      show_buchung( lv_belegnr ).
    ELSE.
      ms_maske-info = 'Keine weitere Buchung in dieser Richtung.'.
    ENDIF.
  ENDMETHOD.

  METHOD save_0200.
    DATA ls_buchung TYPE zbuchung.
    DATA lv_status TYPE c.
    DATA lv_belegnr TYPE ze_belegnr.
    DATA lx TYPE REF TO lcx_fin.
    rv_error = ' '.
    IF mv_bnew <> 'X'.
      ms_maske-info = 'Festgeschriebene Buchung ist nur Anzeige. F7 erfasst eine neue Buchung.'.
    ELSE.
      TRY.
          ls_buchung-buchdat = ms_maske-buchdat.
          ls_buchung-btext = ms_maske-btext.
          ls_buchung-soll = ms_maske-bsoll.
          ls_buchung-haben = ms_maske-bhaben.
          ls_buchung-betrag = ms_maske-betrag.
          mo_service->post_buchung( EXPORTING is_buchung = ls_buchung
                                    IMPORTING ev_status = lv_status ev_belegnr = lv_belegnr ).
          IF lv_status = 'O'.
            " Die gebuchte Buchung zeigen, wenn sie das Konto berührt. Sonst bleibt die Maske leer.
            IF ms_maske-bsoll = mv_konto OR ms_maske-bhaben = mv_konto.
              show_buchung( lv_belegnr ).
            ELSE.
              new_buchung( ).
            ENDIF.
            ms_maske-info = 'Buchung gebucht.'.
          ELSEIF lv_status = 'S'.
            ms_maske-info = 'Soll-Konto existiert nicht.'.
          ELSEIF lv_status = 'H'.
            ms_maske-info = 'Haben-Konto existiert nicht.'.
          ELSE.
            ms_maske-info = 'Belegnummer ist bereits vergeben.'.
          ENDIF.
        CATCH lcx_fin INTO lx.
          ms_maske-info = lx->mv_text.
          rv_error = 'E'.
      ENDTRY.
    ENDIF.
  ENDMETHOD.

  METHOD kontoseite_ok.
    IF mv_kmode = 'L'.
      rv_ok = 'X'.
    ELSE.
      ms_maske-info = 'Konto zuerst mit F2 anlegen.'.
      rv_ok = ' '.
    ENDIF.
  ENDMETHOD.

  METHOD kontoseite_zeilen.
    DATA lt_buchungen TYPE TABLE OF zbuchung.
    DATA ls_buchung TYPE zbuchung.
    DATA ls_zeile TYPE ty_kzeile.
    CLEAR et_zeilen.
    mo_service->list_buchungen( EXPORTING iv_konto = mv_konto IMPORTING et_buchungen = lt_buchungen ).
    LOOP AT lt_buchungen INTO ls_buchung.
      ls_zeile-buchdat = ls_buchung-buchdat.
      ls_zeile-belegnr = ls_buchung-belegnr.
      ls_zeile-btext = ls_buchung-btext.
      IF ls_buchung-soll = mv_konto.
        ls_zeile-gegen = ls_buchung-haben.
        ls_zeile-art = 'Soll'.
      ELSE.
        ls_zeile-gegen = ls_buchung-soll.
        ls_zeile-art = 'Haben'.
      ENDIF.
      ls_zeile-betrag = ls_buchung-betrag.
      APPEND ls_zeile TO et_zeilen.
    ENDLOOP.
  ENDMETHOD.

  METHOD neue_buchung.
    new_buchung( ).
  ENDMETHOD.

  METHOD handle_0100.
    rv_error = ' '.
    CASE iv_ucomm.
      WHEN 'CANCEL'.
        IF mv_kmode = 'L'.
          read_konto( mv_konto ).
        ELSE.
          new_konto( ).
        ENDIF.
        ms_maske-info = 'Eingaben verworfen.'.
      WHEN 'PREV'.
        move_konto( -1 ).
      WHEN 'NEXT'.
        move_konto( 1 ).
      WHEN 'NEW'.
        new_konto( ).
      WHEN 'SAVE'.
        rv_error = save_0100( ).
      WHEN OTHERS.
        IF ms_maske-konto <> mv_konto.
          read_konto( ms_maske-konto ).
        ENDIF.
    ENDCASE.
  ENDMETHOD.

  METHOD handle_0200.
    rv_error = ' '.
    CASE iv_ucomm.
      WHEN 'BPREV'.
        move_buchung( -1 ).
      WHEN 'BNEXT'.
        move_buchung( 1 ).
      WHEN 'BNEW'.
        new_buchung( ).
      WHEN 'SAVE'.
        rv_error = save_0200( ).
      WHEN OTHERS.
        ms_maske-info = ' '.
    ENDCASE.
  ENDMETHOD.
ENDCLASS.

* ---------------------------------------------------------------
* Bericht: WRITE-Liste. Kontoauszug für das zuletzt angezeigte Konto, danach die Gesamtbilanz.
* ---------------------------------------------------------------
CLASS lcl_report DEFINITION.
  PUBLIC SECTION.
    METHODS run
      IMPORTING io_service TYPE REF TO lcl_fin_service
                iv_konto TYPE ze_konto.
  PRIVATE SECTION.
    METHODS kontoauszug
      IMPORTING io_service TYPE REF TO lcl_fin_service
                iv_konto TYPE ze_konto.
    METHODS bilanz
      IMPORTING io_service TYPE REF TO lcl_fin_service.
ENDCLASS.

CLASS lcl_report IMPLEMENTATION.
  METHOD run.
    WRITE / 'Finanz-Bericht'.
    kontoauszug( io_service = io_service iv_konto = iv_konto ).
    bilanz( io_service = io_service ).
  ENDMETHOD.

* WORKAROUND FR-016: Beträge (DEC) stehen in WRITE-Ketten, nicht in Zeichenketten-Templates.
* Im echten ABAP wäre |{ betrag }| möglich; abapc lehnt das ab (siehe FR-016).
  METHOD kontoauszug.
    DATA ls_konto TYPE zkonto.
    DATA lt_buchungen TYPE TABLE OF zbuchung.
    DATA ls_buchung TYPE zbuchung.
    DATA lv_found TYPE c.
    DATA lv_saldo TYPE ze_betrag.
    DATA lv_gegen TYPE ze_konto.
    DATA lv_art TYPE c LENGTH 5.
    IF iv_konto IS INITIAL.
      WRITE / 'Kein Konto ausgewählt, kein Kontoauszug.'.
    ELSE.
      io_service->read_konto( EXPORTING iv_konto = iv_konto IMPORTING es_konto = ls_konto ev_found = lv_found ).
      IF lv_found <> 'X'.
        WRITE: / 'Kontoauszug: Konto', iv_konto, 'nicht vorhanden.'.
      ELSE.
        WRITE: / 'Kontoauszug Konto', ls_konto-konto, ls_konto-bezeichnung, ls_konto-kontoart.
        lv_saldo = 0.
        WRITE: / 'Anfangssaldo', lv_saldo.
        io_service->list_buchungen( EXPORTING iv_konto = iv_konto IMPORTING et_buchungen = lt_buchungen ).
        LOOP AT lt_buchungen INTO ls_buchung.
          IF ls_buchung-soll = iv_konto.
            lv_saldo = lv_saldo + ls_buchung-betrag.
            lv_gegen = ls_buchung-haben.
            lv_art = 'Soll'.
          ELSE.
            lv_saldo = lv_saldo - ls_buchung-betrag.
            lv_gegen = ls_buchung-soll.
            lv_art = 'Haben'.
          ENDIF.
          WRITE: / ls_buchung-buchdat, 'Beleg', ls_buchung-belegnr, ls_buchung-btext,
                   'Gegenkonto', lv_gegen, lv_art, ls_buchung-betrag, 'Saldo', lv_saldo.
        ENDLOOP.
        WRITE: / 'Endsaldo', lv_saldo.
      ENDIF.
    ENDIF.
  ENDMETHOD.

* WORKAROUND FR-016: Beträge in WRITE-Ketten (siehe kontoauszug).
  METHOD bilanz.
    DATA lt_konten TYPE TABLE OF zkonto.
    DATA ls_konto TYPE zkonto.
    DATA lv_soll TYPE ze_betrag.
    DATA lv_haben TYPE ze_betrag.
    DATA lv_anz TYPE i.
    DATA lv_saldo TYPE ze_betrag.
    DATA lv_sum_soll TYPE ze_betrag.
    DATA lv_sum_haben TYPE ze_betrag.
    WRITE / 'Gesamtbilanz'.
    io_service->list_konten( IMPORTING et_konten = lt_konten ).
    lv_sum_soll = 0.
    lv_sum_haben = 0.
    LOOP AT lt_konten INTO ls_konto.
      io_service->saldo_for_konto( EXPORTING iv_konto = ls_konto-konto
                                   IMPORTING ev_soll = lv_soll ev_haben = lv_haben ev_anzahl = lv_anz ).
      lv_saldo = lv_soll - lv_haben.
      lv_sum_soll = lv_sum_soll + lv_soll.
      lv_sum_haben = lv_sum_haben + lv_haben.
      WRITE: / ls_konto-konto, ls_konto-bezeichnung, ls_konto-kontoart,
               'Soll', lv_soll, 'Haben', lv_haben, 'Saldo', lv_saldo.
    ENDLOOP.
    WRITE: / 'Summe Soll', lv_sum_soll, 'Summe Haben', lv_sum_haben.
    IF lv_sum_soll = lv_sum_haben.
      WRITE / 'Kontrolle: Summe Soll = Summe Haben'.
    ELSE.
      WRITE / 'Kontrolle: FEHLER, Summe Soll und Summe Haben sind verschieden'.
    ENDIF.
  ENDMETHOD.
ENDCLASS.

* ---------------------------------------------------------------
* Glue: Dynpro-Felder (Namen wie in prog.dynp). Sie werden nur in den Modulen kopiert.
* Beträge sind DEC (ze_betrag) in EUR, Eingabe mit "." als Dezimaltrenner.
* ---------------------------------------------------------------
DATA: fkonto    TYPE ze_konto,
      fbez      TYPE ze_kbez,
      fkart     TYPE ze_kart,
      fanz      TYPE i,
      fsoll     TYPE ze_betrag,
      fhaben    TYPE ze_betrag,
      fsaldo    TYPE ze_betrag,
      finfo     TYPE c LENGTH 70,
      fbelegnr  TYPE ze_belegnr,
      fdatum    TYPE ze_buchdat,
      ftext     TYPE ze_btext,
      fbsoll    TYPE ze_konto,
      fbhaben   TYPE ze_konto,
      fbetrag   TYPE ze_betrag,
      fbpos     TYPE c LENGTH 20,
      ffrage    TYPE c LENGTH 56.

DATA ok_code TYPE c LENGTH 70.
DATA gv_ok TYPE c LENGTH 1.
DATA gv_error TYPE c LENGTH 1.
DATA gv_confirm TYPE c LENGTH 1.
DATA gv_konto TYPE ze_konto.
DATA go_dao_konto TYPE REF TO lif_dao_konto.
DATA go_dao_buchung TYPE REF TO lif_dao_buchung.
DATA go_service TYPE REF TO lcl_fin_service.
DATA go_view TYPE REF TO lcl_fin_view.
DATA go_report TYPE REF TO lcl_report.
DATA gt_kz TYPE TABLE OF ty_kzeile.
DATA gs_kz TYPE ty_kzeile.

* Tabellenkontrolle der Kontoseite (Dynpro 0400). Die Steuerstruktur gehört zum Dynpro.
CONTROLS tc_kz TYPE TABLEVIEW USING SCREEN 0400.

START-OF-SELECTION.
  go_dao_konto = lcl_dao_factory=>get_konto_dao( ).
  go_dao_buchung = lcl_dao_factory=>get_buchung_dao( ).
  CREATE OBJECT go_service EXPORTING io_konto_dao = go_dao_konto io_buchung_dao = go_dao_buchung.
  CREATE OBJECT go_view EXPORTING io_service = go_service.
  CREATE OBJECT go_report.
  go_view->start( ).
  PERFORM to_dynpro.
  CALL SCREEN 0100.
  gv_konto = go_view->current_konto( ).
  go_report->run( io_service = go_service iv_konto = gv_konto ).

* Kopien zwischen Dynpro-Feldern und Maske. PBO kopiert in das Dynpro, PAI zurück in die Maske.
FORM to_dynpro.
  fkonto = go_view->ms_maske-konto.
  fbez = go_view->ms_maske-bezeichnung.
  fkart = go_view->ms_maske-kontoart.
  fanz = go_view->ms_maske-anzahl.
  fsoll = go_view->ms_maske-soll.
  fhaben = go_view->ms_maske-haben.
  fsaldo = go_view->ms_maske-saldo.
  finfo = go_view->ms_maske-info.
  fbelegnr = go_view->ms_maske-belegnr.
  fdatum = go_view->ms_maske-buchdat.
  ftext = go_view->ms_maske-btext.
  fbsoll = go_view->ms_maske-bsoll.
  fbhaben = go_view->ms_maske-bhaben.
  fbetrag = go_view->ms_maske-betrag.
  fbpos = go_view->ms_maske-bpos.
  ffrage = go_view->ms_maske-frage.
ENDFORM.

FORM from_dynpro.
  go_view->ms_maske-konto = fkonto.
  go_view->ms_maske-bezeichnung = fbez.
  go_view->ms_maske-kontoart = fkart.
  go_view->ms_maske-info = finfo.
  go_view->ms_maske-buchdat = fdatum.
  go_view->ms_maske-btext = ftext.
  go_view->ms_maske-bsoll = fbsoll.
  go_view->ms_maske-bhaben = fbhaben.
  go_view->ms_maske-betrag = fbetrag.
ENDFORM.

* ---------------------------------------------------------------
* Dynpro 0100: Konto (Stammdaten, Blättern, Anlegen, Ändern, Löschen, Saldo)
* ---------------------------------------------------------------
MODULE status_0100 OUTPUT.
  SET PF-STATUS 'STATUS_0100'.
  go_view->refresh_saldo( ).
  PERFORM to_dynpro.
ENDMODULE.

MODULE user_command_0100 INPUT.
  ok_code = sy-ucomm.
  CLEAR sy-ucomm.
  PERFORM from_dynpro.
  CASE ok_code.
    WHEN 'BACK'.
      LEAVE TO SCREEN 0.
    WHEN 'BOOK'.
      gv_ok = go_view->kontoseite_ok( ).
      IF gv_ok = 'X'.
        CALL SCREEN 0400.
        go_view->clear_info( ).
      ENDIF.
    WHEN 'DELETE'.
      gv_ok = go_view->can_delete_konto( ).
      IF gv_ok = 'X'.
        PERFORM to_dynpro.
        gv_confirm = ' '.
        CALL SCREEN 0300 STARTING AT 10 8.
        IF gv_confirm = 'X'.
          go_view->delete_konto( ).
        ELSE.
          go_view->set_info( 'Löschen abgebrochen.' ).
        ENDIF.
      ENDIF.
    WHEN OTHERS.
      gv_error = go_view->handle_0100( ok_code ).
      IF gv_error = 'E'.
        MESSAGE 'Eingabe prüfen' TYPE 'E'.
      ENDIF.
  ENDCASE.
ENDMODULE.

* ---------------------------------------------------------------
* Dynpro 0200: Buchungen des Kontos (Anzeige festgeschriebener Buchungen, Erfassen neuer Buchungen)
* ---------------------------------------------------------------
MODULE status_0200 OUTPUT.
  SET PF-STATUS 'STATUS_0200'.
  PERFORM to_dynpro.
ENDMODULE.

MODULE user_command_0200 INPUT.
  ok_code = sy-ucomm.
  CLEAR sy-ucomm.
  PERFORM from_dynpro.
  CASE ok_code.
    WHEN 'BACK'.
      LEAVE SCREEN.
    WHEN 'CANCEL'.
      LEAVE SCREEN.
    WHEN OTHERS.
      gv_error = go_view->handle_0200( ok_code ).
      IF gv_error = 'E'.
        MESSAGE 'Eingabe prüfen' TYPE 'E'.
      ENDIF.
  ENDCASE.
ENDMODULE.

* ---------------------------------------------------------------
* Dynpro 0400: Kontoseite. Kopf mit Konto und Saldo, darunter alle Buchungen des Kontos in einer Tabellenkontrolle.
* Die Tabelle ist nur Anzeige. Einzelbuchung über F5, neue Buchung über F7 (Dynpro 0200).
* ---------------------------------------------------------------
MODULE status_0400 OUTPUT.
  SET PF-STATUS 'STATUS_0400'.
  go_view->refresh_saldo( ).
  go_view->kontoseite_zeilen( IMPORTING et_zeilen = gt_kz ).
  PERFORM to_dynpro.
ENDMODULE.

MODULE kz_pbo OUTPUT.
ENDMODULE.

MODULE kz_pai INPUT.
ENDMODULE.

MODULE user_command_0400 INPUT.
  ok_code = sy-ucomm.
  CLEAR sy-ucomm.
  PERFORM from_dynpro.
  CASE ok_code.
    WHEN 'BACK'.
      LEAVE SCREEN.
    WHEN 'SINGLE'.
      gv_ok = go_view->open_buchungen( ).
      IF gv_ok = 'X'.
        CALL SCREEN 0200.
        go_view->clear_info( ).
      ENDIF.
    WHEN 'NEWB'.
      go_view->neue_buchung( ).
      CALL SCREEN 0200.
      go_view->clear_info( ).
  ENDCASE.
ENDMODULE.

* ---------------------------------------------------------------
* Dynpro 0300: Bestätigung (Modalfenster)
* ---------------------------------------------------------------
MODULE status_0300 OUTPUT.
  SET PF-STATUS 'STATUS_0300'.
ENDMODULE.

MODULE user_command_0300 INPUT.
  ok_code = sy-ucomm.
  CLEAR sy-ucomm.
  CASE ok_code.
    WHEN 'YES'.
      gv_confirm = 'X'.
      LEAVE SCREEN.
    WHEN OTHERS.
      gv_confirm = ' '.
      LEAVE SCREEN.
  ENDCASE.
ENDMODULE.
