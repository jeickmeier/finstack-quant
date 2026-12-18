use super::*;
use crate::ResidualWeightingScheme;
use crate::build::prepared::PreparedQuote;
use crate::quotes::MarketQuote;
use crate::quotes::RateQuote;
use crate::quotes::{Pillar, QuoteId};
use crate::solver::traits::GlobalSolveTarget;
use crate::validation::RateBounds;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::{
    RateCalibrationMethod, RateCalibrationPillar, RateCalibrationQuote,
};
use finstack_quant_valuations_core::market::conventions::ids::IrFutureContractId;
use time::Month;

use time::macros::date;

fn deposits(base_date: Date, clock: DayCount, rates: [f64; 2]) -> Vec<PreparedQuote<RateQuote>> {
    let quotes = [
        ("DEP-90D", date!(2025 - 04 - 02), rates[0]),
        ("DEP-180D", date!(2025 - 07 - 01), rates[1]),
    ]
    .map(|(id, end, rate)| {
        MarketQuote::Rates(RateQuote::Deposit {
            id: QuoteId::new(id),
            index: "USD-SOFR-3M".into(),
            pillar: Pillar::Date(end),
            rate,
        })
    });
    prepare_rate_calibration_quotes(
        &quotes,
        base_date,
        discount_and_forward_curve_ids("USD-OIS", "USD-FWD"),
        Some(clock),
        1.,
        None,
    )
    .expect("prepare deposits")
    .quotes
}

/// Forward steps are always global solves; a `method` key is rejected.
#[test]
fn forward_params_reject_a_method_key() {
    let err = serde_json::from_value::<ForwardCurveParams>(serde_json::json!({
        "curve_id": "USD-SOFR-3M",
        "currency": "USD",
        "base_date": "2025-01-15",
        "index_tenor": {"count": 3, "unit": "months"},
        "discount_curve_id": "USD-OIS",
        "method": "bootstrap",
    }))
    .expect_err("method is not a forward step field");
    assert!(err.to_string().contains("method"), "{err}");
}

#[test]
fn global_forward_target_uses_configured_bounds_and_weights() {
    let base_date = date!(2025 - 01 - 02);
    let mut config = CalibrationConfig::default()
        .with_rate_bounds(RateBounds::new(-0.01, 0.10).expect("valid explicit rate bounds"));
    config.forward_curve.weighting_scheme = ResidualWeightingScheme::LinearTime;
    let target = ForwardCurveTarget::new(
        ForwardCurveTargetParams {
            base_date,
            currency: Currency::USD,
            fwd_curve_id: CurveId::new("fwd"),
            index_tenor: Some(Tenor::quarterly()),
            extrapolation: ExtrapolationPolicy::Extend,
            solve_interp: InterpStyle::Linear,
            config,
            time_day_count: DayCount::Act360,
            residual_notional: 1.0,
        },
        MarketContext::new(),
    );
    let quotes = deposits(base_date, DayCount::Act360, [0.05, 0.20]);
    let _ = GlobalSolveTarget::build_time_grid_and_guesses(&target, &quotes)
        .expect("build forward global grid");
    assert_eq!(
        GlobalSolveTarget::lower_bounds(&target),
        Some(vec![-0.01, -0.01])
    );
    assert_eq!(
        GlobalSolveTarget::upper_bounds(&target),
        Some(vec![0.10, 0.10])
    );

    let mut weights = vec![0.0; quotes.len()];
    GlobalSolveTarget::residual_weights(&target, &quotes, &mut weights)
        .expect("configured residual weights");
    // Linear time times inverse squared continuous annuity, 90/360 and 180/360.
    let expected = [4.050261068113545, 2.2085008052315933];
    assert_eq!(weights.len(), expected.len());
    for (got, want) in weights.iter().zip(expected.iter()) {
        assert!(
            (got - want).abs() < 1e-12,
            "PV01-inverse LinearTime weight {got} != {want}"
        );
    }

    let (curve, report) = global::optimize(
        &target,
        &quotes,
        &target.params.config,
        target.params.config.forward_curve.validation_tolerance,
        false,
    )
    .expect("bounded global solve should return its best curve");
    // Continuous forwards capped at 10% imply these minimum factors.
    for (t, floor) in [(0.25, 0.9753099120283326), (0.5, 0.951229424500714)] {
        assert!(curve.df(t).expect("factor") >= floor - 1e-12);
    }
    assert!(
        !report.success,
        "an unreachable 20% quote under a 10% bound must not report success"
    );
}

