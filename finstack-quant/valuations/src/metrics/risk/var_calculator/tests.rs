use super::engine::*;
use crate::instruments::Instrument;
use crate::instruments::equity::spot::Equity;
use crate::metrics::risk::{MarketHistory, apply_market_scenario};
use crate::metrics::risk::{MarketScenario, RiskFactorShift, RiskFactorType};
use crate::pricer::PricingDispatch;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxConversionPolicy, FxQuery};
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::metrics::risk::{VarConfig, VarMethod};
use std::sync::Arc;
use time::macros::date;

fn sample_as_of() -> finstack_quant_core::dates::Date {
    date!(2024 - 01 - 01)
}

fn usd_ois_market(as_of: finstack_quant_core::dates::Date) -> Result<MarketContext> {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots(vec![(0.0, 1.0), (5.0, 0.85), (10.0, 0.70)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()?;
    Ok(MarketContext::new()
        .insert(curve)
        .expect("insert market curve"))
}

fn history_from_scenarios(
    as_of: finstack_quant_core::dates::Date,
    window_days: u32,
    scenarios: Vec<MarketScenario>,
) -> MarketHistory {
    MarketHistory::new(as_of, window_days, scenarios)
}

#[test]
fn var_result_round_trips_through_strict_json() -> Result<()> {
    let result = VarResult::from_distribution(vec![-3.0, 1.0, -1.0, 2.0], 0.95)?;
    let json = serde_json::to_string(&result)
        .map_err(|e| finstack_quant_core::Error::Internal(e.to_string()))?;
    let back: VarResult = serde_json::from_str(&json)
        .map_err(|e| finstack_quant_core::Error::Internal(e.to_string()))?;
    assert_eq!(back, result);
    assert!(serde_json::from_str::<VarResult>(&json.replace("\"var\"", "\"vaR\"")).is_err());
    Ok(())
}

#[test]
fn pricing_dispatch_from_model_maps_default_and_explicit_keys() -> Result<()> {
    let registry = || crate::pricer::Family::unregistered().shared_pricers();
    assert!(
        PricingDispatch::from_model("default", registry())?
            .model()
            .is_none()
    );
    assert_eq!(
        PricingDispatch::from_model("discounting", registry())?.model(),
        Some(crate::pricer::ModelKey::Discounting)
    );
    assert!(PricingDispatch::from_model("no_such_model", registry()).is_err());
    Ok(())
}

#[test]
fn several_invalid_scenarios_report_the_first_scenario_in_history_order() {
    let as_of = sample_as_of();
    let market = usd_ois_market(as_of).expect("market");
    let scenarios = (0..64)
        .map(|i| {
            MarketScenario::new(
                as_of,
                vec![RiskFactorShift {
                    factor: RiskFactorType::CreditSpread {
                        curve_id: CurveId::from(format!("CRV-{i:03}")),
                        tenor_years: -1.0,
                    },
                    shift: 0.001,
                }],
            )
        })
        .collect();
    let history = history_from_scenarios(as_of, 64, scenarios);
    for _ in 0..20 {
        let error = aggregate_scenario_pnls_par(&history, &market, as_of, |_| Ok(0.0), None)
            .expect_err("every scenario is invalid")
            .to_string();
        assert!(
            error.contains("'CRV-000'"),
            "expected the first scenario, got {error}"
        );
    }
}

fn position(id: &str, spot_id: &str, currency: Currency) -> Equity {
    Equity::new(id, id, currency, currency.to_string()).with_spot_id(spot_id)
}

#[test]
fn var_result_reports_losses_as_negative() -> Result<()> {
    let pnls: Vec<f64> = (-50..50).map(f64::from).collect();
    let result = VarResult::from_distribution(pnls, 0.99)?;

    let var = result.var.expect("nonempty distribution has VaR");
    let es = result
        .expected_shortfall
        .expect("nonempty distribution has ES");
    assert!(
        var < 0.0,
        "VaR must be negative (losses-negative convention), got {var}",
    );
    assert!(
        es <= var,
        "ES ({es}) must lie at or beyond VaR ({var}) in the loss tail",
    );
    assert!((var - (-49.01)).abs() < 1e-9);
    assert!((es - (-50.0)).abs() < 1e-12);
    Ok(())
}

#[test]
fn taylor_keeps_fx_shocks_to_a_reporting_cross_leg() -> Result<()> {
    use finstack_quant_core::money::fx::FxMatrix;

    let as_of = sample_as_of();
    let matrix = FxMatrix::new(
        Arc::new(finstack_quant_core::money::fx::SimpleFxProvider::new()),
        Some(Currency::USD),
    );
    matrix.set_quotes(&[
        (Currency::EUR, Currency::USD, 1.1),
        (Currency::USD, Currency::JPY, 140.0),
    ])?;
    let cross = FxQuery::new(
        Currency::EUR,
        Currency::JPY,
        as_of,
        FxConversionPolicy::CashflowDate,
    );
    let leg = FxQuery::new(
        Currency::EUR,
        Currency::USD,
        as_of,
        FxConversionPolicy::CashflowDate,
    );
    let base = matrix.rate(cross)?;
    assert!(base.triangulated);
    let bumped = matrix.with_bumped_rate(leg, 0.01)?.rate(cross)?;
    assert!((base.rate - 154.0).abs() < 1e-12);
    assert!((bumped.rate - 155.54).abs() < 1e-12);

    let market = MarketContext::new().insert_fx(matrix);
    let instrument = position("EUR", "EUR-PX", Currency::EUR);
    let scenario = MarketScenario::new(
        as_of,
        vec![RiskFactorShift {
            factor: RiskFactorType::FxSpot {
                base: Currency::EUR,
                quote: Currency::USD,
            },
            shift: 0.01,
        }],
    );
    let relevant = relevant_taylor_scenario(
        &instrument,
        Currency::EUR,
        Currency::JPY,
        &scenario,
        &market,
        as_of,
    )?;
    assert_eq!(relevant.shifts.len(), 1);
    Ok(())
}

#[test]
fn relevant_taylor_scenario_keeps_only_instrument_dependencies() -> Result<()> {
    let as_of = sample_as_of();
    let mut instrument = position("USD", "USD-PX", Currency::USD);
    instrument.discount_curve_id = "USD-OIS".into();
    let scenario = MarketScenario::new(
        as_of,
        vec![
            RiskFactorShift {
                factor: RiskFactorType::DiscountRate {
                    curve_id: "USD-OIS".into(),
                    tenor_years: 1.4,
                    grid_years: vec![1.4],
                },
                shift: 0.0005,
            },
            RiskFactorShift {
                factor: RiskFactorType::DiscountRate {
                    curve_id: "EUR-OIS".into(),
                    tenor_years: 2.3,
                    grid_years: vec![2.3],
                },
                shift: -0.0004,
            },
        ],
    );
    let relevant = relevant_taylor_scenario(
        &instrument,
        Currency::USD,
        Currency::USD,
        &scenario,
        &MarketContext::new(),
        as_of,
    )?;
    assert_eq!(relevant.shifts.len(), 1);
    assert!(matches!(
        &relevant.shifts[0].factor,
        RiskFactorType::DiscountRate { curve_id, .. } if curve_id == "USD-OIS"
    ));
    Ok(())
}

#[test]
fn var_result_preserves_signed_all_gain_distribution() -> Result<()> {
    let pnls: Vec<f64> = (1..=100).map(f64::from).collect();
    let result = VarResult::from_distribution(pnls, 0.95)?;
    let var = result.var.expect("nonempty distribution has VaR");
    let es = result
        .expected_shortfall
        .expect("nonempty distribution has ES");
    assert!((var - 5.95).abs() < 1e-12, "var={var}");
    assert!((es - 3.0).abs() < 1e-12, "es={es}");
    assert!(es <= var);
    Ok(())
}

#[test]
fn test_var_config_creation() {
    let config = VarConfig::var_95();
    assert_eq!(config.confidence_level, 0.95);
    assert_eq!(config.method, VarMethod::FullRevaluation);

    let config = VarConfig::var_99().with_method(VarMethod::TaylorApproximation);
    assert_eq!(config.confidence_level, 0.99);
    assert_eq!(config.method, VarMethod::TaylorApproximation);
}

#[test]
fn mixed_currency_var_requires_explicit_reporting_currency() {
    let as_of = sample_as_of();
    let usd = position("USD-INST", "USD-INST", Currency::USD);
    let eur = position("EUR-INST", "EUR-INST", Currency::EUR);

    let base_market = MarketContext::new()
        .insert_price(
            "USD-INST",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        )
        .insert_price(
            "EUR-INST",
            MarketScalar::price(Money::from((100_i64, Currency::EUR))),
        );

    let scenario = MarketScenario::new(
        as_of,
        vec![
            RiskFactorShift {
                factor: RiskFactorType::EquitySpot {
                    ticker: "USD-INST".to_string(),
                },
                shift: 0.10,
            },
            RiskFactorShift {
                factor: RiskFactorType::EquitySpot {
                    ticker: "EUR-INST".to_string(),
                },
                shift: 0.10,
            },
        ],
    );
    let history = MarketHistory::new(as_of, 1, vec![scenario]);

    let err = calculate_var_with_dispatch(
        &[&usd as &dyn Instrument, &eur as &dyn Instrument],
        &base_market,
        &history,
        as_of,
        &VarConfig::var_95(),
        PricingDispatch::InstrumentDefault,
        None,
    )
    .expect_err(
        "mixed-currency VaR must not aggregate native-currency P&L without a reporting currency",
    );
    assert!(
        err.to_string().contains("reporting currency"),
        "expected reporting currency validation error, got: {err}"
    );
}

#[test]
fn mixed_currency_var_converts_pnl_into_reporting_currency() -> Result<()> {
    let as_of = sample_as_of();
    let usd = position("USD-INST", "USD-INST", Currency::USD);
    let eur = position("EUR-INST", "EUR-INST", Currency::EUR);

    let provider = finstack_quant_core::money::fx::SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 2.0)])
        .expect("valid rate");
    let fx = finstack_quant_core::money::fx::FxMatrix::new(Arc::new(provider), None);

    let base_market = MarketContext::new()
        .insert_price(
            "USD-INST",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        )
        .insert_price(
            "EUR-INST",
            MarketScalar::price(Money::from((100_i64, Currency::EUR))),
        )
        .insert_fx(fx);

    let scenario = MarketScenario::new(
        as_of,
        vec![
            RiskFactorShift {
                factor: RiskFactorType::EquitySpot {
                    ticker: "USD-INST".to_string(),
                },
                shift: 0.10,
            },
            RiskFactorShift {
                factor: RiskFactorType::EquitySpot {
                    ticker: "EUR-INST".to_string(),
                },
                shift: 0.10,
            },
        ],
    );
    let history = MarketHistory::new(as_of, 1, vec![scenario]);

    let result = calculate_var_with_dispatch(
        &[&usd as &dyn Instrument, &eur as &dyn Instrument],
        &base_market,
        &history,
        as_of,
        &VarConfig::var_95().with_reporting_currency(Currency::USD),
        PricingDispatch::InstrumentDefault,
        None,
    )?;
    assert!((result.pnl_distribution[0] - 30.0).abs() < 1e-12);
    Ok(())
}

