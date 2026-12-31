//! Behavioral tests for distressed-exchange and LME analytics.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::wire::{serde_label, serde_parse};
use finstack_quant_models::credit::liability_management::{
    ExchangeOffer, ExchangeOfferAnalysis, ExchangeType, LmeAnalysis, LmeTerms, LmeType,
    analyze_exchange_offer, analyze_lme,
};
use rust_decimal::Decimal;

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
        currency: Currency::USD,
        transfer_fraction: Decimal::new(25, 2),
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
        currency: Currency::USD,
        transfer_fraction: Decimal::TWO,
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
        "lme_type": "tender_offer", "notional": {"amount":"100","currency":"USD"},
        "purchase_price_fraction": "0.9", "participation_fraction": "1",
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
    assert_eq!(result["discount_capture_fraction"], "0.1");
    let mut tampered = result.clone();
    tampered["cost"]["amount"] = "1".into();
    assert!(serde_json::from_value::<LmeAnalysis>(tampered).is_err());
    for key in ["discount_capture_pct", "remaining_holder_impact_pct"] {
        let mut bad = result.clone();
        bad[key] = serde_json::json!(0.1);
        assert!(serde_json::from_value::<LmeAnalysis>(bad).is_err());
    }
}

#[test]
fn lme_inputs_are_exclusive_to_the_transaction() {
    let mut retired = serde_json::json!({"lme_type":"open_market_repurchase","notional":{"amount":"100","currency":"USD"}});
    retired["repurchase_price_pct"] = 0.8.into();
    retired["opt_acceptance_pct"] = 1.0.into();
    for bad in [
        serde_json::json!({"lme_type":"dropdown","asset_basis":"IP","currency":"USD","transfer_fraction":"0.2","participation_fraction":"0.5"}),
        serde_json::json!({"lme_type":"amend_and_extend","notional":{"amount":"100","currency":"USD"},"purchase_price_fraction":"0.2","participation_fraction":"0.5"}),
        serde_json::json!({"lme_type":"tender_offer","notional":{"amount":"100","currency":"USD"},"purchase_price_fraction":"0.9"}),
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
        notional: usd("200000000"),
        gross_debt: Some(usd("200000000")),
        purchase_price_fraction: Decimal::new(6, 1),
        participation_fraction: Decimal::new(4, 1),
        ebitda: Some(usd("25000000")),
    })
    .expect("valid LME");

    assert_eq!(lme.lme_type, LmeType::OpenMarketRepurchase);
    assert_eq!(lme.cost, usd("48000000"));
    assert_eq!(lme.notional_reduction, usd("80000000"));
    assert_eq!(lme.discount_capture, Some(usd("32000000")));
    assert_eq!(lme.discount_capture_fraction, Some(Decimal::new(4, 1)));
    assert_eq!(lme.transfer_fraction, None);

    let leverage = lme.leverage_impact.expect("EBITDA supplied");
    assert_eq!(leverage.pre_total_debt, usd("200000000"));
    assert_eq!(leverage.post_total_debt, usd("120000000"));
    assert!((leverage.pre_leverage - 8.0).abs() < 1e-12);
    assert!((leverage.post_leverage - 4.8).abs() < 1e-12);
    assert!((leverage.leverage_reduction - 3.2).abs() < 1e-12);
}

#[test]
fn amend_and_extend_pays_a_fee_without_retiring_par() {
    let lme = analyze_lme(&LmeTerms::AmendAndExtend {
        notional: usd("500"),
        gross_debt: Some(usd("500")),
        fee_fraction: Decimal::new(2, 2),
        participation_fraction: Decimal::new(75, 2),
        ebitda: Some(usd("100")),
    })
    .expect("valid amend-and-extend");

    assert_eq!(lme.cost, usd("7.5"));
    assert_eq!(lme.participating_par, usd("375"));
    assert_eq!(lme.remaining_target_par, Some(usd("500")));
    assert_eq!(lme.notional_reduction, usd("0"));
    assert_eq!(lme.discount_capture, None);
    assert_eq!(lme.discount_capture_fraction, None);
    assert_eq!(lme.transfer_fraction, None);

    let leverage = lme.leverage_impact.expect("EBITDA supplied");
    assert!((leverage.pre_leverage - 5.0).abs() < 1e-12);
    assert!((leverage.post_leverage - 5.0).abs() < 1e-12);
    assert_eq!(leverage.leverage_reduction, 0.0);
}

#[test]
fn dropdown_transfers_fraction_of_named_assets_without_cash_or_par_change() {
    let lme = analyze_lme(&LmeTerms::Dropdown {
        asset_basis: "IP rights".into(),
        currency: Currency::USD,
        transfer_fraction: Decimal::new(35, 2),
    })
    .expect("valid dropdown");

    assert_eq!(lme.cost, usd("0"));
    assert_eq!(lme.notional_reduction, usd("0"));
    assert_eq!(lme.discount_capture, None);
    assert_eq!(lme.discount_capture_fraction, None);
    assert_eq!(lme.transfer_fraction, Some(Decimal::new(35, 2)));
    assert!(lme.leverage_impact.is_none());
}

