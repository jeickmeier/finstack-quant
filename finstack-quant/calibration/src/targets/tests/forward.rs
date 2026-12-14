use super::*;
use crate::ResidualWeightingScheme;
use crate::build::prepared::PreparedQuote;
use crate::constants::WEIGHT_MIN_FLOOR;
use crate::quotes::MarketQuote;
use crate::quotes::RateQuote;
use crate::quotes::{Pillar, QuoteId};
use crate::solver::traits::GlobalSolveTarget;
use crate::targets::setup::quote_annuity_proxy;
use crate::validation::RateBounds;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::BusinessDayConvention;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::{
    RateCalibrationMethod, RateCalibrationPillar, RateCalibrationQuote,
};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::Attributes;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::market::conventions::ids::IrFutureContractId;
use finstack_quant_valuations_core::pricer::InstrumentType;
use std::any::Any;
use std::sync::Arc;
use time::Month;

#[derive(Clone)]
struct DummyInstrument;

finstack_quant_valuations_core::impl_empty_cashflow_provider!(
    DummyInstrument,
    finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
);

impl Instrument for DummyInstrument {
    fn includes_valuation_date_cashflows(&self) -> bool {
        true
    }
    /// Test mock: reads no market data.
    fn market_dependencies(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_valuations_core::instruments::MarketDependencies>
    {
        Ok(finstack_quant_valuations_core::instruments::MarketDependencies::new())
    }

    fn id(&self) -> &str {
        "dummy"
    }

    fn key(&self) -> InstrumentType {
        InstrumentType::Deposit
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn base_value(
        &self,
        _market: &MarketContext,
        _as_of: Date,
    ) -> finstack_quant_core::Result<Money> {
        Ok(Money::from((0_i64, Currency::USD)))
    }

    fn attributes(&self) -> &Attributes {
        static ATTRS: std::sync::OnceLock<Attributes> = std::sync::OnceLock::new();
        ATTRS.get_or_init(Attributes::default)
    }

    fn attributes_mut(&mut self) -> &mut Attributes {
        unreachable!("dummy instrument should not mutate attributes")
    }

    fn clone_box(&self) -> Box<dyn Instrument> {
        Box::new(self.clone())
    }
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
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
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
    let quotes = [(0.25, 0.05), (1.0, 0.20)]
        .into_iter()
        .map(|(pillar_time, quote_rate)| {
            let start_date = base_date + time::Duration::days((pillar_time * 360.0) as i64);
            let maturity = start_date + time::Duration::days(90);
            PreparedQuote::new(
                Arc::new(RateQuote::Deposit {
                    id: QuoteId::new(format!("DEP-{pillar_time}")),
                    index: finstack_quant_core::types::IndexId::new("USD-SOFR-3M"),
                    pillar: crate::quotes::Pillar::Date(maturity),
                    rate: quote_rate,
                }),
                Arc::new(Deposit {
                    id: InstrumentId::new(format!("DEP-{pillar_time}")),
                    fixed_rate: Some(
                        rust_decimal::Decimal::try_from(quote_rate).expect("valid deposit rate"),
                    ),
                    discount_curve_id: CurveId::new("USD-OIS"),
                    instrument_pricing_overrides: Default::default(),
                    metric_pricing_overrides: Default::default(),
                    scenario_pricing_overrides: Default::default(),
                    attributes: Default::default(),
                    business_day_convention: BusinessDayConvention::Following,
                    calendar_id: None,
                    start_date,
                    maturity,
                    notional: Money::from((1_i64, Currency::USD)),
                    day_count: DayCount::Act360,
                }),
                maturity,
                pillar_time,
            )
        })
        .collect::<Vec<_>>();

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
    let expected: Vec<f64> = quotes
        .iter()
        .map(|quote| {
            let time = quote.pillar_time.max(1e-6);
            let annuity = quote_annuity_proxy(quote, time);
            let weight = (1.0 / (annuity * annuity)) * time;
            if weight.is_finite() {
                weight.max(WEIGHT_MIN_FLOOR)
            } else {
                WEIGHT_MIN_FLOOR
            }
        })
        .collect();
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
    for period in curve.knots().windows(2) {
        let rate = (curve.df(period[0]).expect("start df").ln()
            - curve.df(period[1]).expect("end df").ln())
            / (period[1] - period[0]);
        assert!(
            rate <= 0.10 + 1e-12,
            "fitted segment continuous forward exceeds upper bound: {rate}"
        );
    }
    assert!(
        !report.success,
        "an unreachable 20% quote under a 10% bound must not report success"
    );
}

#[test]
fn multiple_forward_deposits_use_distinct_end_parameters_and_df_residuals() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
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
    let quotes = [(90_i64, 0.04), (180_i64, 0.05)]
        .into_iter()
        .map(|(days, rate)| {
            let maturity = base_date + time::Duration::days(days);
            PreparedQuote::new(
                Arc::new(RateQuote::Deposit {
                    id: QuoteId::new(format!("DEP-{days}D")),
                    index: finstack_quant_core::types::IndexId::new("USD-SOFR-3M"),
                    pillar: crate::quotes::Pillar::Date(maturity),
                    rate,
                }),
                Arc::new(Deposit {
                    id: InstrumentId::new(format!("DEP-{days}D")),
                    fixed_rate: Some(
                        rust_decimal::Decimal::try_from(rate).expect("valid deposit rate"),
                    ),
                    discount_curve_id: CurveId::new("USD-OIS"),
                    instrument_pricing_overrides: Default::default(),
                    metric_pricing_overrides: Default::default(),
                    scenario_pricing_overrides: Default::default(),
                    attributes: Default::default(),
                    business_day_convention: BusinessDayConvention::Following,
                    calendar_id: None,
                    start_date: base_date,
                    maturity,
                    notional: Money::from((1_i64, Currency::USD)),
                    day_count: DayCount::Act360,
                }),
                maturity,
                days as f64 / 360.0,
            )
        })
        .collect::<Vec<_>>();

    let TimeGridAndGuesses { times, .. } =
        GlobalSolveTarget::build_time_grid_and_guesses(&target, &quotes)
            .expect("deposit parameter grid");
    assert_eq!(times, vec![0.25, 0.5]);

    let (curve, report) = global::optimize(&target, &quotes, &config, 1e-8, false)
        .expect("multi-deposit global solve");
    assert!(report.success, "{}", report.convergence_reason);
    assert!((curve.rate_between(0.0, 0.25, 0.25).expect("3M rate") - 0.04).abs() < 1e-8);
    assert!((curve.rate_between(0.0, 0.5, 0.5).expect("6M rate") - 0.05).abs() < 1e-8);
}

/// Regression: with a curve time axis (Act/365F) that differs from the
/// deposit index day count (Act/360 for USD-SOFR), the deposit residual
/// must reprice the quote on the *deposit's* accrual basis. The old
/// shortcut set the Act/365F simple rate equal to the Act/360 quote,
/// baking a ~365/360 (≈1.4% relative) day-count basis into the front of
/// the projection curve.
#[test]
fn deposit_residual_uses_index_day_count_for_accrual() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");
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
    let quotes = [(90_i64, 0.04), (180_i64, 0.05)]
        .into_iter()
        .map(|(days, rate)| {
            let maturity = base_date + time::Duration::days(days);
            PreparedQuote::new(
                Arc::new(RateQuote::Deposit {
                    id: QuoteId::new(format!("DEP-{days}D")),
                    index: finstack_quant_core::types::IndexId::new("USD-SOFR-3M"),
                    pillar: crate::quotes::Pillar::Date(maturity),
                    rate,
                }),
                Arc::new(Deposit {
                    id: InstrumentId::new(format!("DEP-{days}D")),
                    fixed_rate: Some(
                        rust_decimal::Decimal::try_from(rate).expect("valid deposit rate"),
                    ),
                    discount_curve_id: CurveId::new("USD-OIS"),
                    instrument_pricing_overrides: Default::default(),
                    metric_pricing_overrides: Default::default(),
                    scenario_pricing_overrides: Default::default(),
                    attributes: Default::default(),
                    business_day_convention: BusinessDayConvention::Following,
                    calendar_id: None,
                    start_date: base_date,
                    maturity,
                    notional: Money::from((1_i64, Currency::USD)),
                    day_count: DayCount::Act360,
                }),
                maturity,
                // Pillar time on the curve's Act/365F axis.
                days as f64 / 365.0,
            )
        })
        .collect::<Vec<_>>();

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
    for (days, quote_rate) in [(90_f64, 0.04), (180_f64, 0.05)] {
        let t_end = days / 365.0;
        let growth = curve
            .rate_between(0.0, t_end, t_end)
            .expect("implied forward")
            * t_end;
        // Repricing on the deposit's own Act/360 accrual must recover the quote.
        let act360_rate = growth / (days / 360.0);
        assert!(
            (act360_rate - quote_rate).abs() < 1e-8,
            "{days}d deposit reprices to {act360_rate}, expected {quote_rate}"
        );
        // The curve-axis (Act/365F) simple rate is therefore the quote scaled
        // by 365/360 — NOT the raw quote (the old, wrong behaviour).
        let curve_axis_rate = curve
            .rate_between(0.0, t_end, t_end)
            .expect("curve-axis rate");
        assert!(
            (curve_axis_rate - quote_rate * 365.0 / 360.0).abs() < 1e-6,
            "{days}d curve-axis rate {curve_axis_rate} should carry the 365/360 rescale"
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
            (0.25, (-0.04_f64 * 0.25).exp()),
            (2.0, (-0.04_f64 * 2.0).exp()),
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
    let base_date = Date::from_calendar_date(2025, Month::January, 1).expect("valid date");

    let quote = PreparedQuote::new(
        Arc::new(RateQuote::Futures {
            id: QuoteId::new("SR3"),
            contract: IrFutureContractId::new("CME:SR3"),
            expiry: base_date,
            price: 98.50,
            convexity_adjustment: 0.0010,
        }),
        Arc::new(DummyInstrument),
        base_date,
        1.0,
    );

    let guess = quote.quote.implied_rate();
    assert!((guess - 0.014).abs() < 1e-12, "expected 1.40%, got {guess}");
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
        let growth = curve.df_on_date(start).expect("start DF")
            / curve.df_on_date(end).expect("end DF")
            - 1.0;
        let index_rate = growth / ((end - start).whole_days() as f64 / 360.0);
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
    let days_to_pillar = (end - act365f.base_date()).whole_days() as f64;
    assert!((grid_365[1] - days_to_pillar / 365.0).abs() < 1e-12);
    assert!((grid_360[1] - days_to_pillar / 360.0).abs() < 1e-12);
}

#[test]
fn futures_recover_contractual_rate_across_curve_clocks() {
    let base_date = Date::from_calendar_date(2025, Month::January, 2).expect("date");
    let expiry = Date::from_calendar_date(2025, Month::June, 30).expect("expiry");
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (2.0, (-0.03_f64 * 2.0).exp())])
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
            let (_, start, end) = future.resolve_dates().expect("reference dates");
            let accrual = future
                .day_count
                .year_fraction(start, end, DayCountContext::default())
                .expect("contractual accrual");
            let index_rate = if contract == "CME:ED" {
                // Term futures are quoted from full-period projection growth.
                (curve.df_on_date(start).expect("start DF")
                    / curve.df_on_date(end).expect("end DF")
                    - 1.0)
                    / accrual
            } else {
                future
                    .model_settlement_rate(
                        &MarketContext::new()
                            .insert(curve.clone())
                            .expect("insert market curve"),
                        base_date,
                    )
                    .expect("arithmetic-average settlement rate")
            };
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
