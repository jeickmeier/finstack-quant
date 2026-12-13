//! Behavioral tests for distressed-exchange and LME analytics.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::wire::{serde_label, serde_parse};
use finstack_quant_models::credit::liability_management::{
    ExchangeOffer, ExchangeOfferAnalysis, ExchangeType, LmeAnalysis, LmeTerms, LmeType,
    analyze_exchange_offer, analyze_lme,
};

fn usd(value: &str) -> Money {
    Money::from_decimal_str(value, Currency::USD).unwrap()
}

fn exchange() -> ExchangeOffer {
    ExchangeOffer {
        position_id: "loan-42".into(),
        valuation_date: time::macros::date!(2026 - 03 - 31),
        exchange_type: ExchangeType::Discount,
        holdout_pv: usd("60"),
        replacement_claims_pv: usd("75"),
        tender_cash_pv: usd("2"),
        equity_pv: usd("3"),
        minimum_gain: usd("20"),
        old_par: Some(usd("50")),
    }
}

#[test]
fn direct_serde_calls_validate_exchange_inputs_results_and_lme_terms() {
    use serde::{Deserialize, Serialize};
    use serde_json::value::Serializer;

    let mut offer = exchange();
    let mut analysis = analyze_exchange_offer(&offer).unwrap();
    let terms = LmeTerms::Dropdown {
        asset_basis: "IP".into(),
        transfer_fraction: 0.25,
    };
    let mut offer_wire = ExchangeOffer::serialize(&offer, Serializer).unwrap();
    let mut result_wire = ExchangeOfferAnalysis::serialize(&analysis, Serializer).unwrap();
    let mut terms_wire = LmeTerms::serialize(&terms, Serializer).unwrap();
    assert_eq!(
        ExchangeOffer::deserialize(offer_wire.clone()).unwrap(),
        offer
    );
    assert_eq!(
        ExchangeOfferAnalysis::deserialize(result_wire.clone()).unwrap(),
        analysis
    );
    assert_eq!(LmeTerms::deserialize(terms_wire.clone()).unwrap(), terms);

    offer_wire["position_id"] = " ".into();
    result_wire["clears_hurdle"] = true.into();
    terms_wire["transfer_fraction"] = 2.0.into();
    assert!(ExchangeOffer::deserialize(offer_wire).is_err());
    assert!(ExchangeOfferAnalysis::deserialize(result_wire).is_err());
    assert!(LmeTerms::deserialize(terms_wire).is_err());

    offer.position_id.clear();
    analysis.clears_hurdle = true;
    let invalid = LmeTerms::Dropdown {
        asset_basis: "IP".into(),
        transfer_fraction: 2.0,
    };
    assert!(ExchangeOffer::serialize(&offer, Serializer).is_err());
    assert!(ExchangeOfferAnalysis::serialize(&analysis, Serializer).is_err());
    assert!(LmeTerms::serialize(&invalid, Serializer).is_err());
}

