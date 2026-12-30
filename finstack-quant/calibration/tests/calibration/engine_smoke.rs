//! Smoke tests for Calibration canonical -- exercises the canonical engine on simple USD setups.
//!
//! Not a parity test against external references. The pricing goldens in
//! `goldens/` calibrate their envelope markets.

use crate::cal_utils;
use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::market_datum::MarketDatum;
use finstack_quant_calibration::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationStep, DiscountCurveParams, ForwardCurveParams,
    StepParams,
};
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::RateQuote;
use finstack_quant_calibration::quotes::{Pillar, QuoteId};
use finstack_quant_calibration::{CalibrationConfig, CalibrationMethod};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::OvernightProjection;
use finstack_quant_core::math::interp::ExtrapolationPolicy;
use finstack_quant_core::types::IndexId;
use time::Month;

#[test]
fn test_v2_simple_usd_calibration() {
    let base_date = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let currency = Currency::USD;

    // 1. Create Quotes
    let mut quotes = Vec::new();

    // Deposit (Discount) - market standard: tenor-based from spot, not an absolute T+1 date.
    quotes.push(MarketQuote::Rates(RateQuote::Deposit {
        id: QuoteId::new("DEP-1M"),
        index: IndexId::new("USD-Deposit"),
        pillar: Pillar::Tenor(Tenor::parse("1M").unwrap()),
        rate: 0.05,
    }));

    // OIS Swaps (Discount) - market standard: use >= 1Y for OIS par swaps.
    let tenors = vec![("1Y", 0.0525), ("2Y", 0.0535), ("5Y", 0.0540)];
    for (tenor, rate) in tenors {
        quotes.push(MarketQuote::Rates(RateQuote::Swap {
            id: QuoteId::new(format!("SWAP-{tenor}")),
            index: IndexId::new("USD-OIS"),
            pillar: Pillar::Tenor(Tenor::parse(tenor).unwrap()),
            rate,
            spread_decimal: None,
        }));
    }

    // Forward Quotes (3M FRAs) - ensure start/end are strictly after base_date.
    let april = time::macros::date!(2025 - 04 - 02);
    let july = time::macros::date!(2025 - 07 - 02);
    let october = time::macros::date!(2025 - 10 - 02);
    let fwd_quotes = vec![
        MarketQuote::Rates(RateQuote::Fra {
            id: QuoteId::new("FRA-1"), // Simplified ID
            index: IndexId::new("USD-LIBOR-3M"),
            start: Pillar::Date(april),
            end: Pillar::Date(july),
            rate: 0.0530,
        }),
        MarketQuote::Rates(RateQuote::Fra {
            id: QuoteId::new("FRA-2"),
            index: IndexId::new("USD-LIBOR-3M"),
            start: Pillar::Date(july),
            end: Pillar::Date(october),
            rate: 0.0540,
        }),
    ];

    let mut market_data: Vec<MarketDatum> = Vec::new();
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("usd_ois".to_string(), cal_utils::quote_set_ids(&quotes));
    quote_sets.insert("usd_3m".to_string(), cal_utils::quote_set_ids(&fwd_quotes));
    cal_utils::extend_market_data(&mut market_data, &quotes);
    cal_utils::extend_market_data(&mut market_data, &fwd_quotes);

    // 2. Build Plan
    let plan = CalibrationPlan {
        id: "test_plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: CalibrationConfig {
            use_parallel: true,
            ..Default::default()
        },
        steps: vec![
            CalibrationStep {
                id: "step_1".to_string(),
                quote_set: "usd_ois".to_string(),
                params: StepParams::Discount(DiscountCurveParams {
                    curve_id: "USD-OIS".into(),
                    currency,
                    base_date,
                    method: CalibrationMethod::Bootstrap,
                    interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
                    extrapolation: ExtrapolationPolicy::Extend,
                    overnight_projection: Some(OvernightProjection {
                        index_id: "USD-OIS".into(),
                        projection_curve_id: "USD-OIS".into(),
                    }),
                    pricing_forward_id: None,
                    conventions: Default::default(),
                }),
            },
            CalibrationStep {
                id: "step_2".to_string(),
                quote_set: "usd_3m".to_string(),
                params: StepParams::Forward(ForwardCurveParams {
                    curve_id: "USD-3M".into(),
                    currency,
                    base_date,
                    index_tenor: Some(finstack_quant_core::dates::Tenor::quarterly()),
                    discount_curve_id: "USD-OIS".into(),
                    interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
                    extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                    conventions: Default::default(),
                }),
            },
        ],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: Vec::new(),
    };

    // 3. Execute the global solve twice to verify deterministic output.
    let result = engine::calibrate(&envelope).expect("Calibration failed");
    let repeated = engine::calibrate(&envelope).expect("Repeated calibration failed");

    // Forward rate checks might need adjustment if rate changes due to different date
    // But since market data is synthetic/flat-ish, it should be robust.

    // 4. Verify
    assert!(result.result.report.success);
    let forward_report = result
        .result
        .step_reports
        .get("step_2")
        .expect("forward step report");
    assert_eq!(
        forward_report.solver_method,
        Some(finstack_quant_calibration::SolverMethod::GlobalFitLmWeightedLsq)
    );
    assert_eq!(
        forward_report.residual_units,
        Some(finstack_quant_calibration::ResidualUnits::PvPerUnitNotional)
    );
    let discount_report = result
        .result
        .step_reports
        .get("step_1")
        .expect("discount step report");
    assert!(discount_report.solver_method.is_some());
    assert_eq!(
        discount_report.residual_units,
        Some(finstack_quant_calibration::ResidualUnits::PvPerUnitNotional)
    );
    assert_eq!(
        result.result.report.solver_method,
        Some(finstack_quant_calibration::SolverMethod::PlanExecution)
    );
    assert_eq!(
        result.result.report.residual_units,
        Some(finstack_quant_calibration::ResidualUnits::AbsoluteResidualOverStepTolerance)
    );

    let context =
        MarketContext::try_from(result.result.final_market).expect("Failed to restore context");
    let repeated_context = MarketContext::try_from(repeated.result.final_market)
        .expect("Failed to restore repeated context");

    // Check Discount Curve
    let discount = context
        .get_discount("USD-OIS")
        .expect("Discount curve missing");
    // Spot Jan 6, par OIS with one ACT/360 annual coupon at 5.25%.
    use finstack_quant_core::market_data::traits::Discounting;
    let df_1y = discount
        .df_between_dates(
            time::macros::date!(2025 - 01 - 06),
            time::macros::date!(2026 - 01 - 06),
        )
        .expect("1y OIS");
    assert!((df_1y - 0.9494609830877262).abs() < 1e-8);

    // Check Forward Curve
    let forward = context
        .get_forward("USD-3M")
        .expect("Forward curve missing");
    let repeated_forward = repeated_context
        .get_forward("USD-3M")
        .expect("Repeated forward curve missing");
    assert_eq!(forward.knots(), repeated_forward.knots());
    assert_eq!(forward.factors(), repeated_forward.factors());
    let first_fra_rate = forward
        .rate_between_dates(april, july, 0.25277777777777777)
        .expect("first FRA projection");
    assert!(
        (first_fra_rate - 0.0530).abs() < cal_utils::FWD_RATE_ABS_TOL,
        "Contractual forward should match first FRA"
    );
}

