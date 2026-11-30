REPORT zcbam.

* CBAM-Zertifikatsprozess (Demo): Importpositionen, Standardwerte, Zertifikatsbewegungen, Quartalsprüfung.
* Typen kommen aus dem DDIC (Verzeichnis ddic/, abapc --ddic). Fachliche Vorlage und Festlegungen: README.md.
* Ausgabe nur im Dynpro (Infofeld). Es gibt keinen Bericht und keine WRITE-Ausgabe.

* Konstanten. Bagatellgrenze 50 t (Skizze: '50.000' mit Punkt als Dezimaltrenner).
* WORKAROUND FR-019: Die Skizze deklariert TYPE p mit Textwert '50.000'. abapc übernimmt den Literalwert als Text
* und ignoriert den Typ, daher hier ganzzahlig. Quartalsanteil als Prozent (50 von 100) statt 0.50.
CONSTANTS c_bagatell_t TYPE i VALUE 50.
CONSTANTS c_quartal_prozent TYPE i VALUE 50.

* Maske: Zustand der Dynpros 0100 (Übersicht), 0200 (Importposition) und 0300 (Bewegung).
* Die Dynpro-Felder (unten) sind nur die Brücke dorthin.
TYPES: BEGIN OF ty_maske,
         jahr     TYPE ze_gjahr,
         anzahl   TYPE i,
         netto    TYPE ze_net_mass_t,
         grenze   TYPE ze_net_mass_t,
         bagjn    TYPE c LENGTH 4,
         emb      TYPE ze_embedded_em_t,
         bed      TYPE ze_qty,
         best     TYPE ze_qty,
         quart    TYPE i,
         querg    TYPE c LENGTH 20,
         imp_id   TYPE i,
         iquart   TYPE i,
         zoll     TYPE c LENGTH 35,
         edat     TYPE ze_import_date,
         cn       TYPE ze_cn_code,
         sektor   TYPE ze_sector,
         land     TYPE ze_origin,
         lief     TYPE ze_supplier,
         anl      TYPE ze_installation_id,
         netimp   TYPE ze_net_mass_t,
         vem      TYPE ze_verified_em_per_t,
         bench    TYPE ze_benchmark,
         cbf      TYPE ze_cbam_factor,
         co2      TYPE ze_carbon_price_paid_t,
         embi     TYPE ze_embedded_em_t,
         art      TYPE c LENGTH 1,
         menge    TYPE ze_qty,
         preis    TYPE ze_price,
         betrag   TYPE ze_amount,
         info     TYPE c LENGTH 70,
       END OF ty_maske.

* Konvertierung des Berichtsjahrs (Datenelement ZE_GJAHR, Domäne ZD_GJAHR, CONVEXIT = ZCL_CBAM_GJAHR).
* output: intern 0000 wird als 0 angezeigt, sonst die Zahl ohne führende Nullen.
* input: Anzeige wird mit führenden Nullen auf vier Stellen gebracht. Leere Eingabe ergibt 0000.
CLASS zcl_cbam_gjahr DEFINITION.
  PUBLIC SECTION.
    CLASS-METHODS output IMPORTING iv_intern TYPE ze_gjahr RETURNING VALUE(rv_anzeige) TYPE c LENGTH 4.
    CLASS-METHODS input IMPORTING iv_anzeige TYPE c LENGTH 4 RETURNING VALUE(rv_intern) TYPE ze_gjahr.
ENDCLASS.

CLASS zcl_cbam_gjahr IMPLEMENTATION.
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

* Ausnahme der Validierung und der Service-Schicht. Der Text steht im Attribut.
CLASS lcx_cbam DEFINITION INHERITING FROM cx_static_check.
  PUBLIC SECTION.
    DATA mv_text TYPE c LENGTH 70.
ENDCLASS.

CLASS lcx_cbam IMPLEMENTATION.
ENDCLASS.

* Validierung der Eingaben. Reine Prüfungen, keine Datenbank, kein Dynpro.
CLASS lcl_validator DEFINITION.
  PUBLIC SECTION.
    METHODS check_jahr
      IMPORTING iv_jahr TYPE ze_gjahr
      RAISING lcx_cbam.
    METHODS check_quartal
      IMPORTING iv_quartal TYPE i
      RAISING lcx_cbam.
    METHODS check_import
      IMPORTING iv_quartal TYPE i
                iv_cn TYPE ze_cn_code
                iv_land TYPE ze_origin
                iv_netto TYPE ze_net_mass_t
      RAISING lcx_cbam.
    METHODS check_movement
      IMPORTING iv_art TYPE c LENGTH 1
                iv_menge TYPE ze_qty
                iv_preis TYPE ze_price
      RAISING lcx_cbam.
ENDCLASS.

CLASS lcl_validator IMPLEMENTATION.
  METHOD check_jahr.
    DATA lx TYPE REF TO lcx_cbam.
    IF iv_jahr IS INITIAL.
      CREATE OBJECT lx.
      lx->mv_text = 'Berichtsjahr fehlt.'.
      RAISE EXCEPTION lx.
    ENDIF.
  ENDMETHOD.

  METHOD check_quartal.
    DATA lx TYPE REF TO lcx_cbam.
    IF iv_quartal < 1 OR iv_quartal > 4.
      CREATE OBJECT lx.
      lx->mv_text = 'Quartal muss 1 bis 4 sein.'.
      RAISE EXCEPTION lx.
    ENDIF.
  ENDMETHOD.

  METHOD check_import.
    DATA lx TYPE REF TO lcx_cbam.
    IF iv_quartal < 1 OR iv_quartal > 4.
      CREATE OBJECT lx.
      lx->mv_text = 'Quartal muss 1 bis 4 sein.'.
      RAISE EXCEPTION lx.
    ENDIF.
    IF iv_cn IS INITIAL.
      CREATE OBJECT lx.
      lx->mv_text = 'KN-Code fehlt.'.
      RAISE EXCEPTION lx.
    ENDIF.
    IF iv_land IS INITIAL.
      CREATE OBJECT lx.
      lx->mv_text = 'Herkunftsland fehlt.'.
      RAISE EXCEPTION lx.
    ENDIF.
    IF iv_netto <= 0.
      CREATE OBJECT lx.
      lx->mv_text = 'Nettomasse muss größer 0 sein.'.
      RAISE EXCEPTION lx.
    ENDIF.
  ENDMETHOD.

  METHOD check_movement.
    DATA lx TYPE REF TO lcx_cbam.
    IF iv_art <> 'P' AND iv_art <> 'S' AND iv_art <> 'R'.
      CREATE OBJECT lx.
      lx->mv_text = 'Art muss P (Kauf), S (Abgabe) oder R (Rückkauf) sein.'.
      RAISE EXCEPTION lx.
    ENDIF.
    IF iv_menge <= 0.
      CREATE OBJECT lx.
      lx->mv_text = 'Menge muss größer 0 sein.'.
      RAISE EXCEPTION lx.
    ENDIF.
    IF iv_preis < 0.
      CREATE OBJECT lx.
      lx->mv_text = 'Preis darf nicht negativ sein.'.
      RAISE EXCEPTION lx.
    ENDIF.
  ENDMETHOD.
