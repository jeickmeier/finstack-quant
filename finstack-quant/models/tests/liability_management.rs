//! Behavioral tests for distressed-exchange and LME analytics.

use finstack_quant_core::wire::{serde_label, serde_parse};
use finstack_quant_models::credit::liability_management::{
    ExchangeOffer, ExchangeType, LmeAnalysis, LmeTerms, LmeType, TENDER_RECOMMENDATION_HURDLE,
    analyze_lme,
};

fn analyze_exchange_offer(
    old_pv: f64,
    new_pv: f64,
    consent_fee: f64,
    equity_sweetener_value: f64,
    exchange_type: ExchangeType,
) -> finstack_quant_core::Result<
    finstack_quant_models::credit::liability_management::ExchangeOfferAnalysis,
> {
    finstack_quant_models::credit::liability_management::analyze_exchange_offer(&ExchangeOffer {
        old_pv,
        new_pv,
        consent_fee,
        equity_sweetener_value,
        exchange_type,
    })
}

#[test]
fn wire_terms_are_strict() {
    let offer: ExchangeOffer = serde_json::from_value(serde_json::json!({
        "old_pv": 45.0, "new_pv": 80.0, "consent_fee": 2.0,
        "equity_sweetener_value": 0.0, "exchange_type": "discount",
    }))
    .expect("offer");
    assert_eq!(offer.exchange_type, ExchangeType::Discount);
    let tender = serde_json::json!({
        "lme_type": "tender_offer", "notional": 100.0,
        "purchase_price_fraction": 0.9, "participation_fraction": 1.0,
    });
    let terms: LmeTerms = serde_json::from_value(tender.clone()).expect("terms without EBITDA");
    assert!(matches!(terms, LmeTerms::TenderOffer { ebitda: None, .. }));
    for key in [
        "repurchase_price_pct",
        "opt_acceptance_pct",
        "fee_fraction",
        "transfer_fraction",
    ] {
        let mut bad = tender.clone();
        bad[key] = serde_json::json!(0.1);
        assert!(serde_json::from_value::<LmeTerms>(bad).is_err(), "{key}");
    }
    for (field, value) in [
        ("purchase_price_fraction", 0.0),
        ("participation_fraction", 1.1),
        ("ebitda", -1.0),
    ] {
        let mut bad = tender.clone();
        bad[field] = serde_json::json!(value);
        assert!(serde_json::from_value::<LmeTerms>(bad).is_err(), "{field}");
    }
    let result = serde_json::to_value(analyze_lme(&terms).expect("purchase")).expect("result");
    assert!(result["discount_capture_fraction"].is_number());
    for key in ["discount_capture_pct", "remaining_holder_impact_pct"] {
        let mut bad = result.clone();
        bad[key] = serde_json::json!(0.1);
        assert!(serde_json::from_value::<LmeAnalysis>(bad).is_err());
    }
}