#[test]
fn multiple_forward_deposits_use_distinct_end_parameters_and_df_residuals() {
    let base_date = date!(2025 - 01 - 02);
    let config = CalibrationConfig {
        ..CalibrationConfig::default()
    };
    let target = ForwardCurveTarget::new(
        ForwardCurveTargetParams {
            base_date,
            currency: Currency::USD,
            fwd_curve_id: CurveId::new("USD-FWD"),
            index_tenor: Some(Tenor::quarterly()),
            extrapolation: ExtrapolationPolicy::Extend,
            solve_interp: InterpStyle::Linear,
            config: config.clone(),
            time_day_count: DayCount::Act360,
            residual_notional: 1.0,
        },
        MarketContext::new(),
    );
    let quotes = deposits(base_date, DayCount::Act360, [0.04, 0.05]);
    let TimeGridAndGuesses { times, .. } =
        GlobalSolveTarget::build_time_grid_and_guesses(&target, &quotes)
            .expect("deposit parameter grid");
    assert_eq!(times, vec![0.25, 0.5]);

    let (curve, report) = global::optimize(&target, &quotes, &config, 1e-8, false)
        .expect("multi-deposit global solve");
    assert!(report.success, "{}", report.convergence_reason);
    // USNY Jan 6 spot. ACT/360 accruals cover 86 and 176 calendar days.
    for (end, accrual, rate) in [
        (date!(2025 - 04 - 02), 0.2388888888888889, 0.04),
        (date!(2025 - 07 - 01), 0.4888888888888889, 0.05),
    ] {
        assert!(
            (curve
                .rate_between_dates(date!(2025 - 01 - 06), end, accrual)
                .expect("rate")
                - rate)
                .abs()
                < 1e-8
        );
    }
}

/// Regression: with a curve time axis (Act/365F) that differs from the
/// deposit index day count (Act/360 for USD-SOFR), the deposit residual
/// must reprice the quote on the *deposit's* accrual basis. The old
/// shortcut set the Act/365F simple rate equal to the Act/360 quote,
/// baking a ~365/360 (≈1.4% relative) day-count basis into the front of
/// the projection curve.
#[test]
fn deposit_residual_uses_index_day_count_for_accrual() {
    let base_date = date!(2025 - 01 - 02);
    let config = CalibrationConfig {
        ..CalibrationConfig::default()
    };
    let target = ForwardCurveTarget::new(
        ForwardCurveTargetParams {
            base_date,
            currency: Currency::USD,
            fwd_curve_id: CurveId::new("USD-FWD"),
            index_tenor: Some(Tenor::quarterly()),
            extrapolation: ExtrapolationPolicy::Extend,
            solve_interp: InterpStyle::Linear,
            config: config.clone(),
            // Curve time axis deliberately different from the Act/360 index day_count.
            time_day_count: DayCount::Act365F,
            residual_notional: 1.0,
        },
        MarketContext::new(),
    );
    let quotes = deposits(base_date, DayCount::Act365F, [0.04, 0.05]);
    let (curve, report) = global::optimize(&target, &quotes, &config, 1e-8, false)
        .expect("mixed day-count deposit global solve");
    assert!(report.success, "{}", report.convergence_reason);

    let observations = target
        .projected_benchmark_rates(&curve, &quotes)
        .expect("actual index forwards");
    let mut target = target;
    target.params.config.validation.max_forward_rate = 0.0501;
    target
        .validate_benchmark_rates(&observations)
        .expect("5% contractual ACT/360 passes even though ACT/365F exceeds 5.01%");
    target.params.config.validation.max_forward_rate = 0.0499;
    assert!(
        target
            .validate_benchmark_rates(&observations)
            .expect_err("5% exceeds cap")
            .to_string()
            .contains("DEP-180D")
    );
    assert_eq!(observations.len(), 2);
    for ((_, start, rate), (end, axis, expected, axis_rate)) in observations.iter().zip([
        (
            date!(2025 - 04 - 02),
            0.2356164383561644,
            0.04,
            0.04055555555555555,
        ),
        (
            date!(2025 - 07 - 01),
            0.4821917808219178,
            0.05,
            0.050694444444444445,
        ),
    ]) {
        assert_eq!(*start, date!(2025 - 01 - 06));
        assert!((*rate - expected).abs() < 1e-8);
        assert!(
            (curve
                .rate_between_dates(*start, end, axis)
                .expect("axis rate")
                - axis_rate)
                .abs()
                < 1e-8
        );
    }
}