#[test]
fn wire_terms_are_strict() {
    let mut wire = serde_json::to_value(exchange()).unwrap();
    assert_eq!(
        serde_json::from_value::<ExchangeOffer>(wire.clone()).unwrap(),
        exchange()
    );
    for retired in ["old_pv", "new_pv", "consent_fee", "equity_sweetener_value"] {
        wire[retired] = 1.0.into();
        assert!(serde_json::from_value::<ExchangeOffer>(wire.clone()).is_err());
        wire.as_object_mut().unwrap().remove(retired);
    }
    let result = analyze_exchange_offer(&exchange()).unwrap();
    let mut output = serde_json::to_value(&result).unwrap();
    assert_eq!(
        serde_json::from_value::<ExchangeOfferAnalysis>(output.clone()).unwrap(),
        result
    );
    output["clears_hurdle"] = true.into();
    assert!(serde_json::from_value::<ExchangeOfferAnalysis>(output).is_err());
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
fn tender_compares_exact_money_and_preserves_uncapped_old_par_ratio() {
    let mut offer = exchange();
    let at = analyze_exchange_offer(&offer).unwrap();
    assert_eq!(at.tender_pv, usd("80"));
    assert_eq!(at.breakeven_holdout_pv, usd("80"));
    assert_eq!(at.pv_gain, usd("20"));
    assert_eq!(at.tender_pv_per_old_par, Some(1.6));
    assert!(!at.clears_hurdle);
    offer.tender_cash_pv = usd("2.00000000000000000001");
    let above = analyze_exchange_offer(&offer).unwrap();
    assert_eq!(above.pv_gain, usd("20.00000000000000000001"));
    assert!(above.clears_hurdle);
    offer.old_par = None;
    offer.holdout_pv = usd("0");
    let zero = analyze_exchange_offer(&offer).unwrap();
    assert_eq!(zero.tender_pv_per_old_par, None);
    assert!(zero.clears_hurdle);
    offer.minimum_gain = usd("0");
    offer.holdout_pv = usd("100");
    let loss = analyze_exchange_offer(&offer).unwrap();
    assert_eq!(loss.pv_gain, usd("-19.99999999999999999999"));
    assert!(!loss.clears_hurdle);
}

#[test]
fn inconsistent_and_unrepresentable_comparisons_fail_on_analysis_and_restore() {
    let euros = Money::zero(Currency::EUR);
    for bad in [
        ExchangeOffer {
            position_id: " ".into(),
            ..exchange()
        },
        ExchangeOffer {
            holdout_pv: usd("-1"),
            ..exchange()
        },
        ExchangeOffer {
            replacement_claims_pv: usd("-1"),
            ..exchange()
        },
        ExchangeOffer {
            tender_cash_pv: usd("-1"),
            ..exchange()
        },
        ExchangeOffer {
            equity_pv: usd("-1"),
            ..exchange()
        },
        ExchangeOffer {
            minimum_gain: usd("-1"),
            ..exchange()
        },
        ExchangeOffer {
            old_par: Some(usd("0")),
            ..exchange()
        },
        ExchangeOffer {
            old_par: Some(usd("-1")),
            ..exchange()
        },
        ExchangeOffer {
            tender_cash_pv: euros,
            ..exchange()
        },
        ExchangeOffer {
            minimum_gain: euros,
            ..exchange()
        },
        ExchangeOffer {
            old_par: Some(Money::from((1_i64, Currency::EUR))),
            ..exchange()
        },
        ExchangeOffer {
            replacement_claims_pv: usd("79228162514264337593543950335"),
            ..exchange()
        },
        ExchangeOffer {
            replacement_claims_pv: usd("10000000000000000000000000000"),
            equity_pv: usd("0.00001"),
            ..exchange()
        },
    ] {
        assert!(analyze_exchange_offer(&bad).is_err());
        assert!(serde_json::to_value(&bad).is_err());
        // Construct an invalid incoming wire without relying on unchecked serialization.
        let wire = serde_json::json!({
            "position_id": bad.position_id,
            "valuation_date": bad.valuation_date,
            "exchange_type": bad.exchange_type,
            "holdout_pv": bad.holdout_pv,
            "replacement_claims_pv": bad.replacement_claims_pv,
            "tender_cash_pv": bad.tender_cash_pv,
            "equity_pv": bad.equity_pv,
            "minimum_gain": bad.minimum_gain,
            "old_par": bad.old_par,
        });
        assert!(serde_json::from_value::<ExchangeOffer>(wire).is_err());
    }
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

#[test]
fn a_nonzero_lme_leverage_reduction_must_remain_representable() {
    let tender = |fraction| LmeTerms::TenderOffer {
        notional: 1.0,
        participation_fraction: fraction,
        purchase_price_fraction: 1.0,
        ebitda: Some(1e300),
    };
    assert!(analyze_lme(&tender(1e-30)).is_err());
    assert_eq!(
        analyze_lme(&tender(0.0))
            .unwrap()
            .leverage_impact
            .unwrap()
            .leverage_reduction,
        0.0
    );
}
