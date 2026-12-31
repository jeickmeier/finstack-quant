//! Failure mode coverage for plan-driven calibration preflight checks.

use crate::cal_utils;
use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::schema::{
    BaseCorrelationParams, CalibrationEnvelope, CalibrationPlan, CalibrationStep,
    ForwardCurveParams, HazardCurveParams, InflationCurveParams, StepParams,
    SurfaceExtrapolationPolicy, SwaptionVolConvention, SwaptionVolParams, VolSurfaceParams,
};
use finstack_quant_calibration::quotes::CdsQuote;
use finstack_quant_calibration::quotes::CdsTrancheQuote;
use finstack_quant_calibration::quotes::InflationQuote;
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::{Pillar, QuoteId};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::InflationIndex;
use finstack_quant_core::market_data::term_structures::BaseCorrelationCurve;
use finstack_quant_core::market_data::term_structures::CreditIndexData;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use finstack_quant_valuations_test_support::fixtures;
use std::sync::Arc;
use time::Month;

/// Reuse shared base_date from fixtures module.
fn base_date() -> Date {
    fixtures::base_date()
}

/// Reuse shared minimal USD discount curve from fixtures module.
fn usd_discount_curve(base_date: Date) -> DiscountCurve {
    fixtures::usd_discount_curve_minimal(base_date, "USD-OIS")
}

fn envelope_for_step(
    step: CalibrationStep,
    quotes: Vec<MarketQuote>,
    source_market: MarketContext,
) -> CalibrationEnvelope {
    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert(step.quote_set.clone(), cal_utils::quote_set_ids(&quotes));
    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![step],
    };

    CalibrationEnvelope {
        schema_url: None,

        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    }
}

#[test]
fn hazard_preflight_rejects_entity_mismatch() {
    let base_date = base_date();
    let discount = usd_discount_curve(base_date);
    let source_market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");

    let quote = MarketQuote::Cds(CdsQuote::CdsParSpread {
        id: QuoteId::new("CDS-ACME-5Y"),
        entity: "ACME".to_string(),
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::Cr14,
        },
        pillar: Pillar::Tenor("5Y".parse().expect("tenor")),
        spread_bp: 120.0,
        recovery_rate: 0.40,
    });

    let step = CalibrationStep {
        id: "hazard".to_string(),
        quote_set: "cds".to_string(),
        params: StepParams::Hazard(HazardCurveParams {
            curve_id: "ACME-CDS".into(),
            entity: "BETA".to_string(),
            seniority: finstack_quant_core::market_data::term_structures::Seniority::Senior,
            currency: Currency::USD,
            base_date,
            discount_curve_id: "USD-OIS".into(),
            recovery_rate: 0.40,
            notional: 1.0,
            method: Default::default(),

            doc_clause: None,
            cds_valuation_convention: None,
        }),
    };

    let envelope = envelope_for_step(step, vec![quote], source_market);
    let err = engine::calibrate(&envelope).expect_err("entity mismatch should fail");
    let msg = err.to_string();
    assert!(msg.contains("entity mismatch"), "unexpected error: {msg}");
}

#[test]
fn inflation_preflight_rejects_invalid_observation_lag() {
    let base_date = base_date();
    let discount = usd_discount_curve(base_date);
    let source_market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");

    let quote = MarketQuote::Inflation(InflationQuote::InflationSwap {
        id: QuoteId::new("USA-CPI-U-ZCIS-20300102"),
        maturity: Date::from_calendar_date(2030, Month::January, 2).expect("maturity"),
        rate: 0.02,
        index: "USA-CPI-U".to_string(),
        convention:
            finstack_quant_valuations_core::market::conventions::ids::InflationSwapConventionId::new(
                "USD",
            ),
    });

    let step = CalibrationStep {
        id: "infl".to_string(),
        quote_set: "infl".to_string(),
        params: StepParams::Inflation(InflationCurveParams {
            curve_id: "USD-CPI".into(),
            currency: Currency::USD,
            base_date,
            discount_curve_id: "USD-OIS".into(),
            index: "USA-CPI-U".to_string(),
            observation_lag: "3Q".to_string(),
            base_cpi: 100.0,
            source_base_date: base_date,
            source_base_cpi: 100.0,
            day_count: finstack_quant_core::dates::DayCount::Act365F,
            calendar_id: None,
            extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Flat,
            notional: 1.0,
            method: Default::default(),
            interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
        }),
    };

    let envelope = envelope_for_step(step, vec![quote], source_market);
    let err = engine::calibrate(&envelope).expect_err("invalid lag should fail");
    let msg = err.to_string();
    assert!(
        msg.contains("Invalid inflation lag"),
        "unexpected error: {msg}"
    );
}