ENDCLASS.

* ---------------------------------------------------------------
* Vertrag der DAOs: je Tabelle ein Interface. Services kennen nur diese Interfaces.
* Listen kommen als Tabellenparameter, Importe nach Importnummer sortiert.
* Kein COMMIT WORK in den DAOs.
* ---------------------------------------------------------------
INTERFACE lif_dao_import.
  METHODS read
    IMPORTING iv_import_id TYPE ze_import_id
    EXPORTING es_import TYPE zcbam_import
              ev_found TYPE c.
  METHODS read_last
    EXPORTING es_import TYPE zcbam_import
              ev_found TYPE c.
  METHODS read_all_for
    IMPORTING iv_gjahr TYPE ze_gjahr
    EXPORTING et_imports TYPE TABLE OF zcbam_import.
  METHODS insert
    IMPORTING is_import TYPE zcbam_import
    EXPORTING ev_ok TYPE c.
  METHODS update
    IMPORTING is_import TYPE zcbam_import
    EXPORTING ev_ok TYPE c.
ENDINTERFACE.

INTERFACE lif_dao_defval.
  METHODS read
    IMPORTING iv_cn_code TYPE ze_cn_code
              iv_country TYPE ze_country
              iv_gjahr TYPE ze_gjahr
    EXPORTING es_defval TYPE zcbam_defval
              ev_found TYPE c.
ENDINTERFACE.

INTERFACE lif_dao_ledger.
  METHODS read_all_for
    IMPORTING iv_gjahr TYPE ze_gjahr
    EXPORTING et_movements TYPE TABLE OF zcbam_ledger.
  METHODS read_last
    EXPORTING es_movement TYPE zcbam_ledger
              ev_found TYPE c.
  METHODS insert
    IMPORTING is_movement TYPE zcbam_ledger
    EXPORTING ev_ok TYPE c.
ENDINTERFACE.

* ---------------------------------------------------------------
* DAO-Implementierungen: das einzige SQL. Jede implementiert ein Interface.
* Die Nummern werden als höchste vorhandene plus 1 vergeben (kein Nummernkreis, siehe README).
* ---------------------------------------------------------------
CLASS lcl_dao_import_sql DEFINITION.
  PUBLIC SECTION.
    INTERFACES lif_dao_import.
ENDCLASS.

CLASS lcl_dao_import_sql IMPLEMENTATION.
  METHOD lif_dao_import~read.
    SELECT SINGLE * FROM zcbam_import INTO es_import WHERE import_id = @iv_import_id.
    IF sy-subrc = 0.
      ev_found = 'X'.
    ELSE.
      ev_found = ' '.
    ENDIF.
  ENDMETHOD.

* WORKAROUND FR-018: Die Nummer ist MAX(import_id); der Aufruf ist die Ersatzform für ein Aggregat
* (kein MAX in Open SQL bei abapc). Hier nur die Zeile mit der höchsten Nummer.
  METHOD lif_dao_import~read_last.
    SELECT SINGLE * FROM zcbam_import INTO es_import ORDER BY import_id DESCENDING.
    IF sy-subrc = 0.
      ev_found = 'X'.
    ELSE.
      ev_found = ' '.
    ENDIF.
  ENDMETHOD.

  METHOD lif_dao_import~read_all_for.
    SELECT * FROM zcbam_import INTO TABLE et_imports WHERE gjahr = @iv_gjahr ORDER BY import_id.
  ENDMETHOD.

  METHOD lif_dao_import~insert.
    INSERT zcbam_import FROM is_import.
    IF sy-subrc = 0.
      ev_ok = 'X'.
    ELSE.
      ev_ok = ' '.
    ENDIF.
  ENDMETHOD.

  METHOD lif_dao_import~update.
    UPDATE zcbam_import FROM is_import.
    IF sy-subrc = 0.
      ev_ok = 'X'.
    ELSE.
      ev_ok = ' '.
    ENDIF.
  ENDMETHOD.
ENDCLASS.

CLASS lcl_dao_defval_sql DEFINITION.
  PUBLIC SECTION.
    INTERFACES lif_dao_defval.
ENDCLASS.

CLASS lcl_dao_defval_sql IMPLEMENTATION.
  METHOD lif_dao_defval~read.
    SELECT SINGLE * FROM zcbam_defval INTO es_defval
      WHERE cn_code = @iv_cn_code AND country = @iv_country AND gjahr = @iv_gjahr.
    IF sy-subrc = 0.
      ev_found = 'X'.
    ELSE.
      ev_found = ' '.
    ENDIF.
  ENDMETHOD.
ENDCLASS.

CLASS lcl_dao_ledger_sql DEFINITION.
  PUBLIC SECTION.
    INTERFACES lif_dao_ledger.
ENDCLASS.

CLASS lcl_dao_ledger_sql IMPLEMENTATION.
  METHOD lif_dao_ledger~read_all_for.
    SELECT * FROM zcbam_ledger INTO TABLE et_movements WHERE gjahr = @iv_gjahr ORDER BY movement_id.
  ENDMETHOD.

