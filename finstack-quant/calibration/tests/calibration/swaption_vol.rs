//! Integration test for swaption volatility calibration (canonical).

// See `finstack_quant_calibration::api::engine`'s crate-internal
// `#![allow(clippy::result_large_err)]`: `ExecuteError::Envelope` carries a
// full diagnostic payload by design; that allow does not reach this
// integration-test crate, so it is repeated here for the closure below.
#![allow(clippy::result_large_err)]

use finstack_quant_calibration::CalibrationConfig;
use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationStep, StepParams, SurfaceExtrapolationPolicy,
    SwaptionVolConvention, SwaptionVolParams,
};
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::QuoteId;
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::VolQuoteType;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_models::volatility::{VolBoundary, VolPoint};
use finstack_quant_valuations_core::instruments::SettlementType;
use finstack_quant_valuations_core::market::conventions::ids::SwaptionConventionId;
use finstack_quant_valuations_rates::VolatilityModel;
use finstack_quant_valuations_rates::swaption::{CashSettlementMethod, Swaption};
use finstack_quant_valuations_rates::{FixedLegSpec, FloatLegSpec};
use rust_decimal::Decimal;

use crate::cal_utils;
use finstack_quant_calibration::quotes::VolQuote;
use time::Month;

use super::tolerances;

fn create_test_discount_curve(base_date: Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![
            (0.0, 1.0),   // Today
            (0.25, 0.99), // 3M: ~4% rate
            (1.0, 0.96),  // 1Y: ~4% rate
            (2.0, 0.92),  // 2Y: ~4% rate
            (5.0, 0.80),  // 5Y: ~4% rate
            (10.0, 0.64), // 10Y: ~4% rate
        ])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve")
}

fn create_test_swaption_quotes() -> Vec<MarketQuote> {
    vec![
        // 1Y x 1Y bucket (5 strikes)
        MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new("USD-SWPTN-VOL-1Yx1Y-0.035"),
            expiry: Date::from_calendar_date(2026, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2027, Month::January, 5).unwrap(),
            strike: 0.035,
            vol: 0.012,
            quote_type: VolQuoteType::Normal,
            convention: SwaptionConventionId::new("USD"),
        }),
        MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new("USD-SWPTN-VOL-1Yx1Y-0.040"),
            expiry: Date::from_calendar_date(2026, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2027, Month::January, 5).unwrap(),
            strike: 0.040,
            vol: 0.010,
            quote_type: VolQuoteType::Normal,
            convention: SwaptionConventionId::new("USD"),
        }),
        MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new("USD-SWPTN-VOL-1Yx1Y-0.043"),
            expiry: Date::from_calendar_date(2026, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2027, Month::January, 5).unwrap(),
            strike: 0.043,
            vol: 0.009,
            quote_type: VolQuoteType::Normal,
            convention: SwaptionConventionId::new("USD"),
        }),
        MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new("USD-SWPTN-VOL-1Yx1Y-0.046"),
            expiry: Date::from_calendar_date(2026, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2027, Month::January, 5).unwrap(),
            strike: 0.046,
            vol: 0.010,
            quote_type: VolQuoteType::Normal,
            convention: SwaptionConventionId::new("USD"),
        }),
        MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new("USD-SWPTN-VOL-1Yx1Y-0.050"),
            expiry: Date::from_calendar_date(2026, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2027, Month::January, 5).unwrap(),
            strike: 0.050,
            vol: 0.012,
            quote_type: VolQuoteType::Normal,
            convention: SwaptionConventionId::new("USD"),
        }),
        // 1Y x 5Y bucket (5 strikes)
        MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new("USD-SWPTN-VOL-1Yx5Y-0.038"),
            expiry: Date::from_calendar_date(2026, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2031, Month::January, 5).unwrap(),
            strike: 0.038,
            vol: 0.0085,
            quote_type: VolQuoteType::Normal,
            convention: SwaptionConventionId::new("USD"),
        }),
        MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new("USD-SWPTN-VOL-1Yx5Y-0.042"),
            expiry: Date::from_calendar_date(2026, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2031, Month::January, 5).unwrap(),
            strike: 0.042,
            vol: 0.0075,
            quote_type: VolQuoteType::Normal,
            convention: SwaptionConventionId::new("USD"),
        }),
        MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new("USD-SWPTN-VOL-1Yx5Y-0.045"),
            expiry: Date::from_calendar_date(2026, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2031, Month::January, 5).unwrap(),
            strike: 0.045,
            vol: 0.007,
            quote_type: VolQuoteType::Normal,
            convention: SwaptionConventionId::new("USD"),
        }),
        MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new("USD-SWPTN-VOL-1Yx5Y-0.048"),
            expiry: Date::from_calendar_date(2026, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2031, Month::January, 5).unwrap(),
            strike: 0.048,
            vol: 0.0075,
            quote_type: VolQuoteType::Normal,
            convention: SwaptionConventionId::new("USD"),
        }),
        MarketQuote::Vol(VolQuote::SwaptionVol {
            id: QuoteId::new("USD-SWPTN-VOL-1Yx5Y-0.052"),
            expiry: Date::from_calendar_date(2026, Month::January, 1).unwrap(),
            maturity: Date::from_calendar_date(2031, Month::January, 5).unwrap(),
            strike: 0.052,
            vol: 0.0085,
            quote_type: VolQuoteType::Normal,
            convention: SwaptionConventionId::new("USD"),
        }),
    ]
}

