//! Serialization tests for the plan-driven calibration canonical API.
//!
//! canonical introduces a strict JSON contract for plan-driven execution:
//! - `CalibrationEnvelope` and `CalibrationPlan` (`deny_unknown_fields`)
//! - `StepParams` for discount/forward/hazard/inflation/vol/swaption/base-correlation
//! - Domain quotes (`MarketQuote` + concrete quote enums)

use crate::cal_utils;
use finstack_quant_calibration::CalibrationMethod;
use finstack_quant_calibration::api::market_datum::MarketDatum;
use finstack_quant_calibration::api::schema::{
    BaseCorrelationParams, CalibrationEnvelope, CalibrationPlan, CalibrationStep,
    DiscountCurveParams, FittedExpiryExtrapolation, ForwardCurveParams, HazardCurveParams,
    HullWhiteStepParams, InflationCurveParams, StepParams, SurfaceExtrapolationPolicy,
    SviSurfaceParams, SwaptionVolParams, VolSurfaceParams,
};
use finstack_quant_calibration::quotes::CdsQuote;
use finstack_quant_calibration::quotes::CdsTrancheQuote;
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::RateQuote;
use finstack_quant_calibration::quotes::VolQuote;
use finstack_quant_calibration::quotes::{Pillar, QuoteId};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::surfaces::VolQuoteType;
use finstack_quant_core::market_data::term_structures::Seniority;
use finstack_quant_core::math::interp::ExtrapolationPolicy;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::types::IndexId;
use finstack_quant_valuations_core::market::conventions::ids::{
    CdsConventionKey, CdsDocClause, SwaptionConventionId,
};
use time::Month;

fn maybe_print_json(json: &str) {
    if std::env::var("FINSTACK_TEST_LOG_JSON").is_ok() {
        println!("JSON representation:\n{}\n", json);
    }
}

fn roundtrip_json<T>(value: &T) -> T
where
    T: serde::Serialize + serde::de::DeserializeOwned + std::fmt::Debug,
{
    let json = serde_json::to_string_pretty(value).expect("serialize");
    maybe_print_json(&json);
    serde_json::from_str(&json).expect("deserialize")
}