#[test]
fn inflation_preflight_rejects_day_based_observation_lag() {
    let base_date = base_date();
    let discount = usd_discount_curve(base_date);
    let source_market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");

    let quote = MarketQuote::Inflation(InflationQuote::InflationSwap {
        id: QuoteId::new("USA-CPI-U-ZCIS-20300102"),
        maturity: Date::from_calendar_date(2030, Month::January, 2).expect("maturity"),
        rate: 0.02,
        index: "USA-CPI-U".to_string(),
        convention:
            finstack_quant_valuations_core::market::conventions::ids::InflationSwapConventionId::new(
                "USD",
            ),
    });

    let step = CalibrationStep {
        id: "infl".to_string(),
        quote_set: "infl".to_string(),
        params: StepParams::Inflation(InflationCurveParams {
            curve_id: "USD-CPI".into(),
            currency: Currency::USD,
            base_date,
            discount_curve_id: "USD-OIS".into(),
            index: "USA-CPI-U".to_string(),
            observation_lag: "90D".to_string(),
            base_cpi: 100.0,
            source_base_date: base_date,
            source_base_cpi: 100.0,
            day_count: finstack_quant_core::dates::DayCount::Act365F,
            calendar_id: None,
            extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Flat,
            notional: 1.0,
            method: Default::default(),
            interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
        }),
    };

    let envelope = envelope_for_step(step, vec![quote], source_market);
    let err = engine::calibrate(&envelope).expect_err("day-based lag should fail in preflight");
    let msg = err.to_string();
    assert!(
        msg.contains("day-based observation lags"),
        "unexpected error: {msg}"
    );
}

#[test]
fn vol_surface_deserialization_rejects_unknown_model() {
    let base_date = base_date();

    let step = CalibrationStep {
        id: "vol".to_string(),
        quote_set: "vols".to_string(),
        params: StepParams::VolSurface(VolSurfaceParams {
            sabr_controls: finstack_quant_models::volatility::sabr::SabrFitControls {
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 2000,
                nu_bounds: [0.001, 2.0],
                rho_bounds: [-0.99, 0.99],
            },
            sabr_mode: finstack_quant_models::volatility::sabr::SabrFitMode::Free,
            vol_surface_id: "USD-SWAPTION-SABR".to_string(),
            base_date,
            underlying_ticker: "USD-SWAPTION".to_string(),
            discount_curve_id: Some("USD-OIS".into()),
            beta: 0.5,
            target_expiries: Vec::new(),
            target_strikes: Vec::new(),
            spot_override: None,
            dividend_yield_override: None,
            expiry_extrapolation:
                finstack_quant_calibration::api::schema::FittedExpiryExtrapolation::Error,
        }),
    };

    let mut encoded = serde_json::to_value(step).expect("calibration step must serialize");
    encoded["model"] = serde_json::json!("heston");
    let err = serde_json::from_value::<CalibrationStep>(encoded)
        .expect_err("unknown model must fail at the serde boundary");
    let msg = err.to_string();
    assert!(msg.contains("unknown field"), "unexpected error: {msg}");
}

#[test]
fn swaption_vol_preflight_rejects_invalid_shift() {
    let base_date = base_date();
    let discount = usd_discount_curve(base_date);
    let source_market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");

    let step = CalibrationStep {
        id: "swaption".to_string(),
        quote_set: "swaption_quotes".to_string(),
        params: StepParams::SwaptionVol(SwaptionVolParams {
            sabr_controls: finstack_quant_models::volatility::sabr::SabrFitControls {
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 2000,
                nu_bounds: [0.001, 2.0],
                rho_bounds: [-0.99, 0.99],
            },
            sabr_mode: finstack_quant_models::volatility::sabr::SabrFitMode::Free,
            vol_surface_id: "USD-SWAPTION-VOL".to_string(),
            base_date,
            discount_curve_id: "USD-OIS".into(),
            forward_id: None,
            currency: Currency::USD,
            vol_convention: SwaptionVolConvention::ShiftedLognormal { shift: f64::NAN },
            sabr_beta: 0.5,
            target_expiries: Vec::new(),
            target_tenors: Vec::new(),
            calendar_id: None,
            fixed_day_count: None,
            swap_index: None,
            vol_tolerance: None,
            sabr_extrapolation: SurfaceExtrapolationPolicy::Error,
        }),
    };

    let envelope = envelope_for_step(step, Vec::new(), source_market);
    let err = engine::calibrate(&envelope).expect_err("invalid shift should fail");
    let msg = err.to_string();
    assert!(msg.contains("Shifted lognormal"), "unexpected error: {msg}");
}

