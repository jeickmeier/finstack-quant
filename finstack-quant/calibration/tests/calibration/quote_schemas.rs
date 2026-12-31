//! Unit tests for market quote schema helpers and bump logic.
//!
//! These target previously uncovered quote-type modules:
//! - `quotes/cds.rs`
//! - `quotes/cds_tranche.rs`
//! - `quotes/inflation.rs`
//! - `quotes/vol.rs`

use finstack_quant_calibration::quotes::CdsQuote;
use finstack_quant_calibration::quotes::CdsTrancheQuote;
use finstack_quant_calibration::quotes::InflationQuote;
use finstack_quant_calibration::quotes::RateQuote;
use finstack_quant_calibration::quotes::VolQuote;
use finstack_quant_calibration::quotes::XccyQuote;
use finstack_quant_calibration::quotes::{Pillar, QuoteId};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::types::UnderlyingId;
use finstack_quant_valuations_core::market::conventions::ids::{
    CdsConventionKey, CdsDocClause, InflationSwapConventionId, XccyConventionId,
};
use finstack_quant_valuations_test_support::tolerances;
use std::str::FromStr;

fn d(y: i32, m: time::Month, day: u8) -> Date {
    Date::from_calendar_date(y, m, day).expect("valid date")
}

#[test]
fn cds_quote_id_and_bump_semantics() {
    let q = CdsQuote::CdsParSpread {
        id: QuoteId::new("CDS-ACME-5Y"),
        entity: "ACME".to_string(),
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::Cr14,
        },
        pillar: Pillar::Tenor("5Y".parse().unwrap()),
        spread_bp: 100.0,
        recovery_rate: 0.40,
    };
    assert_eq!(q.id().as_str(), "CDS-ACME-5Y");

    let bumped = q.bump_spread_bp(1.0).expect("par spread bumps");
    match bumped {
        CdsQuote::CdsParSpread { spread_bp, .. } => {
            assert!(
                (spread_bp - 101.0).abs() < tolerances::TIGHT,
                "spread bump mismatch: expected 101.0, got {spread_bp}"
            );
        }
        other => panic!("expected CdsParSpread, got {:?}", other),
    }

    let mut quoted_wire = serde_json::to_value(&q).unwrap();
    quoted_wire["type"] = "cds_quoted_spread".into();
    quoted_wire["coupon_bp"] = 500.0.into();
    let quoted: CdsQuote = serde_json::from_value(quoted_wire.clone()).unwrap();
    quoted.validate().unwrap();
    let bumped = quoted.bump_spread_bp(2.0).unwrap();
    assert_eq!(bumped.coupon_bp(), 500.0);
    assert_eq!(serde_json::to_value(&bumped).unwrap()["spread_bp"], 102.0);
    quoted_wire["coupon_bp"] = 102.0.into();
    assert!(
        serde_json::from_value::<CdsQuote>(quoted_wire)
            .unwrap()
            .validate()
            .is_err()
    );

    let q2 = CdsQuote::CdsUpfront {
        id: QuoteId::new("CDS-ACME-5Y-UF"),
        entity: "ACME".to_string(),
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::Cr14,
        },
        pillar: Pillar::Tenor("5Y".parse().unwrap()),
        coupon_bp: 500.0,
        upfront_fraction: 0.02,
        upfront_basis: finstack_quant_calibration::quotes::CdsUpfrontBasis::Clean,
        recovery_rate: 0.40,
    };
    let mut wire = serde_json::to_value(&q2).unwrap();
    assert_eq!(wire["upfront_fraction"], 0.02);
    wire["upfront_pct"] = 0.02.into();
    assert!(serde_json::from_value::<CdsQuote>(wire).is_err());
    // The upfront coupon is contractual (25/100/500/1000bp): bumping it would
    // produce a quote validation rejects, so a spread bump is refused.
    let error = q2
        .bump_spread_bp(2.0)
        .expect_err("upfront quotes carry no bumpable spread");
    assert!(error.to_string().contains("upfront"), "{error}");
}