#[test]
fn envelope_v2_roundtrips() {
    let base_date = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let currency = Currency::USD;

    let rates_quotes = vec![MarketQuote::Rates(RateQuote::Deposit {
        id: QuoteId::new(format!("DEP-{:?}", base_date + time::Duration::days(30))),
        index: IndexId::new("USD-Deposit"),
        pillar: Pillar::Date(base_date + time::Duration::days(30)),
        rate: 0.05,
    })];

    let mut market_data: Vec<MarketDatum> = Vec::new();
    cal_utils::extend_market_data(&mut market_data, &rates_quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("rates".to_string(), cal_utils::quote_set_ids(&rates_quotes));

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "step_1".to_string(),
            quote_set: "rates".to_string(),
            params: StepParams::Discount(DiscountCurveParams {
                curve_id: CurveId::from("USD-OIS"),
                currency,
                base_date,
                method: CalibrationMethod::Bootstrap,
                interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
                extrapolation: ExtrapolationPolicy::Extend,
                overnight_projection: None,
                pricing_forward_id: None,
                conventions: Default::default(),
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: Vec::new(),
    };

    let decoded = roundtrip_json(&envelope);
    assert_eq!(
        decoded.schema,
        finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT
    );
    assert_eq!(decoded.plan.steps.len(), 1);
}

#[test]
fn step_params_v2_roundtrip_for_all_variants() {
    let base_date = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let currency = Currency::USD;

    let discount = StepParams::Discount(DiscountCurveParams {
        curve_id: "USD-OIS".into(),
        currency,
        base_date,
        method: CalibrationMethod::Bootstrap,
        interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
        extrapolation: ExtrapolationPolicy::Extend,
        overnight_projection: None,
        pricing_forward_id: None,
        conventions: Default::default(),
    });
    let _ = roundtrip_json(&discount);

    let forward = StepParams::Forward(ForwardCurveParams {
        curve_id: "USD-3M".into(),
        currency,
        base_date,
        index_tenor: Some(finstack_quant_core::dates::Tenor::quarterly()),
        discount_curve_id: "USD-OIS".into(),
        interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
        extrapolation: ExtrapolationPolicy::Extend,
        conventions: Default::default(),
    });
    let _ = roundtrip_json(&forward);

    let hazard = StepParams::Hazard(HazardCurveParams {
        curve_id: "ACME-SENIOR".into(),
        entity: "ACME".to_string(),
        seniority: Seniority::Senior,
        currency,
        base_date,
        discount_curve_id: "USD-OIS".into(),
        recovery_rate: 0.40,
        notional: 1.0,
        method: CalibrationMethod::Bootstrap,

        doc_clause: None,
        cds_valuation_convention: None,
    });
    let _ = roundtrip_json(&hazard);

    let inflation = StepParams::Inflation(InflationCurveParams {
        curve_id: "USD-CPI".into(),
        currency,
        base_date,
        discount_curve_id: "USD-OIS".into(),
        index: "USA-CPI-U".to_string(),
        observation_lag: "3M".to_string(),
        base_cpi: 100.0,
        source_base_date: base_date,
        source_base_cpi: 100.0,
        day_count: finstack_quant_core::dates::DayCount::Act365F,
        calendar_id: None,
        extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Flat,
        notional: 1.0,
        method: CalibrationMethod::Bootstrap,
        interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
    });
    let _ = roundtrip_json(&inflation);

    let vol_surface = StepParams::VolSurface(VolSurfaceParams {
        sabr_controls: finstack_quant_models::volatility::sabr::SabrFitControls {
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: 2000,
            nu_bounds: [0.001, 2.0],
            rho_bounds: [-0.99, 0.99],
        },
        sabr_mode: finstack_quant_models::volatility::sabr::SabrFitMode::Free,
        vol_surface_id: "SPX-VOL".to_string(),
        base_date,
        underlying_ticker: "SPX".to_string(),
        discount_curve_id: Some("USD-OIS".into()),
        beta: 0.5,
        target_expiries: vec![0.5, 1.0],
        target_strikes: vec![0.9, 1.0, 1.1],
        spot_override: Some(100.0),
        dividend_yield_override: Some(0.01),
        expiry_extrapolation: FittedExpiryExtrapolation::Error,
    });
    let _ = roundtrip_json(&vol_surface);

    let swaption_vol = StepParams::SwaptionVol(SwaptionVolParams {
        sabr_controls: finstack_quant_models::volatility::sabr::SabrFitControls {
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: 2000,
            nu_bounds: [0.001, 2.0],
            rho_bounds: [-0.99, 0.99],
        },
        sabr_mode: finstack_quant_models::volatility::sabr::SabrFitMode::Free,
        vol_surface_id: "USD-SWPT".to_string(),
        base_date,
        discount_curve_id: "USD-OIS".into(),
        forward_id: None,
        currency,
        vol_convention: Default::default(),
        sabr_beta: 0.0,
        target_expiries: vec![1.0, 2.0],
        target_tenors: vec![1.0, 5.0],
        calendar_id: None,
        fixed_day_count: None,
        swap_index: Some("USD-SOFR-3M".into()),
        vol_tolerance: None,
        sabr_extrapolation: SurfaceExtrapolationPolicy::Clamp,
    });
    let _ = roundtrip_json(&swaption_vol);

    let base_corr = StepParams::BaseCorrelation(BaseCorrelationParams {
        copula: finstack_quant_models::correlation::CopulaSpec::Gaussian,
        index_id: "CDX".to_string(),
        series: 40,
        index_version: 1,
        curve_id: "CDX_CORR".into(),
        maturity: time::macros::date!(2030 - 06 - 20),
        base_date,
        discount_curve_id: "USD-OIS".into(),
        currency,
        notional: 1.0,
    });
    let _ = roundtrip_json(&base_corr);
}

#[test]
fn quote_roundtrip_smoke() {
    let rq = RateQuote::Deposit {
        id: QuoteId::new(format!("DEP-{:?}", time::macros::date!(2025 - 02 - 01))),
        index: IndexId::new("USD-Deposit"),
        pillar: Pillar::Date(time::macros::date!(2025 - 02 - 01)),
        rate: 0.05,
    };
    let _ = roundtrip_json(&rq);

    let cq = CdsQuote::CdsParSpread {
        id: QuoteId::new(format!("CDS-{:?}", time::macros::date!(2030 - 01 - 01))),
        entity: "ACME".to_string(),
        pillar: Pillar::Date(time::macros::date!(2030 - 01 - 01)),
        spread_bp: 120.0,
        recovery_rate: 0.40,
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::IsdaNa,
        },
    };
    let _ = roundtrip_json(&cq);

    let vq = VolQuote::SwaptionVol {
        id: QuoteId::new("USD-SWPTN-VOL-1Yx5Y-0.04"),
        expiry: time::macros::date!(2026 - 01 - 02),
        maturity: time::macros::date!(2030 - 01 - 01),
        strike: 0.04,
        vol: 0.01,
        quote_type: VolQuoteType::Normal,
        convention: SwaptionConventionId::new("USD"),
    };
    let _ = roundtrip_json(&vq);
}

#[test]
fn envelope_unknown_field_is_rejected() {
    let payload = r#"{
        "schema": "finstack_quant.calibration/1",
        "plan": {
            "id": "p",
            "quote_sets": {},
            "steps": [],
            "settings": {},
            "oops": true
        }
    }"#;
    serde_json::from_str::<CalibrationEnvelope>(payload)
        .expect_err("unknown field should be rejected");
}