#[test]
fn base_correlation_preflight_rejects_invalid_attachment_detachment() {
    let base_date = base_date();
    let hazard = Arc::new(
        HazardCurve::builder("CDX-HAZARD")
            .base_date(base_date)
            .knots(vec![(1.0, 0.01), (5.0, 0.02)])
            .recovery_rate(0.40)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard curve"),
    );
    let base_corr = Arc::new(
        BaseCorrelationCurve::builder("CDX-CORR")
            .knots(vec![(3.0, 0.25), (10.0, 0.55)])
            .build()
            .expect("base correlation curve"),
    );
    let index_data = CreditIndexData::builder()
        .homogeneous(125, 0.40)
        .index_credit_curve(std::sync::Arc::clone(&hazard))
        .base_correlation_curve(std::sync::Arc::clone(&base_corr))
        .build()
        .expect("credit index data");

    let source_market = MarketContext::new()
        .insert(hazard.as_ref().clone())
        .expect("insert market curve")
        .insert(base_corr.as_ref().clone())
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG", index_data)
        .expect("credit index dependencies");

    let tranche_quote = MarketQuote::CdsTranche(CdsTrancheQuote {
        schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
            first_accrual_day: time::macros::date!(2024 - 12 - 20),
            calendar_id: "nyse".into(),
        },
        terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
            first_covered_day: time::macros::date!(2024 - 12 - 20),
            settlement: finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(
            ),
        },
        fit_tolerance: 1e-3,
        upfront_basis: finstack_quant_calibration::quotes::CdsUpfrontBasis::ActualCash,
        settlement_date: base_date,
        credit_events: Vec::new(),
        id: QuoteId::new("CDX-IG-7-3"),
        index: "CDX.NA.IG".to_string(),
        series: 1,
        index_version: 1,
        attachment: 0.07,
        detachment: 0.03,
        maturity: Date::from_calendar_date(2030, Month::June, 20).expect("maturity"),
        upfront_fraction: -0.02,
        coupon_bp: 500.0,
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::Cr14,
        },
    });

    let step = CalibrationStep {
        id: "corr".to_string(),
        quote_set: "tranche".to_string(),
        params: StepParams::BaseCorrelation(BaseCorrelationParams {
            copula: finstack_quant_models::correlation::CopulaSpec::Gaussian,
            index_id: "CDX.NA.IG".to_string(),
            series: 41,
            index_version: 1,
            curve_id: "CDX.NA.IG_CORR".into(),
            maturity: time::macros::date!(2030 - 06 - 20),
            base_date,
            discount_curve_id: "USD-OIS".into(),
            currency: Currency::USD,
            notional: 1.0,
        }),
    };

    let envelope = envelope_for_step(step, vec![tranche_quote], source_market);
    let err = engine::calibrate(&envelope).expect_err("invalid tranche should fail");
    let msg = err.to_string();
    assert!(
        msg.contains("attachment must be less than detachment"),
        "unexpected error: {msg}"
    );
}

#[test]
fn base_correlation_preflight_requires_credit_index_data() {
    let base_date = base_date();
    let discount = usd_discount_curve(base_date);
    let source_market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");

    let tranche_quote = MarketQuote::CdsTranche(CdsTrancheQuote {
        schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
            first_accrual_day: time::macros::date!(2024 - 12 - 20),
            calendar_id: "nyse".into(),
        },
        terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
            first_covered_day: time::macros::date!(2024 - 12 - 20),
            settlement: finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(
            ),
        },
        fit_tolerance: 1e-3,
        upfront_basis: finstack_quant_calibration::quotes::CdsUpfrontBasis::ActualCash,
        settlement_date: base_date,
        credit_events: Vec::new(),
        id: QuoteId::new("CDX-IG-0-3"),
        index: "CDX.NA.IG".to_string(),
        series: 1,
        index_version: 1,
        attachment: 0.0,
        detachment: 0.03,
        maturity: Date::from_calendar_date(2030, Month::June, 20).expect("maturity"),
        upfront_fraction: -0.02,
        coupon_bp: 500.0,
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::Cr14,
        },
    });

    let step = CalibrationStep {
        id: "corr".to_string(),
        quote_set: "tranche".to_string(),
        params: StepParams::BaseCorrelation(BaseCorrelationParams {
            copula: finstack_quant_models::correlation::CopulaSpec::Gaussian,
            index_id: "CDX.NA.IG".to_string(),
            series: 41,
            index_version: 1,
            curve_id: "CDX.NA.IG_CORR".into(),
            maturity: time::macros::date!(2030 - 06 - 20),
            base_date,
            discount_curve_id: "USD-OIS".into(),
            currency: Currency::USD,
            notional: 1.0,
        }),
    };

    let envelope = envelope_for_step(step, vec![tranche_quote], source_market);
    let err = engine::calibrate(&envelope).expect_err("missing credit index should fail");
    let details = err.details();
    assert_eq!(details.stage, engine::ExecutionStage::Ingestion);
    assert!(matches!(
        details.envelope_error,
        Some(finstack_quant_calibration::api::errors::EnvelopeError::MissingDependency {
            missing_id,
            ..
        }) if missing_id == "CDX.NA.IG"
    ));
}