#[test]
fn test_taylor_var_converts_pnl_at_scenario_fx() -> Result<()> {
    let as_of = sample_as_of();

    let provider = finstack_quant_core::money::fx::SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 2.0)])
        .expect("valid base rate");
    let fx = finstack_quant_core::money::fx::FxMatrix::new(Arc::new(provider), None);
    let base_market = MarketContext::new().insert_fx(fx);

    let scenario = MarketScenario::new(
        as_of,
        vec![RiskFactorShift {
            factor: RiskFactorType::FxSpot {
                base: Currency::EUR,
                quote: Currency::USD,
            },
            shift: 0.50,
        }],
    );

    let local_pnl = Money::from((10_i64, Currency::EUR));

    let base_converted = convert_amount_to_reporting(
        local_pnl.amount(),
        local_pnl.currency(),
        Currency::USD,
        &base_market,
        as_of,
        "Historical VaR",
    )?;
    assert!(
        (base_converted - 20.0).abs() < 1e-9,
        "base-market conversion should use the base rate (2.0), got {base_converted}"
    );

    let scenario_market = apply_market_scenario(&scenario, &base_market, None)?;
    let scenario_converted = convert_amount_to_reporting(
        local_pnl.amount(),
        local_pnl.currency(),
        Currency::USD,
        &scenario_market,
        as_of,
        "Historical VaR",
    )?;
    assert!(
        (scenario_converted - 30.0).abs() < 1e-9,
        "Taylor P&L must be converted at scenario FX (expected 30 USD), got {scenario_converted}"
    );
    assert!(
        (scenario_converted - base_converted).abs() > 1.0,
        "scenario FX conversion must differ from base FX conversion"
    );
    Ok(())
}