#[test]
fn test_hull_white_step_params_serde() {
    let json = r#"{"kind":"hull_white","fit_tolerance":0.0001,"id":"hw","quote_set":"swaptions","curve_id":"USD-OIS","currency":"USD","base_date":"2024-01-02"}"#;
    let step: CalibrationStep = serde_json::from_str(json).expect("should deserialize");
    assert!(matches!(step.params, StepParams::HullWhite(_)));

    // Also test roundtrip through Rust struct construction
    let base_date = Date::from_calendar_date(2024, Month::January, 2).unwrap();
    let hw = StepParams::HullWhite(HullWhiteStepParams {
        fit_tolerance: 1e-6,
        curve_id: "USD-OIS".into(),
        currency: Currency::USD,
        base_date,
        initial_kappa: Some(0.05),
        initial_sigma: None,
    });
    let _ = roundtrip_json(&hw);
}

#[test]
fn equity_surface_steps_require_explicit_tail_and_svi_quote_cap() {
    for kind in ["vol_surface", "svi_surface"] {
        let mut wire = serde_json::json!({
            "kind": kind, "base_date": "2025-01-02", "underlying_ticker": "SPX",
        });
        if kind == "vol_surface" {
            wire["sabr_controls"] = serde_json::json!({"residual_tolerance":1e-12,"step_tolerance":1e-12,"max_iterations":2000,"nu_bounds":[0.001,2.0],"rho_bounds":[-0.99,0.99]});
            wire["sabr_mode"] = "free".into();
            wire["beta"] = 0.5.into();
        }
        if kind == "svi_surface" {
            wire["fit_controls"] = serde_json::json!({"seed":{"a":0.04,"b":0.1,"rho":0.0,"m":0.0,"sigma":0.1},"residual_tolerance":1e-12,"step_tolerance":1e-12,"max_iterations":300,"density_points":[-2.0,-1.0,-0.5,-0.3,-0.1,0.0,0.1,0.3,0.5,1.0,2.0],"density_tolerance":1e-10});
            wire["slice_vol_tolerance"] = 0.005.into();
        }
        let missing_tail = serde_json::from_value::<StepParams>(wire.clone()).expect_err("tail");
        assert!(missing_tail.to_string().contains("expiry_extrapolation"));
        wire["expiry_extrapolation"] = "clamp".into();
        assert!(serde_json::from_value::<StepParams>(wire.clone()).is_err());
        for tail in ["error", "flat_total_variance"] {
            wire["expiry_extrapolation"] = tail.into();
            serde_json::from_value::<StepParams>(wire.clone()).expect("elected tail");
        }
        if kind == "svi_surface" {
            wire.as_object_mut()
                .expect("object")
                .remove("slice_vol_tolerance");
            let missing_cap = serde_json::from_value::<StepParams>(wire).expect_err("fit cap");
            assert!(missing_cap.to_string().contains("slice_vol_tolerance"));
        }
    }
}

#[test]
fn test_svi_surface_step_params_serde() {
    let json = r#"{"kind":"svi_surface","slice_vol_tolerance":0.005,"fit_controls":{"seed":{"a":0.04,"b":0.1,"rho":0.0,"m":0.0,"sigma":0.1},"residual_tolerance":1e-12,"step_tolerance":1e-12,"max_iterations":300,"density_points":[-2.0,-1.0,-0.5,-0.3,-0.1,0.0,0.1,0.3,0.5,1.0,2.0],"density_tolerance":1e-10},"expiry_extrapolation":"error","id":"svi","quote_set":"vols","vol_surface_id":"EQ_SPX","base_date":"2024-01-02","underlying_ticker":"SPX"}"#;
    let step: CalibrationStep = serde_json::from_str(json).expect("should deserialize");
    assert!(matches!(step.params, StepParams::SviSurface(_)));

    // Also test roundtrip through Rust struct construction
    let base_date = Date::from_calendar_date(2024, Month::January, 2).unwrap();
    let svi = StepParams::SviSurface(SviSurfaceParams {
        expiry_extrapolation: FittedExpiryExtrapolation::Error,
        slice_vol_tolerance: 0.005,
        fit_controls: finstack_quant_models::volatility::svi::SviFitControls {
            seed: finstack_quant_models::volatility::svi::SviParams::new(0.04, 0.1, 0., 0., 0.1)
                .expect("interior seed"),
            residual_tolerance: 1e-12,
            step_tolerance: 1e-12,
            max_iterations: 300,
            density_points: vec![-2., -1., -0.5, -0.3, -0.1, 0., 0.1, 0.3, 0.5, 1., 2.],
            density_tolerance: 1e-10,
        },
        vol_surface_id: "EQ_SPX".to_string(),
        base_date,
        underlying_ticker: "SPX".to_string(),
        discount_curve_id: Some("USD-OIS".into()),
        target_expiries: vec![0.5, 1.0],
        target_strikes: vec![90.0, 100.0, 110.0],
        spot_override: Some(100.0),
        dividend_yield_override: None,
    });
    let _ = roundtrip_json(&svi);
}