#[test]
fn base_correlation_preflight_rejects_non_monotone_tranche_points() {
    let base_date = base_date();
    let hazard = Arc::new(
        HazardCurve::builder("CDX-HAZARD")
            .base_date(base_date)
            .knots(vec![(1.0, 0.01), (5.0, 0.02)])
            .recovery_rate(0.40)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .build()
            .expect("hazard curve"),
    );
    let base_corr = Arc::new(
        BaseCorrelationCurve::builder("CDX-CORR")
            .knots(vec![(3.0, 0.25), (10.0, 0.55)])
            .build()
            .expect("base correlation curve"),
    );
    let hazard_clone = hazard.as_ref().clone();
    let base_corr_clone = base_corr.as_ref().clone();
    let index_data = CreditIndexData::builder()
        .homogeneous(125, 0.40)
        .index_credit_curve(hazard)
        .base_correlation_curve(base_corr)
        .build()
        .expect("credit index data");

    let source_market = MarketContext::new()
        .insert(hazard_clone)
        .expect("insert market curve")
        .insert(base_corr_clone)
        .expect("insert market curve")
        .insert_credit_index("CDX.NA.IG", index_data)
        .expect("credit index dependencies");

    let tranche_quote = MarketQuote::CdsTranche(CdsTrancheQuote {
        schedule: finstack_quant_valuations_credit::cds_tranche::TrancheSchedule::Quarterly {
            first_accrual_day: time::macros::date!(2024 - 12 - 20),
            calendar_id: "nyse".into(),
        },
        terms: finstack_quant_valuations_credit::cds_tranche::TrancheTerms {
            first_covered_day: time::macros::date!(2024 - 12 - 20),
            settlement: finstack_quant_valuations_credit::cds_tranche::TrancheSettlement::same_day(
            ),
        },
        fit_tolerance: 1e-3,
        upfront_basis: finstack_quant_calibration::quotes::CdsUpfrontBasis::ActualCash,
        settlement_date: base_date,
        credit_events: Vec::new(),
        id: QuoteId::new("CDX-IG-7-3"),
        index: "CDX.NA.IG".to_string(),
        series: 1,
        index_version: 1,
        attachment: 0.15,
        detachment: 0.10, // invalid: detachment < attachment
        maturity: Date::from_calendar_date(2030, Month::June, 20).expect("maturity"),
        upfront_fraction: -0.02,
        coupon_bp: 500.0,
        convention: CdsConventionKey {
            currency: Currency::USD,
            doc_clause: CdsDocClause::Cr14,
        },
    });

    let step = CalibrationStep {
        id: "corr".to_string(),
        quote_set: "tranche".to_string(),
        params: StepParams::BaseCorrelation(BaseCorrelationParams {
            copula: finstack_quant_models::correlation::CopulaSpec::Gaussian,
            index_id: "CDX.NA.IG".to_string(),
            series: 41,
            index_version: 1,
            curve_id: "CDX.NA.IG_CORR".into(),
            maturity: time::macros::date!(2030 - 06 - 20),
            base_date,
            discount_curve_id: "USD-OIS".into(),
            currency: Currency::USD,
            notional: 1.0,
        }),
    };

    let envelope = envelope_for_step(step, vec![tranche_quote], source_market);
    let err = engine::calibrate(&envelope).expect_err("invalid tranche attachment should fail");
    let msg = err.to_string();
    assert!(
        msg.contains("attachment must be less than detachment"),
        "unexpected error: {msg}"
    );
}