#[test]
fn lme_inputs_are_exclusive_to_the_transaction() {
    let mut retired = serde_json::json!({"lme_type":"open_market_repurchase","notional":100});
    retired["repurchase_price_pct"] = 0.8.into();
    retired["opt_acceptance_pct"] = 1.0.into();
    for bad in [
        serde_json::json!({"lme_type":"dropdown","asset_basis":"IP","transfer_fraction":0.2,"participation_fraction":0.5}),
        serde_json::json!({"lme_type":"amend_and_extend","notional":100,"purchase_price_fraction":0.2,"participation_fraction":0.5}),
        serde_json::json!({"lme_type":"tender_offer","notional":100,"purchase_price_fraction":0.9}),
        retired,
    ] {
        assert!(
            serde_json::from_value::<LmeTerms>(bad.clone()).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn discount_exchange_matches_reference_economics() {
    let offer = analyze_exchange_offer(45.0, 80.0, 2.0, 0.0, ExchangeType::Discount)
        .expect("valid exchange offer");

    assert_eq!(offer.exchange_type, ExchangeType::Discount);
    assert_eq!(offer.tender_total, 82.0);
    assert_eq!(offer.delta_npv, 37.0);
    assert_eq!(offer.breakeven_recovery, 1.0);
    assert!(offer.tender_recommended);
}

#[test]
fn breakeven_recovery_is_uncapped_below_par_and_defaults_when_hold_out_is_worthless() {
    let below_par = analyze_exchange_offer(100.0, 60.0, 0.0, 5.0, ExchangeType::ParForPar)
        .expect("valid exchange offer");
    assert_eq!(below_par.tender_total, 65.0);
    assert_eq!(below_par.delta_npv, -35.0);
    assert!((below_par.breakeven_recovery - 0.65).abs() < 1e-12);
    assert!(!below_par.tender_recommended);

    let worthless =
        analyze_exchange_offer(0.0, 10.0, 0.0, 0.0, ExchangeType::Uptier).expect("valid offer");
    assert_eq!(worthless.breakeven_recovery, 1.0);
    assert!(worthless.tender_recommended);
}

#[test]
fn tender_hurdle_requires_more_than_two_percent_pickup() {
    let old_pv = 100.0;

    let at_hurdle = analyze_exchange_offer(
        old_pv,
        old_pv * TENDER_RECOMMENDATION_HURDLE,
        0.0,
        0.0,
        ExchangeType::Downtier,
    )
    .expect("valid offer");
    assert!(!at_hurdle.tender_recommended);

    let above_hurdle = analyze_exchange_offer(old_pv, 102.5, 0.0, 0.0, ExchangeType::Downtier)
        .expect("valid offer");
    assert!(above_hurdle.tender_recommended);
}

#[test]
fn exchange_offer_rejects_negative_and_non_finite_amounts() {
    assert!(analyze_exchange_offer(-1.0, 1.0, 0.0, 0.0, ExchangeType::Discount).is_err());
    assert!(analyze_exchange_offer(1.0, -1.0, 0.0, 0.0, ExchangeType::Discount).is_err());
    assert!(analyze_exchange_offer(1.0, 1.0, -1.0, 0.0, ExchangeType::Discount).is_err());
    assert!(analyze_exchange_offer(1.0, 1.0, 0.0, -1.0, ExchangeType::Discount).is_err());
    assert!(analyze_exchange_offer(f64::NAN, 1.0, 0.0, 0.0, ExchangeType::Discount).is_err());
    assert!(analyze_exchange_offer(1.0, f64::INFINITY, 0.0, 0.0, ExchangeType::Discount).is_err());
}

#[test]
fn exchange_type_parsing_is_exact() {
    assert_eq!(
        serde_parse::<ExchangeType>("par_for_par").expect("canonical"),
        ExchangeType::ParForPar
    );
    for retired in ["par", " Par-For-Par ", "UPTIER"] {
        assert!(serde_parse::<ExchangeType>(retired).is_err());
    }
    assert_eq!(
        serde_label(&ExchangeType::Downtier).expect("label"),
        "downtier"
    );
    assert!(serde_parse::<ExchangeType>("mystery").is_err());
}

#[test]
fn open_market_repurchase_matches_reference_economics() {
    let lme = analyze_lme(&LmeTerms::OpenMarketRepurchase {
        notional: 200_000_000.0,
        purchase_price_fraction: 0.60,
        participation_fraction: 0.40,
        ebitda: Some(25_000_000.0),
    })
    .expect("valid LME");

    assert_eq!(lme.lme_type, LmeType::OpenMarketRepurchase);
    assert_eq!(lme.cost, 48_000_000.0);
    assert_eq!(lme.notional_reduction, 80_000_000.0);
    assert_eq!(lme.discount_capture, 32_000_000.0);
    assert_eq!(lme.discount_capture_fraction, Some(0.40));
    assert_eq!(lme.remaining_holder_impact_fraction, 0.0);

    let leverage = lme.leverage_impact.expect("EBITDA supplied");
    assert_eq!(leverage.pre_total_debt, 200_000_000.0);
    assert_eq!(leverage.post_total_debt, 120_000_000.0);
    assert!((leverage.pre_leverage - 8.0).abs() < 1e-12);
    assert!((leverage.post_leverage - 4.8).abs() < 1e-12);
    assert!((leverage.leverage_reduction - 3.2).abs() < 1e-12);
}

#[test]
fn amend_and_extend_pays_a_fee_without_retiring_par() {
    let lme = analyze_lme(&LmeTerms::AmendAndExtend {
        notional: 500.0,
        fee_fraction: 0.02,
        participation_fraction: 0.75,
        ebitda: Some(100.0),
    })
    .expect("valid amend-and-extend");

    assert!((lme.cost - 7.5).abs() < 1e-12);
    assert_eq!(lme.notional_reduction, 0.0);
    assert!((lme.discount_capture + 7.5).abs() < 1e-12);
    assert_eq!(lme.discount_capture_fraction, None);
    assert_eq!(lme.remaining_holder_impact_fraction, 0.0);

    let leverage = lme.leverage_impact.expect("EBITDA supplied");
    assert!((leverage.pre_leverage - 5.0).abs() < 1e-12);
    assert!((leverage.post_leverage - 5.0).abs() < 1e-12);
    assert_eq!(leverage.leverage_reduction, 0.0);
}

#[test]
fn dropdown_transfers_fraction_of_named_assets_without_cash_or_par_change() {
    let lme = analyze_lme(&LmeTerms::Dropdown {
        asset_basis: "IP rights".into(),
        transfer_fraction: 0.35,
    })
    .expect("valid dropdown");

    assert_eq!(lme.cost, 0.0);
    assert_eq!(lme.notional_reduction, 0.0);
    assert_eq!(lme.discount_capture, 0.0);
    assert_eq!(lme.discount_capture_fraction, None);
    assert!((lme.remaining_holder_impact_fraction - 0.35).abs() < 1e-12);
    assert!(lme.leverage_impact.is_none());
}

#[test]
fn premium_and_fee_fractions_are_literal_and_zero_retirement_has_no_discount() {
    let tender = |participation_fraction| {
        analyze_lme(&LmeTerms::TenderOffer {
            notional: 200.0,
            participation_fraction,
            purchase_price_fraction: 1.6,
            ebitda: None,
        })
        .expect("premium tender")
    };
    let result = tender(0.4);
    assert_eq!(result.cost, 128.0);
    assert_eq!(result.discount_capture, -48.0);
    assert!((result.discount_capture_fraction.expect("retired par") + 0.6).abs() < 1e-14);
    let zero = tender(0.0);
    assert_eq!(zero.cost, 0.0);
    assert_eq!(zero.discount_capture_fraction, None);
    assert!(serde_json::to_value(zero).expect("result")["discount_capture_fraction"].is_null());

    let extension = analyze_lme(&LmeTerms::AmendAndExtend {
        notional: 200.0,
        participation_fraction: 0.4,
        fee_fraction: 0.2,
        ebitda: None,
    })
    .expect("fee above ten percent");
    assert_eq!(extension.cost, 16.0);
}

#[test]
fn lme_rejects_out_of_range_inputs_per_structure() {
    let tender = |notional, participation_fraction, purchase_price_fraction, ebitda| {
        analyze_lme(&LmeTerms::TenderOffer {
            notional,
            participation_fraction,
            purchase_price_fraction,
            ebitda,
        })
    };
    for bad in [0.0, f64::NAN, -0.5, f64::INFINITY] {
        assert!(tender(bad, 0.5, 0.9, None).is_err());
        assert!(tender(100.0, 0.0, bad, None).is_err());
        assert!(tender(100.0, 0.0, 0.9, Some(bad)).is_err());
    }
    for bad in [1.5, -0.1, f64::NAN] {
        assert!(tender(100.0, bad, 0.9, None).is_err());
        assert!(
            analyze_lme(&LmeTerms::Dropdown {
                asset_basis: "IP".into(),
                transfer_fraction: bad
            })
            .is_err()
        );
    }
    assert!(
        analyze_lme(&LmeTerms::AmendAndExtend {
            notional: 100.0,
            participation_fraction: 0.5,
            fee_fraction: -0.01,
            ebitda: None,
        })
        .is_err()
    );
    assert!(
        analyze_lme(&LmeTerms::Dropdown {
            asset_basis: " ".into(),
            transfer_fraction: 0.5
        })
        .is_err()
    );
    assert!(tender(f64::MAX, 1.0, 2.0, None).is_err());
    // Distinguish representable discounts and premiums from lost rounding boundaries.
    for price in [1.0_f64.next_down(), 1.0_f64.next_up()] {
        assert!(tender(1.0, 1.0, price, None).is_ok());
        assert!(tender(f64::from_bits(1), 1.0, price, None).is_err());
    }
    assert!(tender(f64::from_bits(1), 0.75, 1.0, None).is_err());
}

#[test]
fn lme_type_parsing_is_exact() {
    assert_eq!(
        serde_parse::<LmeType>("open_market_repurchase").expect("canonical"),
        LmeType::OpenMarketRepurchase
    );
    assert_eq!(
        serde_parse::<LmeType>("tender_offer").expect("canonical"),
        LmeType::TenderOffer
    );
    assert_eq!(
        serde_parse::<LmeType>("amend_and_extend").expect("canonical"),
        LmeType::AmendAndExtend
    );
    for retired in [
        "open_market",
        "OMR",
        "open-market-repurchase",
        "tender",
        "A&E",
        "ae",
        "amend-and-extend",
    ] {
        assert!(serde_parse::<LmeType>(retired).is_err());
    }
    assert_eq!(
        serde_label(&LmeType::OpenMarketRepurchase).expect("label"),
        "open_market_repurchase"
    );
    assert!(serde_parse::<LmeType>("mystery").is_err());
}

#[test]
fn enums_round_trip_through_serde_snake_case() {
    let json = serde_json::to_string(&ExchangeType::ParForPar).expect("serialize");
    assert_eq!(json, "\"par_for_par\"");
    let json = serde_json::to_string(&LmeType::AmendAndExtend).expect("serialize");
    assert_eq!(json, "\"amend_and_extend\"");

    let parsed: LmeType = serde_json::from_str("\"open_market_repurchase\"").expect("deserialize");
    assert_eq!(parsed, LmeType::OpenMarketRepurchase);
}