#[test]
fn par_deposit_and_par_swap_share_pv_per_notional_residuals() {
    let base_date = Date::from_calendar_date(2025, Month::January, 2).expect("valid date");
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.25, 0.9900498337491681),
            (2.0, 0.9231163463866358),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let quotes = [
        MarketQuote::Rates(RateQuote::Deposit {
            id: QuoteId::new("DEP-3M"),
            index: finstack_quant_core::types::IndexId::new("USD-SOFR-3M"),
            pillar: Pillar::Tenor("3M".parse().expect("valid tenor")),
            rate: 0.04,
        }),
        MarketQuote::Rates(RateQuote::Swap {
            id: QuoteId::new("SWAP-2Y"),
            index: finstack_quant_core::types::IndexId::new("USD-SOFR-3M"),
            pillar: Pillar::Tenor("2Y".parse().expect("valid tenor")),
            rate: 0.04,
            spread_decimal: None,
        }),
    ];
    let params = ForwardCurveParams {
        curve_id: CurveId::new("USD-FWD"),
        currency: Currency::USD,
        base_date,
        index_tenor: Some(Tenor::quarterly()),
        discount_curve_id: CurveId::new("USD-OIS"),
        interpolation: InterpStyle::Linear,
        extrapolation: ExtrapolationPolicy::Extend,
        conventions: crate::RatesStepConventions {
            curve_day_count: Some(DayCount::Act365F),
            ois_compounding: None,
        },
    };

    let (_market, report) = ForwardCurveTarget::solve(
        &params,
        &quotes,
        &MarketContext::new()
            .insert(discount)
            .expect("insert market curve"),
        &CalibrationConfig::default(),
    )
    .expect("forward calibration");
    assert!(report.success, "{}", report.convergence_reason);
    assert_eq!(
        report.residuals.len(),
        2,
        "deposit and swap must both contribute residuals"
    );
    for (key, residual) in &report.residuals {
        assert!(
            residual.abs() <= 1e-8,
            "{key} residual {residual} is not PV-per-notional (~1e-8); \
             mixed rate vs annuity units would leave one quote at Δr and the other at A·Δr"
        );
    }
}

#[test]
fn futures_initial_guess_subtracts_convexity_adjustment() {
    let base_date = date!(2025 - 01 - 10);
    let quotes = prepare_rate_calibration_quotes(
        &[MarketQuote::Rates(RateQuote::Futures {
            id: QuoteId::new("SR3"),
            contract: IrFutureContractId::new("CME:SR3"),
            expiry: date!(2025 - 12 - 16),
            price: 98.50,
            convexity_adjustment: 0.0010,
        })],
        base_date,
        discount_and_forward_curve_ids("USD-OIS", "USD-FWD"),
        Some(DayCount::Act365F),
        1.,
        None,
    )
    .expect("SR3");
    let target = ForwardCurveTarget::new(
        ForwardCurveTargetParams {
            base_date,
            currency: Currency::USD,
            fwd_curve_id: "USD-FWD".into(),
            index_tenor: None,
            extrapolation: ExtrapolationPolicy::Extend,
            solve_interp: InterpStyle::Linear,
            config: CalibrationConfig::default(),
            time_day_count: DayCount::Act365F,
            residual_notional: 1.,
        },
        MarketContext::new(),
    );
    let grid = target
        .build_time_grid_and_guesses(&quotes.quotes)
        .expect("SR3 grid");
    assert_eq!(quotes.quotes[0].pillar_date, date!(2025 - 12 - 17));
    assert_eq!(grid.times, [0.9342465753424658]);
    assert_eq!(grid.initials.len(), 1);
    assert!((grid.initials[0] - 0.014).abs() < 1e-12);
}