#[test]
fn swaption_vol_step_builds_and_inserts_surface() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let currency = Currency::USD;

    let source_market = MarketContext::new()
        .insert(create_test_discount_curve(base_date))
        .expect("insert market curve");

    let swpt_quotes = create_test_swaption_quotes();
    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &swpt_quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("swpt".to_string(), cal_utils::quote_set_ids(&swpt_quotes));

    let settings = CalibrationConfig::default();

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings,
        steps: vec![CalibrationStep {
            id: "swpt".to_string(),
            quote_set: "swpt".to_string(),
            params: StepParams::SwaptionVol(SwaptionVolParams {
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
                discount_curve_id: CurveId::from("USD-OIS"),
                forward_id: None,
                currency,
                vol_convention: SwaptionVolConvention::Normal,
                sabr_beta: 0.0,
                target_expiries: vec![1.0],
                target_tenors: vec![1.0, 5.0],
                calendar_id: None,
                fixed_day_count: None,
                swap_index: Some("USD-SOFR-3M".into()),
                // Vendor-grade surface fit requirements (normal vols in decimal).
                vol_tolerance: Some(tolerances::SWAPTION_VOL_FIT_TOL_NORMAL_DECIMAL),
                sabr_extrapolation: SurfaceExtrapolationPolicy::Error,
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let result = engine::calibrate(&envelope).expect("execute");
    assert!(result.result.report.success);
    let step = result.result.step_reports.get("swpt").expect("step report");
    assert!(step.success);
    assert!(
        !step.residuals.is_empty(),
        "expected residuals for calibrated buckets"
    );
    assert!(
        step.max_residual <= tolerances::SWAPTION_VOL_FIT_TOL_NORMAL_DECIMAL,
        "swaption vol fit must be vendor-grade: max_residual={:.3e} > tol={:.3e}",
        step.max_residual,
        tolerances::SWAPTION_VOL_FIT_TOL_NORMAL_DECIMAL
    );

    let ctx = MarketContext::try_from(result.result.final_market).expect("restore context");

    // Calibration now produces a VolCube (SABR params on expiry x tenor grid).
    // Resolve the calibrated cube as a concrete VolSource.
    let vol_provider = finstack_quant_valuations_core::market::resolve_vol_source(&ctx, "USD-SWPT")
        .expect("vol cube inserted");

    // ATM strikes for each bucket (approximate).
    let v_1y_1y = vol_provider
        .quote(
            VolPoint::Cube {
                expiry: 1.0,
                tenor: 1.0,
                strike: 0.043,
                output: VolQuoteType::Normal,
            },
            VolBoundary::Flat,
        )
        .expect("clamped vol")
        .sigma;
    let v_1y_5y = vol_provider
        .quote(
            VolPoint::Cube {
                expiry: 1.0,
                tenor: 5.0,
                strike: 0.045,
                output: VolQuoteType::Normal,
            },
            VolBoundary::Flat,
        )
        .expect("clamped vol")
        .sigma;
    assert!((v_1y_1y - 0.009).abs() <= tolerances::SWAPTION_VOL_FIT_TOL_NORMAL_DECIMAL);
    assert!((v_1y_5y - 0.007).abs() <= tolerances::SWAPTION_VOL_FIT_TOL_NORMAL_DECIMAL);
}

#[test]
fn calibrated_swaption_surface_is_not_silently_reused_as_strike_surface() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let currency = Currency::USD;

    let source_market = MarketContext::new()
        .insert(create_test_discount_curve(base_date))
        .expect("insert market curve");

    let swpt_quotes = create_test_swaption_quotes();
    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &swpt_quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("swpt".to_string(), cal_utils::quote_set_ids(&swpt_quotes));

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "swpt".to_string(),
            quote_set: "swpt".to_string(),
            params: StepParams::SwaptionVol(SwaptionVolParams {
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
                discount_curve_id: CurveId::from("USD-OIS"),
                forward_id: None,
                currency,
                vol_convention: SwaptionVolConvention::Normal,
                sabr_beta: 0.0,
                target_expiries: vec![1.0],
                target_tenors: vec![1.0, 5.0],
                calendar_id: None,
                fixed_day_count: None,
                swap_index: Some("USD-SOFR-3M".into()),
                vol_tolerance: None,
                sabr_extrapolation: SurfaceExtrapolationPolicy::Error,
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let result = engine::calibrate(&envelope).expect("execute");
    let ctx = MarketContext::try_from(result.result.final_market).expect("restore context");

    let expiry = Date::from_calendar_date(2026, Month::January, 1).unwrap();
    let swap_end = Date::from_calendar_date(2031, Month::January, 1).unwrap();
    let fixed = FixedLegSpec {
        discount_curve_id: CurveId::new("USD-OIS"),
        rate: Decimal::try_from(0.045).expect("valid strike"),
        frequency: Tenor::semi_annual(),
        day_count: DayCount::Thirty360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::None,
        start: expiry,
        end: swap_end,

        payment_lag_days: 0,
        end_of_month: false,
    };
    let float = FloatLegSpec {
        discount_curve_id: CurveId::new("USD-OIS"),
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        spread_bp: Decimal::ZERO,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: None,
        stub: StubKind::None,
        reset_lag_days: 0,
        fixing_calendar_id: None,
        start: expiry,
        end: swap_end,
        compounding: FloatingLegCompounding::Simple,
        payment_lag_days: 0,
        end_of_month: false,
    };
    let swaption = Swaption::builder()
        .id(InstrumentId::new("SWPT-1Yx5Y"))
        .option_type(OptionType::Call)
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .expiry(expiry)
        .settlement(SettlementType::Physical)
        .cash_settlement_method(CashSettlementMethod::CollateralizedCashPrice)
        .vol_model(VolatilityModel::Normal)
        .vol_surface_id(CurveId::new("USD-SWPT"))
        .underlying_fixed_leg(fixed)
        .underlying_float_leg(float)
        .build()
        .expect("valid swaption");

    // Normal calibration preserves its quote convention on the expiry/tenor
    // cube. It cannot be read as a Black strike surface.
    let vol_provider = finstack_quant_valuations_core::market::resolve_vol_source(
        &ctx,
        swaption.vol_surface_id.as_str(),
    )
    .expect("vol cube should resolve as a volatility source");
    let vol = vol_provider
        .quote(
            VolPoint::Cube {
                expiry: 1.0,
                tenor: 5.0,
                strike: 0.045,
                output: VolQuoteType::Normal,
            },
            VolBoundary::Flat,
        )
        .expect("clamped vol")
        .sigma;
    assert!(
        (vol - 0.007).abs() <= tolerances::SWAPTION_VOL_FIT_TOL_NORMAL_DECIMAL,
        "VolCube should produce a valid vol"
    );
}

#[test]
fn swaption_vol_out_of_bounds_targets_error_by_default() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let currency = Currency::USD;

    let source_market = MarketContext::new()
        .insert(create_test_discount_curve(base_date))
        .expect("insert market curve");

    let swpt_quotes = create_test_swaption_quotes();
    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &swpt_quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("swpt".to_string(), cal_utils::quote_set_ids(&swpt_quotes));

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "swpt".to_string(),
            quote_set: "swpt".to_string(),
            params: StepParams::SwaptionVol(SwaptionVolParams {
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
                discount_curve_id: CurveId::from("USD-OIS"),
                forward_id: None,
                currency,
                vol_convention: SwaptionVolConvention::Normal,
                sabr_beta: 0.0,
                target_expiries: vec![0.5],
                target_tenors: vec![1.0, 5.0],
                calendar_id: None,
                fixed_day_count: None,
                swap_index: Some("USD-SOFR-3M".into()),
                vol_tolerance: None,
                sabr_extrapolation: SurfaceExtrapolationPolicy::Error,
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let err = engine::calibrate(&envelope).expect_err("out-of-bounds targets should error");
    let msg = err.to_string();
    assert!(msg.contains("out of bounds"));
    assert!(msg.contains("sabr_extrapolation"));
}

#[test]
fn swaption_vol_out_of_bounds_targets_can_clamp_when_configured() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let currency = Currency::USD;

    let source_market = MarketContext::new()
        .insert(create_test_discount_curve(base_date))
        .expect("insert market curve");

    let swpt_quotes = create_test_swaption_quotes();
    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &swpt_quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("swpt".to_string(), cal_utils::quote_set_ids(&swpt_quotes));

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "swpt".to_string(),
            quote_set: "swpt".to_string(),
            params: StepParams::SwaptionVol(SwaptionVolParams {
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
                discount_curve_id: CurveId::from("USD-OIS"),
                forward_id: None,
                currency,
                vol_convention: SwaptionVolConvention::Normal,
                sabr_beta: 0.0,
                target_expiries: vec![0.5, 1.0],
                target_tenors: vec![1.0, 5.0],
                calendar_id: None,
                fixed_day_count: None,
                swap_index: Some("USD-SOFR-3M".into()),
                vol_tolerance: None,
                sabr_extrapolation: SurfaceExtrapolationPolicy::Clamp,
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let result = engine::calibrate(&envelope).expect("execute");
    let step = result.result.step_reports.get("swpt").expect("step report");
    assert!(step.success);
    assert_eq!(
        step.metadata
            .get("clamped_target_points")
            .map(|v| v.as_str()),
        Some("2")
    );
}

#[test]
fn swaption_vol_settlement_lag_uses_canonical_tenor_axis() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    // Expiry Jan 1 2026. USD T+2 Jan 5 leaves 361/365 to maturity.
    let maturity = time::macros::date!(2027 - 01 - 01);
    let expiry_time = 1.;
    let settled_tenor_axis = 0.9890;
    let contractual_tenor = 1.;
    let execute_for_tenor = |target_tenor: f64| {
        let source_market = MarketContext::new()
            .insert(create_test_discount_curve(base_date))
            .expect("insert market curve");
        let mut swpt_quotes: Vec<_> = create_test_swaption_quotes().into_iter().take(5).collect();
        for quote in &mut swpt_quotes {
            let MarketQuote::Vol(VolQuote::SwaptionVol {
                maturity: quote_maturity,
                ..
            }) = quote
            else {
                unreachable!("fixture contains only swaption quotes");
            };
            *quote_maturity = maturity;
        }
        let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
        cal_utils::extend_market_data(&mut market_data, &swpt_quotes);
        let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
        quote_sets.insert("swpt".to_string(), cal_utils::quote_set_ids(&swpt_quotes));
        let plan = CalibrationPlan {
            id: "settled-tenor".to_string(),
            description: None,
            quote_sets: quote_sets.into_iter().collect(),
            settings: CalibrationConfig::default(),
            steps: vec![CalibrationStep {
                id: "swpt".to_string(),
                quote_set: "swpt".to_string(),
                params: StepParams::SwaptionVol(SwaptionVolParams {
                    sabr_controls: finstack_quant_models::volatility::sabr::SabrFitControls {
                        residual_tolerance: 1e-12,
                        step_tolerance: 1e-12,
                        max_iterations: 2000,
                        nu_bounds: [0.001, 2.0],
                        rho_bounds: [-0.99, 0.99],
                    },
                    sabr_mode: finstack_quant_models::volatility::sabr::SabrFitMode::Free,
                    vol_surface_id: "USD-SWPT-SETTLED".to_string(),
                    base_date,
                    discount_curve_id: CurveId::from("USD-OIS"),
                    forward_id: None,
                    currency: Currency::USD,
                    vol_convention: SwaptionVolConvention::Normal,
                    sabr_beta: 0.0,
                    target_expiries: vec![expiry_time],
                    target_tenors: vec![target_tenor],
                    calendar_id: None,
                    fixed_day_count: Some(DayCount::Act365F),
                    swap_index: Some("USD-SOFR-3M".into()),
                    vol_tolerance: Some(tolerances::SWAPTION_VOL_FIT_TOL_NORMAL_DECIMAL),
                    sabr_extrapolation: SurfaceExtrapolationPolicy::Error,
                }),
            }],
        };
        engine::calibrate(&CalibrationEnvelope {
            schema_url: None,
            schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
            plan,
            market_data,
            prior_market: prior,
        })
    };

    let result = execute_for_tenor(contractual_tenor)
        .expect("the cube must use the contractual 1Y tenor after T+2 settlement");
    let context = MarketContext::try_from(result.result.final_market).expect("restore context");
    let cube =
        finstack_quant_valuations_core::market::resolve_vol_source(&context, "USD-SWPT-SETTLED")
            .expect("contractual-coordinate cube");
    let vol = cube
        .quote(
            VolPoint::Cube {
                expiry: expiry_time,
                tenor: contractual_tenor,
                strike: 0.043,
                output: VolQuoteType::Normal,
            },
            VolBoundary::Strict,
        )
        .expect("1Y x 1Y")
        .sigma;
    assert!((vol - 0.009).abs() <= tolerances::SWAPTION_VOL_FIT_TOL_NORMAL_DECIMAL);
    let settled_error = execute_for_tenor(settled_tenor_axis)
        .expect_err("raw settled-date year fraction must not become the cube coordinate");
    assert!(settled_error.to_string().contains("out of bounds"));
}

fn calibrate_flat_normal_cube(fixed_day_count: DayCount, tenor_years: i32) -> MarketContext {
    let base_date = Date::from_calendar_date(2025, Month::January, 3).expect("base date");
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (10.0, 0.6065306597126334)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let source_market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");
    let mut quotes = Vec::new();
    for (expiry, maturity, vol) in [
        (
            Date::from_calendar_date(2025, Month::July, 2).expect("first expiry"),
            Date::from_calendar_date(2025 + tenor_years, Month::July, 7).expect("first maturity"),
            0.005,
        ),
        (
            Date::from_calendar_date(2025, Month::December, 29).expect("second expiry"),
            Date::from_calendar_date(2025 + tenor_years, Month::December, 31)
                .expect("second maturity"),
            0.02,
        ),
    ] {
        for strike in [0.04, 0.05, 0.06] {
            quotes.push(MarketQuote::Vol(VolQuote::SwaptionVol {
                id: QuoteId::new(format!("flat-{expiry}-{strike}")),
                expiry,
                maturity,
                strike,
                vol,
                quote_type: VolQuoteType::Normal,
                convention: SwaptionConventionId::new("USD"),
            }));
        }
    }
    let (prior_market, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let envelope = CalibrationEnvelope {
        schema_url: None,
        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan: CalibrationPlan {
            id: "dated-normal-cube".into(),
            description: None,
            quote_sets: [("normal".into(), cal_utils::quote_set_ids(&quotes))].into(),
            settings: CalibrationConfig::default(),
            steps: vec![CalibrationStep {
                id: "normal".into(),
                quote_set: "normal".into(),
                params: StepParams::SwaptionVol(SwaptionVolParams {
                    sabr_controls: finstack_quant_models::volatility::sabr::SabrFitControls {
                        residual_tolerance: 1e-12,
                        step_tolerance: 1e-12,
                        max_iterations: 2000,
                        nu_bounds: [0.001, 2.0],
                        rho_bounds: [-0.99, 0.99],
                    },
                    sabr_mode: finstack_quant_models::volatility::sabr::SabrFitMode::Free,
                    vol_surface_id: "DATED-NORMAL".into(),
                    base_date,
                    discount_curve_id: "USD-OIS".into(),
                    forward_id: None,
                    currency: Currency::USD,
                    vol_convention: SwaptionVolConvention::Normal,
                    sabr_beta: 0.0,
                    target_expiries: vec![0.4931506849315068, 0.9863013698630136],
                    target_tenors: vec![f64::from(tenor_years)],
                    calendar_id: None,
                    fixed_day_count: Some(fixed_day_count),
                    swap_index: Some("USD-SOFR-OIS".into()),
                    vol_tolerance: Some(1e-6),
                    sabr_extrapolation: SurfaceExtrapolationPolicy::Error,
                }),
            }],
        },
        market_data,
        prior_market,
    };
    let result = engine::calibrate(&envelope).expect("dated normal cube calibration");
    assert!(result.result.report.success, "{:?}", result.result.report);
    assert!(result.result.step_reports["normal"].max_residual < 1e-6);
    MarketContext::try_from(result.result.final_market).expect("restore calibrated market")
}

#[test]
fn swaption_cube_expiry_clock_is_independent_of_fixed_leg_day_count() {
    for fixed_day_count in [DayCount::Act360, DayCount::Thirty360] {
        let context = calibrate_flat_normal_cube(fixed_day_count, 5);
        let cube = context.get_vol_cube("DATED-NORMAL").expect("normal cube");
        for (expiry, quoted) in [(0.4931506849315068, 0.005), (0.9863013698630136, 0.02)] {
            let volatility = finstack_quant_models::volatility::get_cube_vol(
                &cube,
                expiry,
                5.0,
                0.05,
                finstack_quant_core::market_data::surfaces::VolQuoteType::Normal,
            )
            .expect("lookup on the swaption pricer's ACT/365F clock");
            assert!(
                (volatility - quoted).abs() < 1e-6,
                "{fixed_day_count:?} fixed leg changed the option clock: {volatility} vs {quoted}"
            );
        }
    }
}

#[test]
fn swaption_cube_forward_honors_single_curve_floating_payment_lag() {
    use finstack_quant_valuations_core::instruments::{Instrument, PayReceive, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_rates::irs::{ConventionSwapParams, InterestRateSwap};

    let context = calibrate_flat_normal_cube(DayCount::Act360, 1);
    let cube = context.get_vol_cube("DATED-NORMAL").expect("normal cube");
    let as_of = Date::from_calendar_date(2025, Month::January, 3).expect("base date");
    let swap = InterestRateSwap::from_conventions(ConventionSwapParams {
        id: "CUBE-UNDERLYING".into(),
        notional: Money::from((1_000_000_i64, Currency::USD)),
        side: PayReceive::Pay,
        fixed_rate: 0.05,
        start_date: Date::from_calendar_date(2025, Month::July, 7).expect("swap start"),
        maturity: Date::from_calendar_date(2026, Month::July, 7).expect("swap end"),
        index_id: "USD-SOFR-OIS".into(),
        discount_curve_id: "USD-OIS".into(),
        forward_curve_id: "USD-OIS".into(),
    })
    .expect("underlying OIS");
    assert_eq!(swap.float_leg.payment_lag_days, 2);
    let par = swap
        .price_with_metrics(
            &context,
            as_of,
            &[MetricId::ParRate],
            PricingOptions::default(),
        )
        .expect("underlying OIS par rate")
        .get_measures()["par_rate"];
    // Jul 2 expiry settles Jul 7 after Independence Day. One ACT/360
    // coupon accrues 365 days and both legs pay two business days later.
    // The discount cancels, giving (exp(.05)-1)*360/365.
    let expected = 0.050568752590051114;
    assert!((par - expected).abs() < 1e-12, "{par}");
    assert!(
        (cube.forwards()[0] - expected).abs() < 1e-12,
        "{:?}",
        cube.forwards()
    );
}