* WORKAROUND FR-018: Wie bei den Importen, die höchste Nummer statt MAX().
  METHOD lif_dao_ledger~read_last.
    SELECT SINGLE * FROM zcbam_ledger INTO es_movement ORDER BY movement_id DESCENDING.
    IF sy-subrc = 0.
      ev_found = 'X'.
    ELSE.
      ev_found = ' '.
    ENDIF.
  ENDMETHOD.

  METHOD lif_dao_ledger~insert.
    INSERT zcbam_ledger FROM is_movement.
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
    CLASS-METHODS get_import_dao
      RETURNING VALUE(ro_dao) TYPE REF TO lif_dao_import.
    CLASS-METHODS get_defval_dao
      RETURNING VALUE(ro_dao) TYPE REF TO lif_dao_defval.
    CLASS-METHODS get_ledger_dao
      RETURNING VALUE(ro_dao) TYPE REF TO lif_dao_ledger.
ENDCLASS.

CLASS lcl_dao_factory IMPLEMENTATION.
  METHOD get_import_dao.
    CREATE OBJECT ro_dao TYPE lcl_dao_import_sql.
  ENDMETHOD.

  METHOD get_defval_dao.
    CREATE OBJECT ro_dao TYPE lcl_dao_defval_sql.
  ENDMETHOD.

  METHOD get_ledger_dao.
    CREATE OBJECT ro_dao TYPE lcl_dao_ledger_sql.
  ENDMETHOD.
ENDCLASS.

* ---------------------------------------------------------------
* Service (Zertifikatsmanager): Anwendungsfälle und Transaktionsgrenzen (LUW).
* Prüfungen laufen vor dem ersten Schreibzugriff. Eine Ausnahme lcx_cbam geht an das View-Model.
* Summen: Der Compiler kennt keine Aggregate in Open SQL (FR-018). Die Summen sind Schleifen über die Zeilen.
* ---------------------------------------------------------------
CLASS lcl_cbam_cert_manager DEFINITION.
  PUBLIC SECTION.
    METHODS constructor
      IMPORTING iv_year TYPE ze_gjahr
                io_import_dao TYPE REF TO lif_dao_import
                io_defval_dao TYPE REF TO lif_dao_defval
                io_ledger_dao TYPE REF TO lif_dao_ledger.
    METHODS set_year
      IMPORTING iv_year TYPE ze_gjahr
      RAISING lcx_cbam.
    METHODS list_imports
      EXPORTING et_imports TYPE TABLE OF zcbam_import.
    METHODS read_import
      IMPORTING iv_import_id TYPE ze_import_id
      EXPORTING es_import TYPE zcbam_import
                ev_found TYPE c.
    METHODS save_import
      IMPORTING is_import TYPE zcbam_import
                iv_neu TYPE c
      EXPORTING ev_status TYPE c
                ev_import_id TYPE ze_import_id
      RAISING lcx_cbam.
    METHODS is_exempt
      RETURNING VALUE(rv_exempt) TYPE c.
    METHODS overview
      EXPORTING ev_anzahl TYPE i
                ev_netto TYPE ze_net_mass_t
                ev_emb TYPE ze_embedded_em_t
                ev_exempt TYPE c
                ev_bedarf TYPE ze_qty
                ev_bestand TYPE ze_qty
      RAISING lcx_cbam.
    METHODS calc_required_certs
      RETURNING VALUE(rv_certs) TYPE ze_qty
      RAISING lcx_cbam.
    METHODS check_quarter_holding
      IMPORTING iv_quarter TYPE i
      RETURNING VALUE(rv_ok) TYPE c
      RAISING lcx_cbam.
    METHODS cert_balance
      RETURNING VALUE(rv_bal) TYPE ze_qty.
    METHODS post_movement
      IMPORTING iv_type TYPE c LENGTH 1
                iv_qty TYPE ze_qty
                iv_price TYPE ze_price
      RAISING lcx_cbam.
  PRIVATE SECTION.
    DATA mv_year TYPE ze_gjahr.
    DATA mo_import TYPE REF TO lif_dao_import.
    DATA mo_defval TYPE REF TO lif_dao_defval.
    DATA mo_ledger TYPE REF TO lif_dao_ledger.
    DATA mo_val TYPE REF TO lcl_validator.
    METHODS netto_basis
      RETURNING VALUE(rv_mass) TYPE ze_net_mass_t.
* Eingebettete Emission, nur beim Sichern einer Importposition berechnet (Festlegung des Nutzers).
    METHODS embedded_emissions
      IMPORTING is_imp TYPE zcbam_import
      RETURNING VALUE(rv_em) TYPE ze_embedded_em_t
      RAISING lcx_cbam.
ENDCLASS.

CLASS lcl_cbam_cert_manager IMPLEMENTATION.
  METHOD constructor.
    mv_year = iv_year.
    mo_import = io_import_dao.
    mo_defval = io_defval_dao.
    mo_ledger = io_ledger_dao.
    CREATE OBJECT mo_val.
  ENDMETHOD.

  METHOD set_year.
    mo_val->check_jahr( iv_jahr = iv_year ).
    mv_year = iv_year.
  ENDMETHOD.

  METHOD list_imports.
    mo_import->read_all_for( EXPORTING iv_gjahr = mv_year IMPORTING et_imports = et_imports ).
  ENDMETHOD.

  METHOD read_import.
    mo_import->read( EXPORTING iv_import_id = iv_import_id IMPORTING es_import = es_import ev_found = ev_found ).
  ENDMETHOD.

* Eingebettete Emission je Import: verifizierter Wert mal Nettomasse, sonst Standardwert mal Nettomasse.
* Fehlt beides, ist das eine Ausnahme (nicht still 0).
  METHOD embedded_emissions.
    DATA ls_def TYPE zcbam_defval.
    DATA lv_found TYPE c LENGTH 1.
    DATA lx TYPE REF TO lcx_cbam.
    IF is_imp-verified_em_per_t IS INITIAL.
      mo_defval->read( EXPORTING iv_cn_code = is_imp-cn_code iv_country = is_imp-origin iv_gjahr = mv_year
                       IMPORTING es_defval = ls_def ev_found = lv_found ).
      IF lv_found = 'X'.
        rv_em = is_imp-net_mass_t * ls_def-default_em_per_t.
      ELSE.
        CREATE OBJECT lx.
        lx->mv_text = 'Kein verifizierter Wert und kein Standardwert für KN-Code und Land.'.
        RAISE EXCEPTION lx.
      ENDIF.
    ELSE.
      rv_em = is_imp-net_mass_t * is_imp-verified_em_per_t.
    ENDIF.
  ENDMETHOD.