#[test]
fn explicit_curve_day_count_controls_forward_curve_and_quote_times() {
    fn calibrate(day_count: DayCount) -> ForwardCurve {
        let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(base_date)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, 0.96)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let quote = MarketQuote::Rates(RateQuote::Fra {
            id: QuoteId::new("FRA-3X6"),
            index: finstack_quant_core::types::IndexId::new("USD-SOFR-3M"),
            start: crate::quotes::Pillar::Date(time::macros::date!(2025 - 04 - 01)),
            end: crate::quotes::Pillar::Date(time::macros::date!(2025 - 07 - 01)),
            rate: 0.04,
        });
        let params = ForwardCurveParams {
            curve_id: CurveId::new("USD-FWD"),
            currency: Currency::USD,
            base_date,
            index_tenor: Some(Tenor::quarterly()),
            discount_curve_id: CurveId::new("USD-OIS"),
            interpolation: InterpStyle::Linear,
            extrapolation: ExtrapolationPolicy::Extend,
            conventions: crate::RatesStepConventions {
                curve_day_count: Some(day_count),
                ois_compounding: None,
            },
        };

        let (curve, report) = ForwardCurveTarget::solve(
            &params,
            &[quote],
            &MarketContext::new()
                .insert(discount)
                .expect("insert market curve"),
            &CalibrationConfig::default(),
        )
        .expect("forward calibration");
        assert!(report.success, "{}", report.convergence_reason);
        curve
    }

    let act365f = calibrate(DayCount::Act365F);
    let act360 = calibrate(DayCount::Act360);

    assert_eq!(act365f.day_count(), DayCount::Act365F);
    assert_eq!(act360.day_count(), DayCount::Act360);
    let start = time::macros::date!(2025 - 04 - 01);
    let end = time::macros::date!(2025 - 07 - 01);
    for curve in [&act365f, &act360] {
        let index_rate = curve
            .rate_between_dates(start, end, 0.25277777777777777)
            .expect("ACT/360 projection");
        assert!(
            (index_rate - 0.04).abs() < 1e-8,
            "a curve-clock change must preserve the quoted ACT/360 rate; got {index_rate}"
        );
    }
    let recipe = act365f
        .rate_calibration()
        .expect("forward target must stamp replay recipe");
    assert_eq!(recipe.curve_day_count, DayCount::Act365F);
    assert!(matches!(
        recipe.method,
        RateCalibrationMethod::GlobalSolve {
            use_analytical_jacobian: false
        }
    ));
    assert!(matches!(
        &recipe.role,
        RateCalibrationCurveRole::Projection { discount_curve_id }
            if discount_curve_id.as_str() == "USD-OIS"
    ));

    let grid_365 = act365f.knots();
    let grid_360 = act360.knots();
    assert_eq!(grid_365.len(), 2);
    assert_eq!(grid_360.len(), 2);
    assert!((grid_365[1] - 0.4958904109589041).abs() < 1e-12);
    assert!((grid_360[1] - 0.5027777777777778).abs() < 1e-12);
}

#[test]
fn futures_recover_contractual_rate_across_curve_clocks() {
    let base_date = Date::from_calendar_date(2025, Month::January, 2).expect("date");
    let expiry = Date::from_calendar_date(2025, Month::June, 30).expect("expiry");
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (2.0, 0.9417645335842487)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    for contract in ["CME:ED", "CME:SR1"] {
        let quote = MarketQuote::Rates(RateQuote::Futures {
            id: QuoteId::new(contract),
            contract: IrFutureContractId::new(contract),
            expiry,
            price: 96.0,
            convexity_adjustment: 0.0,
        });
        for curve_day_count in [DayCount::Act360, DayCount::Act365F] {
            let params = ForwardCurveParams {
                curve_id: CurveId::new("USD-FWD"),
                currency: Currency::USD,
                base_date,
                index_tenor: (contract == "CME:ED").then(Tenor::quarterly),
                discount_curve_id: CurveId::new("USD-OIS"),
                interpolation: InterpStyle::Linear,
                extrapolation: ExtrapolationPolicy::Extend,
                conventions: crate::RatesStepConventions {
                    curve_day_count: Some(curve_day_count),
                    ois_compounding: None,
                },
            };
            let (curve, report) = ForwardCurveTarget::solve(
                &params,
                std::slice::from_ref(&quote),
                &MarketContext::new()
                    .insert(discount.clone())
                    .expect("insert market curve"),
                &CalibrationConfig::default(),
            )
            .expect("future calibration");
            assert!(report.success, "{}", report.convergence_reason);
            let prepared = prepare_rate_calibration_quotes(
                std::slice::from_ref(&quote),
                base_date,
                discount_and_forward_curve_ids("USD-OIS", "USD-FWD"),
                Some(curve_day_count),
                1_000_000.0,
                None,
            )
            .expect("prepared future");
            let prepared = &prepared.quotes[0];
            let future = prepared
                .instrument
                .as_any()
                .downcast_ref::<InterestRateFuture>()
                .expect("future instrument");
            let index_rate = future
                .model_settlement_rate(
                    &MarketContext::new()
                        .insert(curve.clone())
                        .expect("projection curve"),
                    base_date,
                )
                .expect("contract settlement");
            assert!(
                (index_rate - 0.04).abs() < 1e-8,
                "{contract} on {curve_day_count:?} quotes {index_rate}, expected ACT/360 4%"
            );
        }
    }
}

#[test]
fn forward_replay_quote_retains_absolute_date_pillar() {
    let date = Date::from_calendar_date(2025, Month::September, 17).expect("valid pillar date");
    let quote = RateQuote::Swap {
        id: QuoteId::new("SWAP-DATE"),
        index: finstack_quant_core::types::IndexId::new("USD-SOFR-3M"),
        pillar: crate::quotes::Pillar::Date(date),
        rate: 0.039,
        spread_decimal: Some(0.00025),
    };

    assert!(matches!(
        RateCalibrationQuote::from(&quote),
        RateCalibrationQuote::Swap {
            pillar: RateCalibrationPillar::Date(value),
            spread_decimal: Some(spread),
            ..
        } if value == date && (spread - 0.00025).abs() < f64::EPSILON
    ));
}