#[test]
fn test_var_result_from_distribution() {
    let pnls = vec![100.0, 50.0, 0.0, -25.0, -50.0, -100.0, -150.0, -200.0];

    let result = VarResult::from_distribution(pnls, 0.95).expect("pnl distribution is finite");

    assert_eq!(result.num_scenarios, 8);
    assert!((result.tail_mass - 0.4).abs() < 1e-12);
    let var = result.var.expect("var present");
    let es = result.expected_shortfall.expect("es present");
    assert!(
        (var - (-182.5)).abs() < 1e-9,
        "interpolated 95% VaR should be -182.5, got {var}",
    );
    assert!(
        (es - (-200.0)).abs() < 1e-9,
        "fractional empirical 95% ES should be -200.0, got {es}",
    );
    assert!(es <= var);
}

#[test]
fn test_var_result_rejects_invalid_confidence() {
    for confidence_level in [0.0, 0.25, 0.5, 1.0, f64::NAN, f64::INFINITY] {
        let err = VarResult::from_distribution(vec![-10.0, 5.0], confidence_level)
            .expect_err("invalid confidence should be rejected");
        assert!(
            err.to_string().contains("0.5") || err.to_string().contains("between"),
            "unexpected error for confidence={confidence_level}: {err}"
        );
    }
}