#[test]
fn cds_tranche_quote_id() {
    let q = CdsTrancheQuote {
        schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
            first_accrual_day: time::macros::date!(2025 - 03 - 20),
            calendar_id: "nyse".into(),
        },
        terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
            first_covered_day: time::macros::date!(2025 - 03 - 20),
            settlement: finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(
            ),
        },
        fit_tolerance: 1e-3,
        upfront_basis: finstack_quant_calibration::quotes::CdsUpfrontBasis::ActualCash,
        settlement_date: time::macros::date!(2025 - 03 - 26),
        credit_events: Vec::new(),
        id: QuoteId::new("CDX-IG-3-7"),
        index: "CDX.NA.IG".to_string(),
        series: 1,
        index_version: 1,
        attachment: 0.03,
        detachment: 0.07,
        maturity: d(2029, time::Month::June, 20),
        upfront_fraction: -0.025,
        coupon_bp: 500.0,
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::Cr14,
        },
    };
    assert_eq!(q.id().as_str(), "CDX-IG-3-7");
    let mut wire = serde_json::to_value(&q).unwrap();
    assert_eq!(wire["upfront_fraction"], -0.025);
    wire["upfront_pct"] = (-0.025).into();
    assert!(serde_json::from_value::<CdsTrancheQuote>(wire).is_err());
}

#[test]
fn inflation_quote_maturity() {
    let zcis = InflationQuote::InflationSwap {
        id: QuoteId::new("USA-CPI-U-ZCIS-5Y"),
        maturity: d(2029, time::Month::June, 20),
        rate: 0.025,
        index: "US-CPI-U".to_string(),
        convention: InflationSwapConventionId::new("USD-CPI"),
    };
    assert_eq!(zcis.maturity(), d(2029, time::Month::June, 20));
    assert_eq!(zcis.rate(), 0.025);
    assert_eq!(zcis.index(), "US-CPI-U");
    assert_eq!(zcis.convention().as_str(), "USD-CPI");

    let yoy = InflationQuote::YoYInflationSwap {
        id: QuoteId::new("USA-CPI-U-YOY-5Y"),
        maturity: d(2029, time::Month::June, 20),
        rate: 0.03,
        index: "US-CPI-U".to_string(),
        frequency: Tenor::new(1, finstack_quant_core::dates::TenorUnit::Years)
            .expect("valid tenor fixture"),
        convention: InflationSwapConventionId::new("USD-CPI"),
    };
    assert_eq!(yoy.maturity(), d(2029, time::Month::June, 20));
    assert_eq!(yoy.rate(), 0.03);
    assert_eq!(yoy.index(), "US-CPI-U");
    assert_eq!(yoy.convention().as_str(), "USD-CPI");
}

#[test]
fn swaption_vol_quote_maturity_contract() {
    // Swaption maturity must use "maturity" (legacy "tenor" is rejected).
    let json_with_tenor = r#"
    {
      "swaption_vol": {
        "id": "USD-SWPTN-VOL-1Yx5Y-0.045",
        "expiry": "2025-06-20",
        "tenor": "2030-06-20",
        "strike": 0.045,
        "vol": 0.15,
        "quote_type": "normal",
        "convention": "USD"
      }
    }"#;

    let parsed: Result<VolQuote, _> = serde_json::from_str(json_with_tenor);
    assert!(parsed.is_err(), "legacy 'tenor' field should be rejected");

    let json_with_maturity = r#"
    {
      "swaption_vol": {
        "id": "USD-SWPTN-VOL-1Yx5Y-0.045",
        "expiry": "2025-06-20",
        "maturity": "2030-06-20",
        "strike": 0.045,
        "vol": 0.15,
        "quote_type": "normal",
        "convention": "USD"
      }
    }"#;

    let parsed: VolQuote = serde_json::from_str(json_with_maturity).expect("should parse");
    match parsed {
        VolQuote::SwaptionVol { maturity, .. } => {
            assert_eq!(maturity, d(2030, time::Month::June, 20));
        }
        other => panic!("expected SwaptionVol, got {:?}", other),
    }
}