#[test]
fn premium_and_fee_fractions_are_literal_and_zero_retirement_has_no_discount() {
    let tender = |participation_fraction| {
        analyze_lme(&LmeTerms::TenderOffer {
            notional: usd("200"),
            gross_debt: None,
            participation_fraction,
            purchase_price_fraction: Decimal::new(16, 1),
            ebitda: None,
        })
        .expect("premium tender")
    };
    let result = tender(Decimal::new(4, 1));
    assert_eq!(result.cost, usd("128"));
    assert_eq!(result.discount_capture, Some(usd("-48")));
    assert_eq!(result.discount_capture_fraction, Some(Decimal::new(-6, 1)));
    let zero = tender(Decimal::ZERO);
    assert_eq!(zero.cost, usd("0"));
    assert_eq!(zero.discount_capture_fraction, None);
    assert!(serde_json::to_value(zero).expect("result")["discount_capture_fraction"].is_null());

    let extension = analyze_lme(&LmeTerms::AmendAndExtend {
        notional: usd("200"),
        gross_debt: None,
        participation_fraction: Decimal::new(4, 1),
        fee_fraction: Decimal::new(2, 1),
        ebitda: None,
    })
    .expect("fee above ten percent");
    assert_eq!(extension.cost, usd("16"));
}

#[test]
fn lme_rejects_out_of_range_inputs_per_structure() {
    let tender = |notional, participation_fraction, purchase_price_fraction, gross_debt, ebitda| {
        analyze_lme(&LmeTerms::TenderOffer {
            notional,
            participation_fraction,
            purchase_price_fraction,
            gross_debt,
            ebitda,
        })
    };
    for bad in [usd("0"), usd("-0.5")] {
        assert!(tender(bad, Decimal::ONE, Decimal::ONE, None, None).is_err());
        assert!(
            tender(
                usd("100"),
                Decimal::ZERO,
                Decimal::ONE,
                Some(usd("100")),
                Some(bad)
            )
            .is_err()
        );
    }
    for bad in [Decimal::ZERO, Decimal::NEGATIVE_ONE] {
        assert!(tender(usd("100"), Decimal::ZERO, bad, None, None).is_err());
    }
    for bad in [Decimal::new(15, 1), Decimal::NEGATIVE_ONE] {
        assert!(tender(usd("100"), bad, Decimal::ONE, None, None).is_err());
        assert!(
            analyze_lme(&LmeTerms::Dropdown {
                currency: Currency::USD,
                asset_basis: "IP".into(),
                transfer_fraction: bad,
            })
            .is_err()
        );
    }
    assert!(
        analyze_lme(&LmeTerms::AmendAndExtend {
            notional: usd("100"),
            participation_fraction: Decimal::ONE,
            fee_fraction: Decimal::NEGATIVE_ONE,
            gross_debt: None,
            ebitda: None,
        })
        .is_err()
    );
    assert!(
        analyze_lme(&LmeTerms::Dropdown {
            currency: Currency::USD,
            asset_basis: " ".into(),
            transfer_fraction: Decimal::ONE,
        })
        .is_err()
    );
    let eur = Money::from((100_i64, Currency::EUR));
    for (debt, earnings) in [
        (Some(usd("99")), Some(usd("10"))),
        (Some(usd("100")), None),
        (None, Some(usd("10"))),
        (Some(eur), Some(usd("10"))),
        (Some(usd("100")), Some(eur)),
    ] {
        assert!(tender(usd("100"), Decimal::ZERO, Decimal::ONE, debt, earnings).is_err());
    }
    assert!(
        tender(
            usd("79228162514264337593543950335"),
            Decimal::ONE,
            Decimal::TWO,
            None,
            None
        )
        .is_err()
    );
    let tiny = usd("0.0000000000000000000000000001");
    for price in [Decimal::new(999999999, 9), Decimal::new(1000000001, 9)] {
        assert!(tender(usd("1"), Decimal::ONE, price, None, None).is_ok());
        assert!(tender(tiny, Decimal::ONE, price, None, None).is_err());
    }
    assert!(tender(tiny, Decimal::new(75, 2), Decimal::ONE, None, None).is_err());
    assert!(tender(tiny, Decimal::new(1, 28), Decimal::ONE, None, None).is_err());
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
fn issuer_leverage_includes_debt_outside_target() {
    let result = analyze_lme(&LmeTerms::TenderOffer {
        notional: usd("100"),
        participation_fraction: Decimal::new(25, 2),
        purchase_price_fraction: Decimal::new(8, 1),
        gross_debt: Some(usd("400")),
        ebitda: Some(usd("50")),
    })
    .unwrap();
    assert_eq!(result.remaining_target_par, Some(usd("75")));
    assert_eq!(result.participating_par, usd("25"));
    let impact = result.leverage_impact.unwrap();
    assert_eq!(impact.post_total_debt, usd("375"));
    assert_eq!(impact.pre_leverage, 8.0);
    assert_eq!(impact.post_leverage, 7.5);
    assert_eq!(impact.leverage_reduction, 0.5);
}