#[test]
fn test_var_result_all_gain_distribution_preserves_signed_tails() {
    let result = VarResult::from_distribution(vec![10.0, 20.0, 30.0], 0.95)
        .expect("valid all-gain distribution");

    let var = result.var.expect("var present");
    let es = result.expected_shortfall.expect("es present");
    assert!((var - 11.0).abs() < 1e-12, "var={var}");
    assert!((es - 10.0).abs() < 1e-12, "es={es}");
}

#[test]
fn var_result_singleton_and_wire_tampering_checks() -> Result<()> {
    let single = VarResult::from_distribution(vec![-42.0], 0.95)?;
    assert_eq!(single.var, Some(-42.0));
    assert_eq!(single.expected_shortfall, Some(-42.0));
    assert!((single.tail_mass - 0.05).abs() < 1e-12);

    let json = serde_json::to_string(&single)
        .map_err(|e| finstack_quant_core::Error::Internal(e.to_string()))?;
    let tampered = json.replacen("-42.0", "-99.0", 1);
    assert!(serde_json::from_str::<VarResult>(&tampered).is_err());
    Ok(())
}

#[test]
fn test_var_result_rejects_nan() {
    let pnls = vec![10.0, f64::NAN, -5.0];
    let err = VarResult::from_distribution(pnls, 0.95).expect_err("should reject NaNs");
    match err {
        finstack_quant_core::Error::Validation(msg) => {
            assert!(
                msg.contains("non-finite"),
                "error message should mention non-finite values"
            );
        }
        other => panic!("unexpected error variant: {other:?}"),
    }
}