* Nettomasse für die Bagatellgrenze: ohne die Sektoren H2 und EL (Skizze).
* WORKAROUND FR-018: Skizze nutzt SUM( net_mass_t ) mit WHERE; hier Schleife über alle Importe des Jahres.
  METHOD netto_basis.
    DATA lt_imp TYPE TABLE OF zcbam_import.
    DATA ls_imp TYPE zcbam_import.
    rv_mass = 0.
    list_imports( IMPORTING et_imports = lt_imp ).
    LOOP AT lt_imp INTO ls_imp.
      IF ls_imp-sector <> 'H2' AND ls_imp-sector <> 'EL'.
        rv_mass = rv_mass + ls_imp-net_mass_t.
      ENDIF.
    ENDLOOP.
  ENDMETHOD.

* Bagatellfall: die Nettomasse liegt innerhalb der Bagatellgrenze. Ergebnis 'X' oder ' '.
  METHOD is_exempt.
    DATA lv_mass TYPE ze_net_mass_t.
    lv_mass = netto_basis( ).
    IF lv_mass <= c_bagatell_t.
      rv_exempt = 'X'.
    ELSE.
      rv_exempt = ' '.
    ENDIF.
  ENDMETHOD.

  METHOD overview.
    DATA lt_imp TYPE TABLE OF zcbam_import.
    DATA ls_imp TYPE zcbam_import.
    DATA lv_n TYPE i.
    DATA lv_emb TYPE ze_embedded_em_t.
    list_imports( IMPORTING et_imports = lt_imp ).
    DESCRIBE TABLE lt_imp LINES lv_n.
    ev_anzahl = lv_n.
    lv_emb = 0.
* WORKAROUND FR-018: Skizze nutzt SUM( embedded_em_t ); hier Schleife.
    LOOP AT lt_imp INTO ls_imp.
      lv_emb = lv_emb + ls_imp-embedded_em_t.
    ENDLOOP.
    ev_emb = lv_emb.
    ev_netto = netto_basis( ).
    ev_exempt = is_exempt( ).
    ev_bedarf = calc_required_certs( ).
    ev_bestand = cert_balance( ).
  ENDMETHOD.

* Zertifikatsbedarf nach Skizze: je Import max(0, eingebettet - kostenlose Zuteilung - CO2-Preis).
* Gerechnet wird mit den gespeicherten Werten der Importposition (embedded_em_t, benchmark, cbam_factor,
* carbon_price_paid_t). Sektoren H2 und EL zählen nicht mit (Festlegung des Nutzers, wie bei der Bagatellgrenze).
* Im Bagatellfall ist der Bedarf 0.
  METHOD calc_required_certs.
    DATA lv_exempt TYPE c LENGTH 1.
    DATA lt_imp TYPE TABLE OF zcbam_import.
    DATA ls_imp TYPE zcbam_import.
    DATA lv_em TYPE ze_embedded_em_t.
    DATA lv_free TYPE ze_embedded_em_t.
    DATA lv_paid TYPE ze_embedded_em_t.
    DATA lv_diff TYPE ze_embedded_em_t.
    rv_certs = 0.
    lv_exempt = is_exempt( ).
    IF lv_exempt = ' '.
      list_imports( IMPORTING et_imports = lt_imp ).
      LOOP AT lt_imp INTO ls_imp.
        IF ls_imp-sector <> 'H2' AND ls_imp-sector <> 'EL'.
          lv_em = ls_imp-embedded_em_t.
* Abzug kostenlose Zuteilung (vereinfacht nach Skizze: Benchmark mal CBAM-Faktor mal Nettomasse).
          lv_free = ls_imp-net_mass_t * ls_imp-benchmark * ls_imp-cbam_factor.
* Abzug im Drittland nachweislich gezahlter CO2-Preis (in t umgerechnet).
          lv_paid = ls_imp-carbon_price_paid_t.
          lv_diff = lv_em - lv_free - lv_paid.
          IF lv_diff > 0.
            rv_certs = rv_certs + lv_diff.
          ENDIF.
        ENDIF.
      ENDLOOP.
    ENDIF.
  ENDMETHOD.

* Quartalsprüfung: Bestand >= 50 % der bis zum Quartal eingebetteten Emissionen (Stand der Skizze).
  METHOD check_quarter_holding.
    DATA lt_imp TYPE TABLE OF zcbam_import.
    DATA ls_imp TYPE zcbam_import.
    DATA lv_ytd TYPE ze_embedded_em_t.
    DATA lv_soll TYPE ze_qty.
    DATA lv_bal TYPE ze_qty.
    mo_val->check_quartal( iv_quartal = iv_quarter ).
    list_imports( IMPORTING et_imports = lt_imp ).
    lv_ytd = 0.
* WORKAROUND FR-018: Skizze nutzt SUM( embedded_em_t ) mit quarter <= Quartal; hier Schleife.
    LOOP AT lt_imp INTO ls_imp.
      IF ls_imp-quarter <= iv_quarter.
        lv_ytd = lv_ytd + ls_imp-embedded_em_t.
      ENDIF.
    ENDLOOP.
    lv_bal = cert_balance( ).
    lv_soll = lv_ytd * c_quartal_prozent / 100.
    IF lv_bal >= lv_soll.
      rv_ok = 'X'.
    ELSE.
      rv_ok = ' '.
    ENDIF.
  ENDMETHOD.

* Bestand: Kauf (P) erhöht, Abgabe (S) und Rückkauf (R) verringern.
* WORKAROUND FR-018: SUM( CASE ... ) als Schleife, da Aggregate fehlen.
  METHOD cert_balance.
    DATA lt_mov TYPE TABLE OF zcbam_ledger.
    DATA ls_mov TYPE zcbam_ledger.
    rv_bal = 0.
    mo_ledger->read_all_for( EXPORTING iv_gjahr = mv_year IMPORTING et_movements = lt_mov ).
    LOOP AT lt_mov INTO ls_mov.
      IF ls_mov-mvt_type = 'P'.
        rv_bal = rv_bal + ls_mov-qty.
      ELSE.
        rv_bal = rv_bal - ls_mov-qty.
      ENDIF.
    ENDLOOP.
  ENDMETHOD.