#[test]
fn inflation_preflight_requires_release_facts_for_unobserved_anchors() {
    let base_date = base_date();
    let discount = usd_discount_curve(base_date);
    let index = InflationIndex::new(
        "USD-CPI",
        vec![],
        finstack_quant_core::market_data::scalars::InflationSeries::new(
            "US-CPI-U",
            "fixture=100",
            false,
            Currency::USD,
            "first",
        ),
        base_date,
    )
    .expect("empty explicitly selected snapshot");

    let source_market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert_inflation_index(index);

    let quote = MarketQuote::Inflation(InflationQuote::InflationSwap {
        id: QuoteId::new("USD-CPI-ZCIS-20300102"),
        maturity: Date::from_calendar_date(2030, Month::January, 2).expect("maturity"),
        rate: 0.02,
        index: "USD-CPI".to_string(),
        convention:
            finstack_quant_valuations_core::market::conventions::ids::InflationSwapConventionId::new(
                "USD",
            ),
    });

    let step = CalibrationStep {
        id: "infl".to_string(),
        quote_set: "infl".to_string(),
        params: StepParams::Inflation(InflationCurveParams {
            curve_id: "USD-CPI".into(),
            currency: Currency::USD,
            base_date,
            discount_curve_id: "USD-OIS".into(),
            index: "USD-CPI".to_string(),
            observation_lag: "1M".to_string(),
            base_cpi: 100.0,
            source_base_date: base_date,
            source_base_cpi: 100.0,
            day_count: finstack_quant_core::dates::DayCount::Act365F,
            calendar_id: None,
            extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Flat,
            notional: 1.0,
            method: Default::default(),
            interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
        }),
    };

    let envelope = envelope_for_step(step, vec![quote], source_market);
    let err = engine::calibrate(&envelope).expect_err("missing expected releases should fail");
    let msg = err.to_string();
    assert!(msg.contains("release"), "unexpected error: {msg}");
}

#[test]
fn forward_preflight_requires_quotes() {
    let base_date = base_date();
    let discount = usd_discount_curve(base_date);
    let source_market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");

    let step = CalibrationStep {
        id: "fwd".to_string(),
        quote_set: "fwd_quotes".to_string(),
        params: StepParams::Forward(ForwardCurveParams {
            curve_id: "USD-FWD".into(),
            currency: Currency::USD,
            base_date,
            index_tenor: Some(finstack_quant_core::dates::Tenor::quarterly()),
            discount_curve_id: "USD-OIS".into(),
            interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
            extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
            conventions: Default::default(),
        }),
    };

    let envelope = envelope_for_step(step, Vec::new(), source_market);
    let err = engine::calibrate(&envelope).expect_err("missing forward quotes should fail");
    let msg = err.to_string().to_ascii_lowercase();
    assert!(
        msg.contains("too few points") || msg.contains("at least two"),
        "unexpected error: {msg}"
    );
}

#[test]
fn vol_surface_requires_quotes_even_when_params_valid() {
    let base_date = base_date();
    let discount = usd_discount_curve(base_date);
    let source_market = cal_utils::spx_market()
        .insert(discount)
        .expect("insert market curve");

    let step = CalibrationStep {
        id: "vol".to_string(),
        quote_set: "vols".to_string(),
        params: StepParams::VolSurface(VolSurfaceParams {
            sabr_controls: finstack_quant_models::volatility::sabr::SabrFitControls {
                residual_tolerance: 1e-12,
                step_tolerance: 1e-12,
                max_iterations: 2000,
                nu_bounds: [0.001, 2.0],
                rho_bounds: [-0.99, 0.99],
            },
            sabr_mode: finstack_quant_models::volatility::sabr::SabrFitMode::Free,
            vol_surface_id: "EQ-VOL".to_string(),
            base_date,
            underlying_ticker: "SPX".to_string(),
            discount_curve_id: Some("USD-OIS".into()),
            beta: 0.5,
            target_expiries: vec![1.0], // year fraction (validated by the surface target)
            target_strikes: vec![0.9, 1.0, 1.1],
            spot_override: None,
            dividend_yield_override: None,
            expiry_extrapolation:
                finstack_quant_calibration::api::schema::FittedExpiryExtrapolation::Error,
        }),
    };

    let envelope = envelope_for_step(step, Vec::new(), source_market);
    let err = engine::calibrate(&envelope).expect_err("missing vol quotes should fail");
    let msg = err.to_string().to_ascii_lowercase();
    assert!(
        msg.contains("too few points") || msg.contains("at least two"),
        "unexpected error: {msg}"
    );
}