#[test]
fn quote_serialization_roundtrip() {
    let cds = CdsQuote::CdsParSpread {
        id: QuoteId::new("CDS-ACME-5Y"),
        entity: "ACME".to_string(),
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::Cr14,
        },
        pillar: Pillar::Tenor("5Y".parse().unwrap()),
        spread_bp: 100.0,
        recovery_rate: 0.40,
    };
    let cds_json = serde_json::to_string(&cds).expect("serialize cds");
    let cds_parsed: CdsQuote = serde_json::from_str(&cds_json).expect("deserialize cds");
    match cds_parsed {
        CdsQuote::CdsParSpread { spread_bp, .. } => {
            assert!(
                (spread_bp - 100.0).abs() < tolerances::TIGHT,
                "cds roundtrip spread mismatch: expected 100.0, got {spread_bp}"
            );
        }
        other => panic!("expected CdsParSpread, got {:?}", other),
    }

    let tranche = CdsTrancheQuote {
        schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
            first_accrual_day: time::macros::date!(2025 - 03 - 20),
            calendar_id: "nyse".into(),
        },
        terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
            first_covered_day: time::macros::date!(2025 - 03 - 20),
            settlement: finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(
            ),
        },
        fit_tolerance: 1e-3,
        upfront_basis: finstack_quant_calibration::quotes::CdsUpfrontBasis::ActualCash,
        settlement_date: time::macros::date!(2025 - 03 - 26),
        credit_events: Vec::new(),
        id: QuoteId::new("CDX-IG-3-7"),
        index: "CDX.NA.IG".to_string(),
        series: 1,
        index_version: 1,
        attachment: 0.03,
        detachment: 0.07,
        maturity: d(2029, time::Month::June, 20),
        upfront_fraction: -0.025,
        coupon_bp: 500.0,
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::Cr14,
        },
    };
    let tranche_json = serde_json::to_string(&tranche).expect("serialize tranche");
    let tranche_parsed: CdsTrancheQuote =
        serde_json::from_str(&tranche_json).expect("deserialize tranche");
    let CdsTrancheQuote {
        coupon_bp,
        upfront_fraction,
        ..
    } = tranche_parsed;
    assert!(
        (coupon_bp - 500.0).abs() < tolerances::TIGHT,
        "tranche roundtrip spread mismatch: expected 500.0, got {coupon_bp}"
    );
    assert!(
        (upfront_fraction + 0.025).abs() < tolerances::TIGHT,
        "tranche roundtrip upfront mismatch: expected -0.025, got {upfront_fraction}"
    );

    let infl = InflationQuote::InflationSwap {
        id: QuoteId::new("USA-CPI-U-ZCIS-5Y-RT"),
        maturity: d(2029, time::Month::June, 20),
        rate: 0.025,
        index: "US-CPI-U".to_string(),
        convention: InflationSwapConventionId::new("USD-CPI"),
    };
    let infl_json = serde_json::to_string(&infl).expect("serialize inflation");
    let infl_parsed: InflationQuote =
        serde_json::from_str(&infl_json).expect("deserialize inflation");
    match infl_parsed {
        InflationQuote::InflationSwap { rate, .. } => {
            assert!(
                (rate - 0.025).abs() < tolerances::TIGHT,
                "inflation roundtrip rate mismatch: expected 0.025, got {rate}"
            );
        }
        other @ InflationQuote::YoYInflationSwap { .. } => {
            panic!("expected InflationSwap, got {:?}", other)
        }
    }

    let vol = VolQuote::OptionVol {
        id: QuoteId::new("SPX-VOL-20241220-4500-RT"),
        underlying: UnderlyingId::new("SPX"),
        expiry: d(2024, time::Month::December, 20),
        strike: 4500.0,
        vol: 0.20,
    };
    let vol_json = serde_json::to_string(&vol).expect("serialize vol");
    let vol_parsed: VolQuote = serde_json::from_str(&vol_json).expect("deserialize vol");
    match vol_parsed {
        VolQuote::OptionVol { vol, .. } => {
            assert!(
                (vol - 0.20).abs() < tolerances::TIGHT,
                "vol roundtrip mismatch: expected 0.20, got {vol}"
            );
        }
        other => panic!("expected OptionVol, got {:?}", other),
    }
}

