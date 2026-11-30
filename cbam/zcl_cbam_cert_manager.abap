"! Skizze: CBAM-Zertifikatsverwaltung (nicht getestet, vereinfacht)
"! Annahmen: Z-Tabellen ZCBAM_IMPORT (Importpositionen),
"!           ZCBAM_DEFVAL (Standardwerte je KN-Code/Land),
"!           ZCBAM_LEDGER (Zertifikatsbewegungen)
CLASS zcl_cbam_cert_manager DEFINITION PUBLIC FINAL CREATE PUBLIC.
  PUBLIC SECTION.
    TYPES: ty_tco2 TYPE p LENGTH 15 DECIMALS 3,
           ty_eur  TYPE p LENGTH 15 DECIMALS 2.

    CONSTANTS c_threshold_t TYPE ty_tco2 VALUE '50.000'. "Bagatellgrenze Masse
    CONSTANTS c_quarter_pct TYPE p DECIMALS 2 VALUE '0.50'. "Haltepflicht ab 2027

    METHODS constructor IMPORTING iv_year TYPE gjahr.
    METHODS is_exempt RETURNING VALUE(rv_exempt) TYPE abap_bool.
    METHODS calc_required_certs RETURNING VALUE(rv_certs) TYPE ty_tco2.
    METHODS check_quarter_holding IMPORTING iv_quarter TYPE i
                                  RETURNING VALUE(rv_ok) TYPE abap_bool.
    METHODS post_movement IMPORTING iv_type  TYPE char1  "P=Kauf S=Abgabe R=Rückkauf
                                    iv_qty   TYPE ty_tco2
                                    iv_price TYPE ty_eur.
  PRIVATE SECTION.
    DATA mv_year TYPE gjahr.
    METHODS embedded_emissions IMPORTING is_imp TYPE zcbam_import
                               RETURNING VALUE(rv_em) TYPE ty_tco2.
    METHODS cert_balance RETURNING VALUE(rv_bal) TYPE ty_tco2.
ENDCLASS.

CLASS zcl_cbam_cert_manager IMPLEMENTATION.
  METHOD constructor.
    mv_year = iv_year.
  ENDMETHOD.

  METHOD is_exempt.
    " 1) Bagatellgrenze: kumulierte Nettomasse aller CBAM-Waren pro Jahr
    SELECT SUM( net_mass_t ) FROM zcbam_import
      WHERE gjahr = @mv_year AND sector <> 'H2' AND sector <> 'EL'
      INTO @DATA(lv_mass).
    rv_exempt = xsdbool( lv_mass <= c_threshold_t ).
  ENDMETHOD.

  METHOD embedded_emissions.
    " 2) Tatsächliche (verifizierte) Werte des Lieferanten, sonst Standardwert
    IF is_imp-verified_em_per_t IS NOT INITIAL.
      rv_em = is_imp-net_mass_t * is_imp-verified_em_per_t.
    ELSE.
      SELECT SINGLE default_em_per_t FROM zcbam_defval
        WHERE cn_code = @is_imp-cn_code AND country = @is_imp-origin
          AND gjahr = @mv_year
        INTO @DATA(lv_def).                 "enthält bereits den Aufschlag
      rv_em = is_imp-net_mass_t * lv_def.
    ENDIF.
  ENDMETHOD.

  METHOD calc_required_certs.
    CHECK is_exempt( ) = abap_false.
    SELECT * FROM zcbam_import WHERE gjahr = @mv_year
      INTO TABLE @DATA(lt_imp).

    LOOP AT lt_imp INTO DATA(ls_imp).
      DATA(lv_em) = embedded_emissions( ls_imp ).
      " 3a) Abzug kostenlose Zuteilung (vereinfacht: Benchmark × CBAM-Faktor)
      DATA(lv_free) = ls_imp-net_mass_t * ls_imp-benchmark * ls_imp-cbam_factor.
      " 3b) Abzug im Drittland nachweislich gezahlter CO2-Preis (in t umgerechnet)
      DATA(lv_paid) = ls_imp-carbon_price_paid_t.
      rv_certs = rv_certs + nmax( val1 = 0 val2 = lv_em - lv_free - lv_paid ).
    ENDLOOP.
  ENDMETHOD.

  METHOD check_quarter_holding.
    " 4) Quartalsende: Bestand >= 50 % der bisher eingebetteten Emissionen
    SELECT SUM( embedded_em_t ) FROM zcbam_import
      WHERE gjahr = @mv_year AND quarter <= @iv_quarter
      INTO @DATA(lv_em_ytd).
    rv_ok = xsdbool( cert_balance( ) >= lv_em_ytd * c_quarter_pct ).
  ENDMETHOD.

  METHOD post_movement.
    " 5) Spiegelbuchung – Kauf/Abgabe erfolgen real im CBAM-Register der EU
    DATA(ls_led) = VALUE zcbam_ledger( gjahr = mv_year mvt_type = iv_type
                                        qty = iv_qty price = iv_price
                                        amount = iv_qty * iv_price
                                        created_on = sy-datum ).
    INSERT zcbam_ledger FROM @ls_led.
  ENDMETHOD.

  METHOD cert_balance.
    SELECT SUM( CASE mvt_type WHEN 'P' THEN qty ELSE -qty END )
      FROM zcbam_ledger WHERE gjahr = @mv_year
      INTO @rv_bal.
  ENDMETHOD.
ENDCLASS.