/// Plan of `n` independent discount curves `USD-FAIL-{i}`, each fed a quote set
/// whose deposit rate is `rate`, so all steps land in one parallel batch.
fn independent_failing_discount_envelope(
    n: usize,
    rate: f64,
    use_parallel: bool,
) -> CalibrationEnvelope {
    let base_date = Date::from_calendar_date(2025, Month::January, 2).unwrap();
    let mut market_data: Vec<MarketDatum> = Vec::new();
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    let mut steps = Vec::new();
    for i in 0..n {
        let quotes = vec![
            MarketQuote::Rates(RateQuote::Deposit {
                id: QuoteId::new(format!("DEP-{i}")),
                index: IndexId::new("USD-Deposit"),
                pillar: Pillar::Tenor(Tenor::parse("1M").unwrap()),
                rate,
            }),
            MarketQuote::Rates(RateQuote::Swap {
                id: QuoteId::new(format!("SWAP-{i}")),
                index: IndexId::new("USD-OIS"),
                pillar: Pillar::Tenor(Tenor::parse("1Y").unwrap()),
                rate,
                spread_decimal: None,
            }),
        ];
        quote_sets.insert(format!("set_{i}"), cal_utils::quote_set_ids(&quotes));
        cal_utils::extend_market_data(&mut market_data, &quotes);
        steps.push(CalibrationStep {
            id: format!("step_{i}"),
            quote_set: format!("set_{i}"),
            params: StepParams::Discount(DiscountCurveParams {
                curve_id: format!("USD-FAIL-{i}").into(),
                currency: Currency::USD,
                base_date,
                method: CalibrationMethod::Bootstrap,
                interpolation: finstack_quant_core::math::interp::InterpStyle::Linear,
                extrapolation: ExtrapolationPolicy::Extend,
                overnight_projection: Some(OvernightProjection {
                    index_id: "USD-OIS".into(),
                    projection_curve_id: format!("USD-FAIL-{i}").into(),
                }),
                pricing_forward_id: None,
                conventions: Default::default(),
            }),
        });
    }
    CalibrationEnvelope {
        schema_url: None,
        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan: CalibrationPlan {
            id: "failing_batch".to_string(),
            description: None,
            quote_sets: quote_sets.into_iter().collect(),
            settings: CalibrationConfig {
                use_parallel,
                ..Default::default()
            },
            steps,
        },
        market_data,
        prior_market: Vec::new(),
    }
}

#[test]
fn parallel_batch_with_several_failing_steps_reports_the_first_step() {
    // Eight independent discount steps form one parallel batch and every one
    // fails to bootstrap. The parallel run must name the same (first) step as
    // the sequential run, on every run.
    let serial = engine::calibrate(&independent_failing_discount_envelope(8, 25.0, false))
        .expect_err("every step fails")
        .to_string();
    assert!(
        serial.contains("DEP-0"),
        "sequential run stops at step_0: {serial}"
    );
    let parallel_envelope = independent_failing_discount_envelope(8, 25.0, true);
    for _ in 0..20 {
        let error = engine::calibrate(&parallel_envelope)
            .expect_err("every step fails")
            .to_string();
        assert_eq!(error, serial);
    }
}