#[test]
// schema-rejection-test: CdsQuote::CdsUpfront `running_spread_bp`
fn cds_upfront_quote_rejects_running_spread_bp() {
    let quote = CdsQuote::CdsUpfront {
        id: QuoteId::new("CDS-UPF-5Y"),
        entity: "ACME".to_string(),
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::Cr14,
        },
        pillar: Pillar::Tenor("5Y".parse().expect("tenor")),
        coupon_bp: 500.0,
        upfront_fraction: 0.02,
        upfront_basis: finstack_quant_calibration::quotes::CdsUpfrontBasis::Clean,
        recovery_rate: 0.40,
    };
    let mut json = serde_json::to_value(&quote).expect("serialize");
    let object = json.as_object_mut().expect("object");
    let coupon = object.remove("coupon_bp").expect("coupon_bp present");
    object.insert("running_spread_bp".to_string(), coupon);
    let err = serde_json::from_value::<CdsQuote>(json).expect_err("running_spread_bp retired");
    assert!(err.to_string().contains("running_spread_bp"), "{err}");
}

#[test]
// schema-rejection-test: CdsTrancheQuote `running_spread_bp`
fn cds_tranche_quote_rejects_running_spread_bp() {
    let quote = CdsTrancheQuote {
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
        series: 46,
        index_version: 1,
        attachment: 0.03,
        detachment: 0.07,
        maturity: Date::from_calendar_date(2029, Month::June, 20).expect("date"),
        upfront_fraction: -0.025,
        coupon_bp: 500.0,
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::Cr14,
        },
    };
    let mut json = serde_json::to_value(&quote).expect("serialize");
    for missing in ["schedule", "terms"] {
        let mut invalid = json.clone();
        invalid.as_object_mut().expect("quote").remove(missing);
        assert!(serde_json::from_value::<CdsTrancheQuote>(invalid).is_err());
    }
    for date in ["2025-03-19", "2029-06-21"] {
        let mut invalid = json.clone();
        invalid["terms"]["first_covered_day"] = serde_json::json!(date);
        assert!(serde_json::from_value::<CdsTrancheQuote>(invalid).is_err());
    }
    let mut invalid = json.clone();
    invalid["terms"]["settlement"]["limits"]["max_factor_evaluations"] = serde_json::json!(0);
    assert!(serde_json::from_value::<CdsTrancheQuote>(invalid).is_err());
    for coupon in [0.0_f64, -50.0] {
        let mut signed = json.clone();
        signed["coupon_bp"] = serde_json::json!(coupon);
        let parsed = serde_json::from_value::<CdsTrancheQuote>(signed).expect("signed coupon");
        assert_eq!(parsed.coupon_bp.to_bits(), coupon.to_bits());
    }
    let object = json.as_object_mut().expect("object");
    let coupon = object.remove("coupon_bp").expect("coupon_bp present");
    object.insert("running_spread_bp".to_string(), coupon);
    let err =
        serde_json::from_value::<CdsTrancheQuote>(json).expect_err("running_spread_bp retired");
    assert!(err.to_string().contains("running_spread_bp"), "{err}");
}

#[test]
// schema-rejection-test: BaseCorrelationParams `use_imm_dates`
fn base_correlation_params_reject_use_imm_dates() {
    let params = BaseCorrelationParams {
        copula: finstack_quant_models::correlation::CopulaSpec::Gaussian,
        index_id: "CDX".to_string(),
        series: 40,
        index_version: 1,
        curve_id: "CDX_CORR".into(),
        maturity: time::macros::date!(2030 - 06 - 20),
        base_date: Date::from_calendar_date(2025, Month::January, 2).expect("date"),
        discount_curve_id: "USD-OIS".into(),
        currency: Currency::USD,
        notional: 1.0,
    };
    let mut json = serde_json::to_value(&params).expect("serialize");
    assert!(json.get("date_regime").is_none());
    let mut stale = json.clone();
    stale["date_regime"] = serde_json::json!("standard");
    assert!(serde_json::from_value::<BaseCorrelationParams>(stale).is_err());
    json.as_object_mut()
        .expect("object")
        .insert("use_imm_dates".to_string(), serde_json::json!(true));
    let err =
        serde_json::from_value::<BaseCorrelationParams>(json).expect_err("use_imm_dates retired");
    assert!(err.to_string().contains("use_imm_dates"), "{err}");
}