#[test]
fn quote_rejects_invalid_dates() {
    let infl_bad_date = r#"
    {
      "inflation_swap": {
        "maturity": "2029-13-20",
        "rate": 0.025,
        "index": "US-CPI-U",
        "convention": "USD-CPI"
      }
    }"#;
    assert!(
        serde_json::from_str::<InflationQuote>(infl_bad_date).is_err(),
        "invalid inflation maturity date should be rejected"
    );

    let vol_bad_date = r#"
    {
      "swaption_vol": {
        "expiry": "2025-06-20",
        "maturity": "2030-14-20",
        "strike": 0.045,
        "vol": 0.15,
        "quote_type": "Normal",
        "convention": "USD"
      }
    }"#;
    assert!(
        serde_json::from_str::<VolQuote>(vol_bad_date).is_err(),
        "invalid swaption maturity date should be rejected"
    );
}

#[test]
fn quote_denies_unknown_fields() {
    // All these schemas use `deny_unknown_fields`; validate it on at least one variant each.

    let legacy_rate_future = r#"
    {
      "type": "futures",
      "id": "SR3-MAR25",
      "contract": "CME:SR3",
      "expiry": "2025-03-17",
      "price": 95.0,
      "convexity_adjustment": 0.0,
      "vol_surface_id": "USD-SR3-VOL"
    }"#;
    assert!(serde_json::from_str::<RateQuote>(legacy_rate_future).is_err());

    let cds_bad = r#"
    {
      "type": "cds_par_spread",
      "id": "CDS-ACME-5Y",
      "entity": "ACME",
      "convention": { "currency": "USD", "doc_clause": "cr14" },
      "pillar": { "tenor": "5Y" },
      "spread_bp": 100.0,
      "recovery_rate": 0.4,
      "extra": 1
    }"#;
    assert!(serde_json::from_str::<CdsQuote>(cds_bad).is_err());

    let infl_bad = r#"
    {
      "inflation_swap": {
        "maturity": "2029-06-20",
        "rate": 0.025,
        "index": "US-CPI-U",
        "convention": "USD-CPI",
        "extra": true
      }
    }"#;
    assert!(serde_json::from_str::<InflationQuote>(infl_bad).is_err());

    let vol_bad = r#"
    {
      "option_vol": {
        "underlying": "SPX",
        "expiry": "2024-12-20",
        "strike": 4500.0,
        "vol": 0.20,
        "convention": "USD-EQUITY",
        "extra": 123
      }
    }"#;
    assert!(serde_json::from_str::<VolQuote>(vol_bad).is_err());
}

#[test]
fn xccy_quote_helpers_preserve_ids() {
    let xccy = XccyQuote {
        id: QuoteId::new("EURUSD-XCCY-5Y"),
        convention: XccyConventionId::new("EUR/USD-XCCY"),
        far_pillar: Pillar::Tenor("5Y".parse().expect("valid tenor")),
        basis_spread_bp: 12.5,
        spot_fx: Some(1.08),
    };
    assert_eq!(xccy.id().as_str(), "EURUSD-XCCY-5Y");
    assert!((xccy.basis_spread_bp - 12.5).abs() < tolerances::TIGHT);
}

#[test]
fn convention_ids_and_doc_clause_names_roundtrip() {
    let xccy = XccyConventionId::new("EUR/USD-XCCY");

    assert_eq!(xccy.to_string(), "EUR/USD-XCCY");

    let clause = CdsDocClause::from_str("isda_na").expect("canonical name should parse");
    assert_eq!(clause, CdsDocClause::IsdaNa);
    let xr = CdsDocClause::from_str("xr14").expect("canonical name should parse");
    assert_eq!(xr, CdsDocClause::Xr14);
    assert!(CdsDocClause::from_str("xr").is_err());
    let err = CdsDocClause::from_str("bad_clause").expect_err("unknown name should fail");
    assert!(err.contains("Unknown CDS doc clause"));

    let key = CdsConventionKey {
        currency: Currency::USD,
        doc_clause: CdsDocClause::Cr14,
    };
    assert_eq!(key.to_string(), "USD:cr14");
}