* Import anlegen oder ändern. Nummer bei Neuanlage: höchste plus 1. Bei Änderung bleiben die Felder
* verification_ref und carbon_price_proof erhalten (sie stehen nicht im Dynpro).
  METHOD save_import.
    DATA ls_imp TYPE zcbam_import.
    DATA ls_alt TYPE zcbam_import.
    DATA lv_found TYPE c LENGTH 1.
    DATA lv_ok TYPE c LENGTH 1.
    DATA lv_em TYPE ze_embedded_em_t.
    mo_val->check_import( iv_quartal = is_import-quarter iv_cn = is_import-cn_code
                          iv_land = is_import-origin iv_netto = is_import-net_mass_t ).
    ls_imp = is_import.
    ls_imp-gjahr = mv_year.
    lv_em = embedded_emissions( is_imp = ls_imp ).
    ls_imp-embedded_em_t = lv_em.
    IF ls_imp-verified_em_per_t IS INITIAL.
      ls_imp-em_source = 'D'.
    ELSE.
      ls_imp-em_source = 'V'.
    ENDIF.
    ls_imp-status = 'A'.
    IF iv_neu = 'X'.
      mo_import->read_last( IMPORTING es_import = ls_alt ev_found = lv_found ).
      IF lv_found = 'X'.
        ls_imp-import_id = ls_alt-import_id + 1.
      ELSE.
        ls_imp-import_id = 1.
      ENDIF.
      mo_import->insert( EXPORTING is_import = ls_imp IMPORTING ev_ok = lv_ok ).
      IF lv_ok = 'X'.
        ev_status = 'O'.
      ELSE.
        ev_status = 'F'.
      ENDIF.
    ELSE.
      mo_import->read( EXPORTING iv_import_id = ls_imp-import_id IMPORTING es_import = ls_alt ev_found = lv_found ).
      IF lv_found = 'X'.
        ls_imp-verification_ref = ls_alt-verification_ref.
        ls_imp-carbon_price_proof = ls_alt-carbon_price_proof.
        mo_import->update( EXPORTING is_import = ls_imp IMPORTING ev_ok = lv_ok ).
        IF lv_ok = 'X'.
          ev_status = 'O'.
        ELSE.
          ev_status = 'F'.
        ENDIF.
      ELSE.
        ev_status = 'U'.
      ENDIF.
    ENDIF.
    ev_import_id = ls_imp-import_id.
    IF ev_status = 'O'.
      COMMIT WORK.
    ELSE.
      ROLLBACK WORK.
    ENDIF.
  ENDMETHOD.

* Bewegung buchen. Abgabe und Rückkauf nur bis zum vorhandenen Bestand. Eine Ausnahme vor dem Schreiben.
  METHOD post_movement.
    DATA ls_mov TYPE zcbam_ledger.
    DATA ls_last TYPE zcbam_ledger.
    DATA lv_found TYPE c LENGTH 1.
    DATA lv_ok TYPE c LENGTH 1.
    DATA lv_bal TYPE ze_qty.
    DATA lx TYPE REF TO lcx_cbam.
    mo_val->check_movement( iv_art = iv_type iv_menge = iv_qty iv_preis = iv_price ).
    IF iv_type = 'S' OR iv_type = 'R'.
      lv_bal = cert_balance( ).
      IF iv_qty > lv_bal.
        CREATE OBJECT lx.
        lx->mv_text = 'Menge übersteigt den Zertifikatsbestand.'.
        RAISE EXCEPTION lx.
      ENDIF.
    ENDIF.
    mo_ledger->read_last( IMPORTING es_movement = ls_last ev_found = lv_found ).
    IF lv_found = 'X'.
      ls_mov-movement_id = ls_last-movement_id + 1.
    ELSE.
      ls_mov-movement_id = 1.
    ENDIF.
    ls_mov-gjahr = mv_year.
    ls_mov-mvt_type = iv_type.
    ls_mov-qty = iv_qty.
    ls_mov-price = iv_price.
    ls_mov-amount = iv_qty * iv_price.
    ls_mov-currency = 'EUR'.
    ls_mov-created_on = sy-datum.
    mo_ledger->insert( EXPORTING is_movement = ls_mov IMPORTING ev_ok = lv_ok ).
    IF lv_ok = 'X'.
      COMMIT WORK.
    ELSE.
      ROLLBACK WORK.
      CREATE OBJECT lx.
      lx->mv_text = 'Bewegung konnte nicht gebucht werden.'.
      RAISE EXCEPTION lx.
    ENDIF.
  ENDMETHOD.
ENDCLASS.

* ---------------------------------------------------------------
* View-Model: Zustand der Bildschirme und Entscheidungen zu Tasten. Kein SQL, kein Dynpro.
* Prüfungen laufen im Service. Das View-Model fängt lcx_cbam am TRY und gibt die Meldung ins Infofeld.
* Das Dynpro liest und schreibt ms_maske über die Formen to_dynpro und from_dynpro.
* ---------------------------------------------------------------
CLASS lcl_cbam_view DEFINITION.
  PUBLIC SECTION.
    DATA ms_maske TYPE ty_maske.

    METHODS constructor
      IMPORTING io_service TYPE REF TO lcl_cbam_cert_manager.
    METHODS start
      IMPORTING iv_jahr TYPE ze_gjahr.
    METHODS refresh_0100.
    METHODS handle_0100
      IMPORTING iv_ucomm TYPE c LENGTH 70
      RETURNING VALUE(rv_next) TYPE c.
    METHODS handle_0200
      IMPORTING iv_ucomm TYPE c LENGTH 70.
    METHODS handle_0300
      IMPORTING iv_ucomm TYPE c LENGTH 70.
    METHODS refresh_0300.
    METHODS clear_info.
  PRIVATE SECTION.
    DATA mo_service TYPE REF TO lcl_cbam_cert_manager.
    DATA mv_inew TYPE c LENGTH 1.

    METHODS open_imports.
    METHODS open_bewegung.
    METHODS show_import
      IMPORTING iv_import_id TYPE ze_import_id.
    METHODS new_import.
    METHODS move_import
      IMPORTING iv_step TYPE i.
    METHODS save_import.
    METHODS maske_to_import
      EXPORTING es_imp TYPE zcbam_import.
    METHODS buchen.
ENDCLASS.

