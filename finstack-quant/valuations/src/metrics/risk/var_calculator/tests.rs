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

fn position(id: &str, spot_id: &str, currency: Currency) -> Equity {
    Equity::new(id, id, currency, currency.to_string()).with_spot_id(spot_id)
}

#[test]
fn var_result_round_trips_through_strict_json() -> Result<()> {
    let rows = vec![
        VarScenarioPnl {
            index: 0,
            id: Some("s1".into()),
            date: date!(2023 - 12 - 28),
            pnl: -3.0,
        },
        VarScenarioPnl {
            index: 1,
            id: Some("s2".into()),
            date: date!(2023 - 12 - 29),
            pnl: 1.0,
        },
        VarScenarioPnl {
            index: 2,
            id: Some("s3".into()),
            date: date!(2023 - 12 - 30),
            pnl: -1.0,
        },
        VarScenarioPnl {
            index: 3,
            id: Some("s4".into()),
            date: date!(2023 - 12 - 31),
            pnl: 2.0,
        },
    ];
    let prov = VarRequestProvenance {
        as_of: sample_as_of(),
        reporting_currency: Currency::USD,
        method: VarMethod::FullRevaluation,
        taylor_step: None,
        allow_vol_edge_stencil: false,
    };
    let result = VarResult::from_scenario_pnls(rows, 0.95, Some(prov))?;
    let json = serde_json::to_string(&result)
        .map_err(|e| finstack_quant_core::Error::Internal(e.to_string()))?;
    let back: VarResult = serde_json::from_str(&json)
        .map_err(|e| finstack_quant_core::Error::Internal(e.to_string()))?;
    assert_eq!(back, result);
    assert!(serde_json::from_str::<VarResult>(&json.replace("\"var\"", "\"vaR\"")).is_err());

    let tampered_order = json.replace("\"pnl\":-3.0", "\"pnl\":-9.0");
    assert!(serde_json::from_str::<VarResult>(&tampered_order).is_err());

    let tampered_date = json.replace("2023-12-28", "2024-01-02");
    assert!(
        serde_json::from_str::<VarResult>(&tampered_date)
            .expect_err("scenario date after provenance as_of must fail restore")
            .to_string()
            .contains("provenance as_of")
    );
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
    let history = MarketHistory::new(as_of, scenarios);
    for _ in 0..20 {
        let error = aggregate_scenario_pnls_par(&history, &market, as_of, |_, _| Ok(0.0), None)
            .expect_err("every scenario is invalid")
            .to_string();
        assert!(
            error.contains("'CRV-000'"),
            "expected the first scenario, got {error}"
        );
    }
}