#[test]
fn empty_portfolio_has_explicit_zero_var_state() -> Result<()> {
    let as_of = sample_as_of();
    let base_market = usd_ois_market(as_of)?;
    let empty_history = history_from_scenarios(as_of, 0, vec![]);
    let missing_currency = calculate_var_with_dispatch(
        &[],
        &base_market,
        &empty_history,
        as_of,
        &VarConfig::var_95(),
        PricingDispatch::InstrumentDefault,
        None,
    );
    assert!(missing_currency.is_err());

    let cfg = VarConfig::var_95().with_reporting_currency(Currency::USD);
    let empty_dist = calculate_var_with_dispatch(
        &[],
        &base_market,
        &empty_history,
        as_of,
        &cfg,
        PricingDispatch::InstrumentDefault,
        None,
    )?;
    assert_eq!(empty_dist.var, None);
    assert_eq!(empty_dist.expected_shortfall, None);
    assert_eq!(empty_dist.num_scenarios, 0);
    assert_eq!(empty_dist.tail_mass, 0.0);

    let scenarios = vec![
        MarketScenario::new(as_of, vec![]),
        MarketScenario::new(as_of, vec![]),
    ];
    let valid_history = history_from_scenarios(as_of, 2, scenarios);
    let zero_book = calculate_var_with_dispatch(
        &[],
        &base_market,
        &valid_history,
        as_of,
        &cfg,
        PricingDispatch::InstrumentDefault,
        None,
    )?;
    assert_eq!(zero_book.var, Some(0.0));
    assert_eq!(zero_book.expected_shortfall, Some(0.0));
    assert_eq!(zero_book.num_scenarios, 2);
    assert!((zero_book.tail_mass - 0.1).abs() < 1e-12);

    let bad_history = history_from_scenarios(
        as_of,
        1,
        vec![MarketScenario::new(
            as_of,
            vec![RiskFactorShift {
                factor: RiskFactorType::EquitySpot {
                    ticker: " ".to_string(),
                },
                shift: 0.01,
            }],
        )],
    );
    assert!(
        calculate_var_with_dispatch(
            &[],
            &base_market,
            &bad_history,
            as_of,
            &cfg,
            PricingDispatch::InstrumentDefault,
            None,
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn factor_sensitivity_has_zero_curvature_for_continuously_quoted_forward() -> Result<()> {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use finstack_quant_core::math::Compounding;

    let as_of = sample_as_of();
    let market =
        MarketContext::new().insert(ForwardCurve::flat("F", as_of, 0.04, DayCount::Act365F)?)?;
    let factor = RiskFactorType::ForwardRate {
        curve_id: "F".into(),
        tenor_years: 1.4,
        grid_years: vec![1.4],
    };
    let quote = |market: &MarketContext| {
        Compounding::Continuous.rate_from_df(market.get_forward("F")?.df(1.4)?, 1.4)
    };
    // A parallel shift in continuously compounded quotes is one-for-one.
    let (delta, gamma) =
        compute_factor_sensitivity(&factor, f64::INFINITY, quote(&market)?, |shift| {
            let scenario = MarketScenario::new(
                as_of,
                vec![RiskFactorShift {
                    factor: factor.clone(),
                    shift,
                }],
            );
            quote(&apply_market_scenario(&scenario, &market, None)?)
        })?;
    assert!((delta - 1.0).abs() < 1e-10);
    assert!(gamma.abs() < 1e-6);
    Ok(())
}

#[test]
fn taylor_and_full_revaluation_reject_invalid_zero_shift_vol_surfaces() -> Result<()> {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };

    let as_of = sample_as_of();
    let eq = position("EQ", "EQ-SPOT", Currency::USD);
    let grid = VolSurface::builder("GRID-VOL")
        .expiries(&[0.5, 1.0])
        .secondary_values(&[90.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.2, 0.2])
        .row(&[0.2, 0.2])
        .build()?;
    let flat = VolSurface::flat(
        "FLAT-VOL",
        0.2,
        VolSurfaceAxis::Strike,
        VolQuoteType::BlackLognormal,
    )?;
    let (flat_expiry, flat_strike, _) = flat
        .grid_points()
        .next()
        .ok_or_else(|| finstack_quant_core::Error::Validation("missing flat node".into()))?;
    let base_market = usd_ois_market(as_of)?
        .insert_price(
            "EQ-SPOT",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        )
        .insert_surface(grid)
        .insert_surface(flat);

    for (label, vol_surface_id, expiry_years, strike) in [
        ("flat surface", "FLAT-VOL", flat_expiry, flat_strike),
        ("off-grid node", "GRID-VOL", 0.75, 100.0),
        ("missing surface", "MISSING-VOL", 0.5, 90.0),
    ] {
        let scenario = MarketScenario::new(
            as_of,
            vec![RiskFactorShift {
                factor: RiskFactorType::ImpliedVol {
                    vol_surface_id: CurveId::from(vol_surface_id),
                    expiry_years,
                    strike,
                },
                shift: 0.0,
            }],
        );
        let history = history_from_scenarios(as_of, 1, vec![scenario]);
        for method in [VarMethod::FullRevaluation, VarMethod::TaylorApproximation] {
            let err = calculate_var_with_dispatch(
                &[&eq as &dyn Instrument],
                &base_market,
                &history,
                as_of,
                &VarConfig::var_95().with_method(method),
                PricingDispatch::InstrumentDefault,
                None,
            )
            .expect_err(&format!("{method:?} must reject zero-shift {label}"));
            if label == "flat surface" {
                assert!(
                    err.to_string().contains("flat surface 'FLAT-VOL'"),
                    "{method:?} unexpected flat error: {err}"
                );
            }
        }
    }
    Ok(())
}