CLASS lcl_cbam_view IMPLEMENTATION.
  METHOD constructor.
    mo_service = io_service.
    mv_inew = ' '.
  ENDMETHOD.

  METHOD start.
    ms_maske-jahr = iv_jahr.
    ms_maske-info = ' '.
  ENDMETHOD.

  METHOD clear_info.
    ms_maske-info = ' '.
  ENDMETHOD.

* Übersicht: alle Werte neu aus dem Service. Bei einer Ausnahme bleibt die Meldung im Infofeld.
  METHOD refresh_0100.
    DATA lx TYPE REF TO lcx_cbam.
    DATA lv_anz TYPE i.
    DATA lv_netto TYPE ze_net_mass_t.
    DATA lv_emb TYPE ze_embedded_em_t.
    DATA lv_exempt TYPE c LENGTH 1.
    DATA lv_bedarf TYPE ze_qty.
    DATA lv_bestand TYPE ze_qty.
    TRY.
        mo_service->overview( IMPORTING ev_anzahl = lv_anz ev_netto = lv_netto ev_emb = lv_emb
                                        ev_exempt = lv_exempt ev_bedarf = lv_bedarf ev_bestand = lv_bestand ).
        ms_maske-anzahl = lv_anz.
        ms_maske-netto = lv_netto.
        ms_maske-grenze = c_bagatell_t.
        ms_maske-emb = lv_emb.
        IF lv_exempt = 'X'.
          ms_maske-bagjn = 'ja'.
        ELSE.
          ms_maske-bagjn = 'nein'.
        ENDIF.
        ms_maske-bed = lv_bedarf.
        ms_maske-best = lv_bestand.
      CATCH lcx_cbam INTO lx.
        ms_maske-info = lx->mv_text.
    ENDTRY.
  ENDMETHOD.

* Eingaben der Übersicht. Berichtsjahr wird vor jeder Taste an den Service gegeben.
  METHOD handle_0100.
    DATA lx TYPE REF TO lcx_cbam.
    DATA lv_ok TYPE c LENGTH 1.
    DATA lv_quer TYPE c LENGTH 1.
    rv_next = ' '.
    ms_maske-info = ' '.
    lv_ok = 'X'.
    TRY.
        mo_service->set_year( iv_year = ms_maske-jahr ).
      CATCH lcx_cbam INTO lx.
        ms_maske-info = lx->mv_text.
        lv_ok = ' '.
    ENDTRY.
    IF lv_ok = 'X'.
      CASE iv_ucomm.
        WHEN 'QPRUEF'.
          TRY.
              lv_quer = mo_service->check_quarter_holding( iv_quarter = ms_maske-quart ).
              IF lv_quer = 'X'.
                ms_maske-querg = 'erfüllt'.
              ELSE.
                ms_maske-querg = 'nicht erfüllt'.
              ENDIF.
            CATCH lcx_cbam INTO lx.
              ms_maske-querg = ' '.
              ms_maske-info = lx->mv_text.
          ENDTRY.
        WHEN 'IMPORTE'.
          open_imports( ).
          rv_next = 'I'.
        WHEN 'ZERT'.
          open_bewegung( ).
          rv_next = 'Z'.
        WHEN OTHERS.
          ms_maske-querg = ' '.
      ENDCASE.
    ENDIF.
  ENDMETHOD.

  METHOD open_imports.
    DATA lt_imp TYPE TABLE OF zcbam_import.
    DATA ls_imp TYPE zcbam_import.
    DATA lv_n TYPE i.
    DATA lv_id TYPE ze_import_id.
    mo_service->list_imports( IMPORTING et_imports = lt_imp ).
    DESCRIBE TABLE lt_imp LINES lv_n.
    IF lv_n = 0.
      new_import( ).
      ms_maske-info = 'Noch keine Importe. Neue Position erfassen, dann F2 sichern.'.
    ELSE.
      LOOP AT lt_imp INTO ls_imp.
        lv_id = ls_imp-import_id.
        EXIT.
      ENDLOOP.
      show_import( lv_id ).
    ENDIF.
  ENDMETHOD.

* Eine gespeicherte Importposition in die Maske holen.
  METHOD show_import.
    DATA ls_imp TYPE zcbam_import.
    DATA lv_found TYPE c LENGTH 1.
    mo_service->read_import( EXPORTING iv_import_id = iv_import_id IMPORTING es_import = ls_imp ev_found = lv_found ).
    IF lv_found = 'X'.
      mv_inew = ' '.
      ms_maske-imp_id = ls_imp-import_id.
      ms_maske-iquart = ls_imp-quarter.
      ms_maske-zoll = ls_imp-customs_doc.
      ms_maske-edat = ls_imp-import_date.
      ms_maske-cn = ls_imp-cn_code.
      ms_maske-sektor = ls_imp-sector.
      ms_maske-land = ls_imp-origin.
      ms_maske-lief = ls_imp-supplier.
      ms_maske-anl = ls_imp-installation_id.
      ms_maske-netimp = ls_imp-net_mass_t.
      ms_maske-vem = ls_imp-verified_em_per_t.
      ms_maske-bench = ls_imp-benchmark.
      ms_maske-cbf = ls_imp-cbam_factor.
      ms_maske-co2 = ls_imp-carbon_price_paid_t.
      ms_maske-embi = ls_imp-embedded_em_t.
    ELSE.
      ms_maske-info = 'Import nicht gefunden.'.
    ENDIF.
  ENDMETHOD.

  METHOD new_import.
    mv_inew = 'X'.
    CLEAR ms_maske-imp_id.
    CLEAR ms_maske-iquart.
    CLEAR ms_maske-zoll.
    CLEAR ms_maske-edat.
    CLEAR ms_maske-cn.
    CLEAR ms_maske-sektor.
    CLEAR ms_maske-land.
    CLEAR ms_maske-lief.
    CLEAR ms_maske-anl.
    CLEAR ms_maske-netimp.
    CLEAR ms_maske-vem.
    CLEAR ms_maske-bench.
    CLEAR ms_maske-cbf.
    CLEAR ms_maske-co2.
    CLEAR ms_maske-embi.
  ENDMETHOD.