#[test]
fn var_result_reports_losses_as_negative() -> Result<()> {
    let pnls: Vec<f64> = (-50..50).map(f64::from).collect();
    let result = VarResult::from_distribution(pnls, 0.99)?;

    let var = result.var.expect("nonempty distribution has VaR");
    let es = result
        .expected_shortfall
        .expect("nonempty distribution has ES");
    assert!(var < 0.0);
    assert!(es <= var);
    assert!((var - (-49.01)).abs() < 1e-9);
    assert!((es - (-50.0)).abs() < 1e-12);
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
fn test_var_config_creation_and_explicit_validation() {
    let full = VarConfig::new(0.95, VarMethod::FullRevaluation);
    assert_eq!(full.confidence_level, 0.95);
    assert_eq!(full.method, VarMethod::FullRevaluation);
    assert!(full.validate().is_ok());

    let missing_step = VarConfig::new(0.99, VarMethod::TaylorApproximation);
    assert!(
        missing_step.validate().is_err(),
        "TaylorApproximation must require an explicit taylor_step"
    );

    let taylor = VarConfig::new(0.99, VarMethod::TaylorApproximation).with_taylor_step(0.25);
    assert_eq!(taylor.taylor_step, Some(0.25));
    assert!(taylor.validate().is_ok());

    assert!(
        VarConfig::new(0.95, VarMethod::TaylorApproximation)
            .with_taylor_step(0.0)
            .validate()
            .is_err()
    );
    assert!(
        VarConfig::new(0.95, VarMethod::TaylorApproximation)
            .with_taylor_step(1.5)
            .validate()
            .is_err()
    );
    assert!(
        VarConfig::new(0.95, VarMethod::FullRevaluation)
            .with_vol_edge_stencil(true)
            .validate()
            .is_err()
    );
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
    let history = MarketHistory::new(as_of, vec![scenario]);

    let err = calculate_var_with_dispatch(
        &[&usd as &dyn Instrument, &eur as &dyn Instrument],
        &base_market,
        &history,
        as_of,
        &VarConfig::new(0.95, VarMethod::FullRevaluation),
        PricingDispatch::InstrumentDefault,
        None,
    )
    .expect_err(
        "mixed-currency VaR must not aggregate native-currency P&L without a reporting currency",
    );
    assert!(err.to_string().contains("reporting currency"));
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
    let history = MarketHistory::new(as_of, vec![scenario]);

    let result = calculate_var_with_dispatch(
        &[&usd as &dyn Instrument, &eur as &dyn Instrument],
        &base_market,
        &history,
        as_of,
        &VarConfig::new(0.95, VarMethod::FullRevaluation).with_reporting_currency(Currency::USD),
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
    assert!((base_converted - 20.0).abs() < 1e-9);

    let scenario_market = apply_market_scenario(&scenario, &base_market, None)?;
    let scenario_converted = convert_amount_to_reporting(
        local_pnl.amount(),
        local_pnl.currency(),
        Currency::USD,
        &scenario_market,
        as_of,
        "Historical VaR",
    )?;
    assert!((scenario_converted - 30.0).abs() < 1e-9);
    Ok(())
}

#[test]
fn directional_taylor_stencils_match_independent_record14_controls() -> Result<()> {
    // Record 14 independent review: f(x) = 100 * (1 + 0.1x) * (1 + 0.2x)
    // Exact full, unequal central, and forward Taylor all equal 32.0 (30 + 2).
    let bilinear = |x: f64| 100.0 * (1.0 + 0.1 * x) * (1.0 + 0.2 * x);
    let a = 0.35;
    let c = 0.15;
    let central = unequal_central_taylor(bilinear(0.0), bilinear(a), bilinear(-c), a, c)?;
    assert!((central - 32.0).abs() < 1e-12, "central={central}");

    // Record 14 independent review: f(x) = 100 + 30x + 2x^2 + 7x^3
    // Irregular cubic Newton forward stencil at 1/9, 2/7, 5/12 gives exact 32.0
    // (full revaluation gives 39.0).
    let cubic = |x: f64| 100.0 + 30.0 * x + 2.0 * x * x + 7.0 * x * x * x;
    let (e1, e2, e3) = (1.0 / 9.0, 2.0 / 7.0, 5.0 / 12.0);
    let forward =
        irregular_forward_taylor(cubic(0.0), cubic(e1), cubic(e2), cubic(e3), e1, e2, e3)?;
    assert!((forward - 32.0).abs() < 1e-11, "forward={forward}");
    Ok(())
}

#[test]
fn history_rejects_future_date_bad_interval_and_duplicate_ids() -> Result<()> {
    let as_of = sample_as_of();
    let market = usd_ois_market(as_of)?;
    let cfg =
        VarConfig::new(0.95, VarMethod::FullRevaluation).with_reporting_currency(Currency::USD);

    let future = MarketHistory::new(
        as_of,
        vec![MarketScenario::new(date!(2024 - 01 - 02), vec![])],
    );
    assert!(
        calculate_var_with_dispatch(
            &[],
            &market,
            &future,
            as_of,
            &cfg,
            PricingDispatch::InstrumentDefault,
            None
        )
        .expect_err("date > as_of must fail")
        .to_string()
        .contains("cutoff")
    );

    let bad_interval = MarketHistory::new(
        as_of,
        vec![
            MarketScenario::new(as_of, vec![])
                .with_interval(date!(2024 - 01 - 01), date!(2023 - 12 - 31)),
        ],
    );
    assert!(
        calculate_var_with_dispatch(
            &[],
            &market,
            &bad_interval,
            as_of,
            &cfg,
            PricingDispatch::InstrumentDefault,
            None
        )
        .expect_err("interval_start > interval_end must fail")
        .to_string()
        .contains("interval_start")
    );

    let dup_ids = MarketHistory::new(
        as_of,
        vec![
            MarketScenario::new(date!(2023 - 12 - 30), vec![]).with_id("dup"),
            MarketScenario::new(date!(2023 - 12 - 31), vec![]).with_id("dup"),
        ],
    );
    assert!(
        calculate_var_with_dispatch(
            &[],
            &market,
            &dup_ids,
            as_of,
            &cfg,
            PricingDispatch::InstrumentDefault,
            None
        )
        .expect_err("duplicate scenario id must fail")
        .to_string()
        .contains("duplicate historical scenario id 'dup'")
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
    assert!((var - (-182.5)).abs() < 1e-9);
    assert!((es - (-200.0)).abs() < 1e-9);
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
            assert!(msg.contains("non-finite"));
        }
        other => panic!("unexpected error variant: {other:?}"),
    }
}

#[test]
fn empty_portfolio_has_explicit_zero_var_state() -> Result<()> {
    let as_of = sample_as_of();
    let base_market = usd_ois_market(as_of)?;
    let empty_history = MarketHistory::new(as_of, vec![]);
    let missing_currency = calculate_var_with_dispatch(
        &[],
        &base_market,
        &empty_history,
        as_of,
        &VarConfig::new(0.95, VarMethod::FullRevaluation),
        PricingDispatch::InstrumentDefault,
        None,
    );
    assert!(missing_currency.is_err());

    let cfg =
        VarConfig::new(0.95, VarMethod::FullRevaluation).with_reporting_currency(Currency::USD);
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
        MarketScenario::new(as_of, vec![]).with_id("id-0"),
        MarketScenario::new(as_of, vec![]).with_id("id-1"),
    ];
    let valid_history = MarketHistory::new(as_of, scenarios);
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
    assert_eq!(zero_book.scenario_pnls.len(), 2);
    assert_eq!(zero_book.scenario_pnls[0].id.as_deref(), Some("id-0"));
    assert_eq!(zero_book.scenario_pnls[1].id.as_deref(), Some("id-1"));
    assert!((zero_book.tail_mass - 0.1).abs() < 1e-12);

    let bad_history = MarketHistory::new(
        as_of,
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
        let history = MarketHistory::new(as_of, vec![scenario]);
        for cfg in [
            VarConfig::new(0.95, VarMethod::FullRevaluation),
            VarConfig::new(0.95, VarMethod::TaylorApproximation).with_taylor_step(0.1),
        ] {
            let err = calculate_var_with_dispatch(
                &[&eq as &dyn Instrument],
                &base_market,
                &history,
                as_of,
                &cfg,
                PricingDispatch::InstrumentDefault,
                None,
            )
            .expect_err(&format!("{:?} must reject zero-shift {label}", cfg.method));
            if label == "flat surface" {
                assert!(
                    err.to_string().contains("flat surface 'FLAT-VOL'"),
                    "{:?} unexpected flat error: {err}",
                    cfg.method
                );
            }
        }
    }
    Ok(())
}
