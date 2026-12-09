//! Optimizer semantics: units of currency metrics, budgets and bounds for
//! long-short books, and visibility of failed inputs.
//!
//! Every expected value is computed by hand in the test comment.

use crate::common::market_with_usd_and_fx;
use crate::test_optimization_fixes::MetricInstrument;
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::create_date;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::optimization::{
    Constraint, Inequality, MetricExpr, Objective, OptimizationStatus, PerPositionMetric,
    PortfolioOptimizationProblem, PositionFilter, TradeUniverse, WeightingScheme, optimize,
};
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::metrics::MetricId;
use indexmap::IndexMap;
use std::sync::Arc;
use time::Month;

const EURUSD: f64 = 1.10;

fn metric_position(
    id: &str,
    value: Money,
    measures: &[(&str, f64)],
    quantity: f64,
    preference: f64,
) -> Position {
    let measures: IndexMap<MetricId, f64> = measures
        .iter()
        .map(|(name, v)| (name.parse::<MetricId>().expect("metric id"), *v))
        .collect();
    Position::new(
        id,
        "ENT_A",
        id,
        Arc::new(MetricInstrument::new(id, value, measures)),
        quantity,
        PositionUnit::Units,
    )
    .expect("position")
    .with_attribute("pref", preference)
}

fn book(positions: Vec<Position>) -> Portfolio {
    let mut builder = Portfolio::builder("SEMANTICS")
        .base_currency(Currency::USD)
        .as_of(create_date(2024, Month::January, 1).expect("date"))
        .entity(Entity::new("ENT_A"));
    for position in positions {
        builder = builder.position(position);
    }
    builder.build().expect("portfolio")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn eur(amount: f64) -> Money {
    Money::new(amount, Currency::EUR).expect("money")
}

fn dv01_sum() -> MetricExpr {
    MetricExpr::WeightedSum {
        metric: PerPositionMetric::Metric(MetricId::Dv01),
        filter: None,
    }
}

fn prefer() -> Objective {
    Objective::Maximize(MetricExpr::WeightedSum {
        metric: PerPositionMetric::Attribute("pref".to_string()),
        filter: None,
    })
}

/// S11 (F4-0, D2). Two bonds with the same DV01 per dollar invested:
/// - USD: PV 100 USD, DV01 0.08 USD → 0.08 / 100 = 8e-4 per unit of base PV.
/// - EUR: PV 1,000,000 EUR, DV01 800 EUR at EURUSD 1.10 →
///   (800 × 1.10) / (1,000,000 × 1.10) = 8e-4 per unit of base PV.
///
/// Under ValueWeight a DV01 coefficient is DV01 per unit of base PV, so both
/// are 8e-4 and `Σ wᵢ cᵢ = 8e-4` for any mix with Σw = 1. A cap of 1e-3
/// therefore leaves the preferred EUR bond free to take the whole book:
/// w_EUR = 1, slack 1e-3 − 8e-4 = 2e-4.
/// (Raw per-instrument coefficients 0.08 and 800 make the cap infeasible.)
#[test]
fn value_weight_dv01_bound_is_per_unit_of_base_pv() {
    let portfolio = book(vec![
        metric_position("USD_BOND", usd(100.0), &[("dv01", 0.08)], 1.0, 0.0),
        metric_position("EUR_BOND", eur(1_000_000.0), &[("dv01", 800.0)], 1.0, 1.0),
    ]);
    let problem = PortfolioOptimizationProblem::new(portfolio, prefer()).with_constraint(
        Constraint::MetricBound {
            label: Some("dv01 cap".to_string()),
            metric: dv01_sum(),
            op: Inequality::Le,
            rhs: 1e-3,
        },
    );

    let result = optimize(
        &problem,
        &market_with_usd_and_fx(EURUSD),
        &FinstackConfig::default(),
    )
    .expect("optimize");

    assert_eq!(result.status, OptimizationStatus::Optimal);
    assert!((result.optimal_weights["EUR_BOND"] - 1.0).abs() < 1e-9);
    let slack = result.constraint_slacks["dv01 cap"];
    assert!((slack - 2e-4).abs() < 1e-12, "slack {slack}, expected 2e-4");
}

/// S11 (F4-0, D2). Under UnitScaling a weight is a multiplier on the held
/// quantity, so a DV01 coefficient is the position's DV01 in base currency:
/// - USD: 0.08 × quantity 1 = 0.08 USD
/// - EUR: 800 EUR × quantity 2 × 1.10 = 1,760 USD
///
/// Both held at multiplier 1 (Budget 2): objective = 0.08 + 1,760 = 1,760.08.
/// The same holds when the DV01 is read through its measure key.
#[test]
fn unit_scaling_dv01_is_the_base_currency_position_amount() {
    for metric in [
        PerPositionMetric::Metric(MetricId::Dv01),
        PerPositionMetric::CustomKey("dv01".to_string()),
    ] {
        let portfolio = book(vec![
            metric_position("USD_BOND", usd(100.0), &[("dv01", 0.08)], 1.0, 0.0),
            metric_position("EUR_BOND", eur(1_000_000.0), &[("dv01", 800.0)], 2.0, 1.0),
        ]);
        let universe = TradeUniverse {
            held_filter: Some(PositionFilter::All),
            ..TradeUniverse::default()
        };
        let mut problem = PortfolioOptimizationProblem::new(
            portfolio,
            Objective::Minimize(MetricExpr::WeightedSum {
                metric,
                filter: None,
            }),
        )
        .with_trade_universe(universe)
        .with_constraint(Constraint::Budget { rhs: 2.0 });
        problem.weighting = WeightingScheme::UnitScaling;

        let result = optimize(
            &problem,
            &market_with_usd_and_fx(EURUSD),
            &FinstackConfig::default(),
        )
        .expect("optimize");

        assert_eq!(result.status, OptimizationStatus::Optimal);
        assert!(
            (result.objective_value - 1_760.08).abs() < 1e-9,
            "objective {}, expected 1760.08",
            result.objective_value
        );
    }
}

/// S11. Measures that grow with size but have no base-currency amount (an
/// unqualified `delta`, a factor-qualified Greek with no declared basis)
/// cannot be expressed per unit of PV; summing them is rejected, naming the
/// measure, instead of being read as a ratio.
#[test]
fn size_linear_measures_without_a_currency_amount_are_rejected() {
    for key in ["delta", "delta::AAPL"] {
        let portfolio = book(vec![
            metric_position("A", usd(100.0), &[(key, 0.5)], 1.0, 0.0),
            metric_position("B", usd(100.0), &[(key, 0.7)], 1.0, 1.0),
        ]);
        let problem = PortfolioOptimizationProblem::new(portfolio, prefer()).with_constraint(
            Constraint::MetricBound {
                label: Some("cap".to_string()),
                metric: MetricExpr::WeightedSum {
                    metric: PerPositionMetric::CustomKey(key.to_string()),
                    filter: None,
                },
                op: Inequality::Le,
                rhs: 1.0,
            },
        );

        let err = optimize(
            &problem,
            &market_with_usd_and_fx(EURUSD),
            &FinstackConfig::default(),
        )
        .expect_err("a size-linear measure with no currency amount is rejected");
        assert!(err.to_string().contains(key), "{key}: {err}");
    }
}

/// S11. A held position with zero PV (a par swap) has weight 0 under
/// ValueWeight, so its DV01 cannot be expressed per unit of PV. Dropping it
/// would understate the book's DV01, so the run fails naming the position
/// and the measure.
#[test]
fn zero_pv_position_with_a_currency_metric_is_rejected_under_value_weight() {
    let portfolio = book(vec![
        metric_position("BOND", usd(100.0), &[("dv01", 0.08)], 1.0, 1.0),
        metric_position("PAR_SWAP", usd(0.0), &[("dv01", 50.0)], 1.0, 0.0),
    ]);
    let universe = TradeUniverse {
        held_filter: Some(PositionFilter::ByPositionIds(vec!["PAR_SWAP".into()])),
        ..TradeUniverse::default()
    };
    let problem = PortfolioOptimizationProblem::new(portfolio, prefer())
        .with_trade_universe(universe)
        .with_constraint(Constraint::MetricBound {
            label: Some("dv01 cap".to_string()),
            metric: dv01_sum(),
            op: Inequality::Le,
            rhs: 1.0,
        });

    let err = optimize(
        &problem,
        &market_with_usd_and_fx(EURUSD),
        &FinstackConfig::default(),
    )
    .expect_err("zero-PV DV01 cannot be expressed per unit of PV");
    let message = err.to_string();
    assert!(
        message.contains("PAR_SWAP") && message.contains("dv01"),
        "{message}"
    );
}