* Vorherige (iv_step < 0) oder nächste Position. Die Liste ist nach der Importnummer sortiert.
* Bei einer neuen, noch nicht gesicherten Position geht F5 zur letzten Importposition.
  METHOD move_import.
    DATA lt_imp TYPE TABLE OF zcbam_import.
    DATA ls_imp TYPE zcbam_import.
    DATA lv_ziel TYPE ze_import_id.
    DATA lv_found TYPE c LENGTH 1.
    mo_service->list_imports( IMPORTING et_imports = lt_imp ).
    lv_found = ' '.
    IF mv_inew = 'X'.
      IF iv_step < 0.
        LOOP AT lt_imp INTO ls_imp.
          lv_ziel = ls_imp-import_id.
          lv_found = 'X'.
        ENDLOOP.
      ENDIF.
    ELSE.
      IF iv_step > 0.
        LOOP AT lt_imp INTO ls_imp.
          IF ls_imp-import_id > ms_maske-imp_id.
            lv_ziel = ls_imp-import_id.
            lv_found = 'X'.
            EXIT.
          ENDIF.
        ENDLOOP.
      ELSE.
        LOOP AT lt_imp INTO ls_imp.
          IF ls_imp-import_id < ms_maske-imp_id.
            lv_ziel = ls_imp-import_id.
            lv_found = 'X'.
          ENDIF.
        ENDLOOP.
      ENDIF.
    ENDIF.
    IF lv_found = 'X'.
      show_import( lv_ziel ).
    ELSE.
      ms_maske-info = 'Keine weitere Position in dieser Richtung.'.
    ENDIF.
  ENDMETHOD.

  METHOD maske_to_import.
    CLEAR es_imp.
    es_imp-import_id = ms_maske-imp_id.
    es_imp-quarter = ms_maske-iquart.
    es_imp-customs_doc = ms_maske-zoll.
    es_imp-import_date = ms_maske-edat.
    es_imp-cn_code = ms_maske-cn.
    es_imp-sector = ms_maske-sektor.
    es_imp-origin = ms_maske-land.
    es_imp-supplier = ms_maske-lief.
    es_imp-installation_id = ms_maske-anl.
    es_imp-net_mass_t = ms_maske-netimp.
    es_imp-verified_em_per_t = ms_maske-vem.
    es_imp-benchmark = ms_maske-bench.
    es_imp-cbam_factor = ms_maske-cbf.
    es_imp-carbon_price_paid_t = ms_maske-co2.
  ENDMETHOD.

  METHOD save_import.
    DATA ls_imp TYPE zcbam_import.
    DATA lv_status TYPE c LENGTH 1.
    DATA lv_id TYPE ze_import_id.
    DATA lv_neu TYPE c LENGTH 1.
    DATA lx TYPE REF TO lcx_cbam.
    maske_to_import( IMPORTING es_imp = ls_imp ).
    lv_neu = mv_inew.
    TRY.
        mo_service->save_import( EXPORTING is_import = ls_imp iv_neu = lv_neu
                                 IMPORTING ev_status = lv_status ev_import_id = lv_id ).
        IF lv_status = 'O'.
          show_import( lv_id ).
          ms_maske-info = 'Import gesichert.'.
        ELSEIF lv_status = 'U'.
          ms_maske-info = 'Import ist nicht mehr vorhanden.'.
        ELSE.
          ms_maske-info = 'Import konnte nicht gespeichert werden.'.
        ENDIF.
      CATCH lcx_cbam INTO lx.
        ms_maske-info = lx->mv_text.
    ENDTRY.
  ENDMETHOD.

  METHOD handle_0200.
    ms_maske-info = ' '.
    CASE iv_ucomm.
      WHEN 'SAVE'.
        save_import( ).
      WHEN 'PREV'.
        move_import( -1 ).
      WHEN 'NEXT'.
        move_import( 1 ).
      WHEN 'NEW'.
        new_import( ).
        ms_maske-info = 'Neue Position: Daten eingeben, dann F2 sichern.'.
      WHEN OTHERS.
        " Enter: keine Berechnung. Die eingebettete Emission wird nur beim Sichern berechnet.
        ms_maske-info = ' '.
    ENDCASE.
  ENDMETHOD.

  METHOD open_bewegung.
    ms_maske-art = ' '.
    CLEAR ms_maske-menge.
    CLEAR ms_maske-preis.
    CLEAR ms_maske-betrag.
    ms_maske-info = ' '.
  ENDMETHOD.

  METHOD refresh_0300.
    ms_maske-best = mo_service->cert_balance( ).
    ms_maske-betrag = ms_maske-menge * ms_maske-preis.
  ENDMETHOD.

  METHOD handle_0300.
    ms_maske-info = ' '.
    CASE iv_ucomm.
      WHEN 'SAVE'.
        buchen( ).
      WHEN OTHERS.
        ms_maske-info = ' '.
    ENDCASE.
  ENDMETHOD.

  METHOD buchen.
    DATA lx TYPE REF TO lcx_cbam.
    TRY.
        mo_service->post_movement( iv_type = ms_maske-art iv_qty = ms_maske-menge iv_price = ms_maske-preis ).
        ms_maske-info = 'Bewegung gebucht.'.
        CLEAR ms_maske-art.
        CLEAR ms_maske-menge.
        CLEAR ms_maske-preis.
        CLEAR ms_maske-betrag.
      CATCH lcx_cbam INTO lx.
        ms_maske-info = lx->mv_text.
    ENDTRY.
  ENDMETHOD.
ENDCLASS.

* ---------------------------------------------------------------
* Glue: Dynpro-Felder (Namen wie in prog.dynp). Sie werden nur in den Formen und Modulen kopiert.
* Der Dynpro-Name ist f + Maskenname, bei Feldern mit gleichem Namen gilt dieselbe Zuordnung.
* ---------------------------------------------------------------
DATA: fjahr     TYPE ze_gjahr,
      fanz      TYPE i,
      fnetto    TYPE ze_net_mass_t,
      fgrenze   TYPE ze_net_mass_t,
      fbagjn    TYPE c LENGTH 4,
      femb      TYPE ze_embedded_em_t,
      fbed      TYPE ze_qty,
      fbest     TYPE ze_qty,
      fquart    TYPE i,
      fqerg     TYPE c LENGTH 20,
      fimpid    TYPE i,
      fiquart   TYPE i,
      fzoll     TYPE c LENGTH 35,
      fedat     TYPE ze_import_date,
      fcn       TYPE ze_cn_code,
      fsek      TYPE ze_sector,
      fland     TYPE ze_origin,
      flief     TYPE ze_supplier,
      fanl      TYPE ze_installation_id,
      fnetimp   TYPE ze_net_mass_t,
      fvem      TYPE ze_verified_em_per_t,
      fbench    TYPE ze_benchmark,
      fcbf      TYPE ze_cbam_factor,
      fco2      TYPE ze_carbon_price_paid_t,
      fembi     TYPE ze_embedded_em_t,
      fart      TYPE c LENGTH 1,
      fmenge    TYPE ze_qty,
      fpreis    TYPE ze_price,
      fbetrag   TYPE ze_amount,
      finfo     TYPE c LENGTH 70.

DATA ok_code TYPE c LENGTH 70.
DATA gv_next TYPE c LENGTH 1.
DATA gv_jahr TYPE ze_gjahr.
DATA go_dao_import TYPE REF TO lif_dao_import.
DATA go_dao_defval TYPE REF TO lif_dao_defval.
DATA go_dao_ledger TYPE REF TO lif_dao_ledger.
DATA go_service TYPE REF TO lcl_cbam_cert_manager.
DATA go_view TYPE REF TO lcl_cbam_view.

START-OF-SELECTION.
  gv_jahr = '2026'.
  go_dao_import = lcl_dao_factory=>get_import_dao( ).
  go_dao_defval = lcl_dao_factory=>get_defval_dao( ).
  go_dao_ledger = lcl_dao_factory=>get_ledger_dao( ).
  CREATE OBJECT go_service EXPORTING iv_year = gv_jahr io_import_dao = go_dao_import
                                     io_defval_dao = go_dao_defval io_ledger_dao = go_dao_ledger.
  CREATE OBJECT go_view EXPORTING io_service = go_service.
  go_view->start( iv_jahr = gv_jahr ).
  PERFORM to_dynpro.
  CALL SCREEN 0100.

* Kopien zwischen Dynpro-Feldern und Maske. PBO kopiert in das Dynpro, PAI zurück in die Maske.
* Nur die Eingabefelder gehen zurück. Ausgabefelder bleiben beim Programm.
FORM to_dynpro.
  fjahr = go_view->ms_maske-jahr.
  fanz = go_view->ms_maske-anzahl.
  fnetto = go_view->ms_maske-netto.
  fgrenze = go_view->ms_maske-grenze.
  fbagjn = go_view->ms_maske-bagjn.
  femb = go_view->ms_maske-emb.
  fbed = go_view->ms_maske-bed.
  fbest = go_view->ms_maske-best.
  fquart = go_view->ms_maske-quart.
  fqerg = go_view->ms_maske-querg.
  fimpid = go_view->ms_maske-imp_id.
  fiquart = go_view->ms_maske-iquart.
  fzoll = go_view->ms_maske-zoll.
  fedat = go_view->ms_maske-edat.
  fcn = go_view->ms_maske-cn.
  fsek = go_view->ms_maske-sektor.
  fland = go_view->ms_maske-land.
  flief = go_view->ms_maske-lief.
  fanl = go_view->ms_maske-anl.
  fnetimp = go_view->ms_maske-netimp.
  fvem = go_view->ms_maske-vem.
  fbench = go_view->ms_maske-bench.
  fcbf = go_view->ms_maske-cbf.
  fco2 = go_view->ms_maske-co2.
  fembi = go_view->ms_maske-embi.
  fart = go_view->ms_maske-art.
  fmenge = go_view->ms_maske-menge.
  fpreis = go_view->ms_maske-preis.
  fbetrag = go_view->ms_maske-betrag.
  finfo = go_view->ms_maske-info.
ENDFORM.

FORM from_dynpro.
  go_view->ms_maske-jahr = fjahr.
  go_view->ms_maske-quart = fquart.
  go_view->ms_maske-iquart = fiquart.
  go_view->ms_maske-zoll = fzoll.
  go_view->ms_maske-edat = fedat.
  go_view->ms_maske-cn = fcn.
  go_view->ms_maske-sektor = fsek.
  go_view->ms_maske-land = fland.
  go_view->ms_maske-lief = flief.
  go_view->ms_maske-anl = fanl.
  go_view->ms_maske-netimp = fnetimp.
  go_view->ms_maske-vem = fvem.
  go_view->ms_maske-bench = fbench.
  go_view->ms_maske-cbf = fcbf.
  go_view->ms_maske-co2 = fco2.
  go_view->ms_maske-art = fart.
  go_view->ms_maske-menge = fmenge.
  go_view->ms_maske-preis = fpreis.
ENDFORM.

* ---------------------------------------------------------------
* Dynpro 0100: Übersicht
* ---------------------------------------------------------------
MODULE status_0100 OUTPUT.
  SET PF-STATUS 'STATUS_0100'.
  go_view->refresh_0100( ).
  PERFORM to_dynpro.
ENDMODULE.

MODULE user_command_0100 INPUT.
  ok_code = sy-ucomm.
  CLEAR sy-ucomm.
  PERFORM from_dynpro.
  CASE ok_code.
    WHEN 'BACK'.
      LEAVE TO SCREEN 0.
    WHEN OTHERS.
      gv_next = go_view->handle_0100( ok_code ).
      IF gv_next = 'I'.
        CALL SCREEN 0200.
        go_view->clear_info( ).
      ENDIF.
      IF gv_next = 'Z'.
        CALL SCREEN 0300.
        go_view->clear_info( ).
      ENDIF.
  ENDCASE.
ENDMODULE.

* ---------------------------------------------------------------
* Dynpro 0200: Importposition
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
    WHEN OTHERS.
      go_view->handle_0200( ok_code ).
  ENDCASE.
ENDMODULE.

* ---------------------------------------------------------------
* Dynpro 0300: Zertifikatsbewegung
* ---------------------------------------------------------------
MODULE status_0300 OUTPUT.
  SET PF-STATUS 'STATUS_0300'.
  go_view->refresh_0300( ).
  PERFORM to_dynpro.
ENDMODULE.

MODULE user_command_0300 INPUT.
  ok_code = sy-ucomm.
  CLEAR sy-ucomm.
  PERFORM from_dynpro.
  CASE ok_code.
    WHEN 'BACK'.
      LEAVE SCREEN.
    WHEN OTHERS.
      go_view->handle_0300( ok_code ).
  ENDCASE.
ENDMODULE.
