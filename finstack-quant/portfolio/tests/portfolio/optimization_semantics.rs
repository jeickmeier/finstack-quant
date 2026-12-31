//! Optimizer semantics: units of currency metrics, budgets and bounds for
//! long-short books, and visibility of failed inputs.
//!
//! Every expected value is computed by hand in the test comment.

use crate::test_optimization_fixes::{build_multi_currency_market, note, note_market, share};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::create_date;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::optimization::{
    CandidatePosition, Constraint, Inequality, MetricExpr, MissingMetricPolicy, Objective,
    OptimizationStatus, PerPositionMetric, PortfolioOptimizationProblem, PositionFilter, TradeType,
    TradeUniverse, WeightingScheme, optimize,
};
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::instruments::{Instrument, rates::deposit::Deposit};
use finstack_quant_valuations::metrics::MetricId;
use std::sync::Arc;
use time::Month;

fn zero_rate(
    id: &str,
    face: Money,
    curve: &str,
    start: finstack_quant_core::dates::Date,
) -> Deposit {
    Deposit::builder()
        .id(id.into())
        .notional(face)
        .start_date(start)
        .maturity(time::macros::date!(2031 - 12 - 30))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .discount_curve_id(curve.into())
        .fixed_rate_opt(Some(rust_decimal::Decimal::ZERO))
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .unwrap()
}

fn holding(
    id: &str,
    instrument: impl Instrument + 'static,
    quantity: f64,
    preference: f64,
) -> Position {
    Position::new(
        id,
        "ENT_A",
        id,
        Arc::new(instrument),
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
/// Two zero-rate deposits mature after 2,920 days. At zero carry the
/// independent central ±1 bp PV change per dollar is −0.0008000000853333361.
/// The floor leaves slack 0.00019999991466666388 at any mix.
#[test]
fn value_weight_dv01_bound_is_per_unit_of_base_pv() {
    let portfolio = book(vec![
        holding(
            "USD_BOND",
            zero_rate("USD_BOND", usd(100.0), "USD", crate::common::base_date()),
            1.0,
            0.0,
        ),
        holding(
            "EUR_BOND",
            zero_rate(
                "EUR_BOND",
                eur(1_000_000.0),
                "EUR",
                crate::common::base_date(),
            ),
            1.0,
            1.0,
        ),
    ]);
    let problem = PortfolioOptimizationProblem::new(portfolio, prefer()).with_constraint(
        Constraint::MetricBound {
            label: Some("dv01 cap".to_string()),
            metric: dv01_sum(),
            op: Inequality::Ge,
            rhs: -1e-3,
        },
    );

    let result = optimize(&problem, &note_market(), &FinstackConfig::default()).expect("optimize");

    assert_eq!(result.status, OptimizationStatus::Optimal);
    assert!((result.optimal_weights["EUR_BOND"] - 1.0).abs() < 1e-9);
    let slack = result.constraint_slacks["dv01 cap"];
    assert!(
        (slack - 0.00019999991466666388).abs() < 1e-12,
        "slack {slack}"
    );
}

/// ACT/365F ±1 bp central risk for the USD 100 investment and EUR 2m
/// (EURUSD 1.10), held at unit multipliers, in USD per basis point.
#[test]
fn unit_scaling_dv01_is_the_base_currency_position_amount() {
    for metric in [
        PerPositionMetric::Metric(MetricId::Dv01),
        PerPositionMetric::CustomKey("dv01".to_string()),
    ] {
        let portfolio = book(vec![
            holding(
                "USD_BOND",
                zero_rate("USD_BOND", usd(100.0), "USD", crate::common::base_date()),
                1.0,
                0.0,
            ),
            holding(
                "EUR_BOND",
                zero_rate(
                    "EUR_BOND",
                    eur(1_000_000.0),
                    "EUR",
                    crate::common::base_date(),
                ),
                2.0,
                1.0,
            ),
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

        let result =
            optimize(&problem, &note_market(), &FinstackConfig::default()).expect("optimize");

        assert_eq!(result.status, OptimizationStatus::Optimal);
        assert!(
            (result.objective_value + 1760.0801877418728).abs() < 1e-9,
            "objective {}",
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
            holding("A", share("A", 100.0), 1.0, 0.0),
            holding("B", share("B", 100.0), 1.0, 1.0),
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

        let err = optimize(&problem, &note_market(), &FinstackConfig::default())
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
        holding(
            "BOND",
            zero_rate("BOND", usd(100.0), "USD", crate::common::base_date()),
            1.0,
            1.0,
        ),
        holding(
            "PAR_SWAP",
            zero_rate(
                "PAR_SWAP",
                usd(1_000_000.0),
                "USD",
                time::macros::date!(2025 - 01 - 01),
            ),
            1.0,
            0.0,
        ),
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

    let err = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect_err("zero-PV DV01 cannot be expressed per unit of PV");
    let message = err.to_string();
    assert!(
        message.contains("PAR_SWAP") && message.contains("dv01"),
        "{message}"
    );
}

fn weight_bounds(filter: PositionFilter, min: f64, max: f64) -> Constraint {
    Constraint::WeightBounds {
        label: None,
        filter,
        min,
        max,
    }
}

/// S12 (F4-1, D3). Long +100, short −50 (quantity −1 of a 50 PV instrument),
/// no explicit budget. Gross 150, so w₀ = (2/3, −1/3) and Σw₀ = 1/3.
///
/// The implicit budget keeps the net share, Σw = 1/3. Maximizing the long's
/// weight under MaxTurnover 0.5 with w_S = 1/3 − w_L gives turnover
/// |w_L − 2/3| + |w_S + 1/3| = 2·|w_L − 2/3| ≤ 0.5, so w_L = 2/3 + 1/4 =
/// 11/12 and w_S = −7/12.
/// Quantities: long 11/12 · 150 / 100 = 1.375; short −7/12 · 150 / 50 = −1.75;
/// net PV 137.5 − 87.5 = 50, the starting net.
/// (A synthesized Σw = 1 forces (1, 0), turnover 2/3 > 0.5: Infeasible.)
#[test]
fn implicit_budget_keeps_a_long_short_book_net_share() {
    let portfolio = book(vec![
        holding("LONG", share("LONG", 100.0), 1.0, 1.0),
        holding("SHORT", share("SHORT", 50.0), -1.0, 0.0),
    ]);
    let problem = PortfolioOptimizationProblem::new(portfolio, prefer()).with_constraint(
        Constraint::MaxTurnover {
            label: None,
            max_turnover: 0.5,
        },
    );

    let result = optimize(&problem, &note_market(), &FinstackConfig::default()).expect("optimize");

    assert_eq!(result.status, OptimizationStatus::Optimal);
    assert!((result.optimal_weights["LONG"] - 11.0 / 12.0).abs() < 1e-9);
    assert!((result.optimal_weights["SHORT"] + 7.0 / 12.0).abs() < 1e-9);
    assert!((result.implied_quantities["LONG"] - 1.375).abs() < 1e-9);
    assert!((result.implied_quantities["SHORT"] + 1.75).abs() < 1e-9);
}

/// S12 (F4-1). With no objective preference and a zero turnover cap, the
/// long-short book above is feasible as it stands: Σw₀ = 1/3 meets the
/// implicit budget, so the result is the unchanged book.
#[test]
fn long_short_book_is_feasible_unchanged() {
    let portfolio = book(vec![
        holding("LONG", share("LONG", 100.0), 1.0, 0.0),
        holding("SHORT", share("SHORT", 50.0), -1.0, 0.0),
    ]);
    let problem = PortfolioOptimizationProblem::new(portfolio, prefer()).with_constraint(
        Constraint::MaxTurnover {
            label: None,
            max_turnover: 0.0,
        },
    );

    let result = optimize(&problem, &note_market(), &FinstackConfig::default()).expect("optimize");

    assert_eq!(result.status, OptimizationStatus::Optimal);
    assert!(
        result.turnover.abs() < 1e-12,
        "turnover {}",
        result.turnover
    );
    assert!(result.trades.iter().all(|t| t.delta_quantity.abs() < 1e-9));
}

/// S12 (MO-19 with D3). An unfiltered value-weighted-average objective is
/// lowered to Σ wᵢ mᵢ, the average only when Σw = 1. On a long-short book the
/// implicit budget is the net share (1/3 above), so the run is rejected rather
/// than reporting an average scaled by 1/3.
#[test]
fn value_weighted_average_objective_on_a_long_short_book_needs_a_unit_budget() {
    let portfolio = book(vec![
        holding("LONG", note("LONG", 100.0, 0.05, "USD-5"), 1.0, 0.0),
        holding("SHORT", note("SHORT", 50.0, 0.04, "USD-4"), -1.0, 0.0),
    ]);
    let problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::ValueWeightedAverage {
            metric: PerPositionMetric::Metric(MetricId::Ytm),
            filter: None,
        }),
    );

    let err = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect_err("Σw = 1/3 scales the average");
    let msg = err.to_string();
    assert!(
        msg.contains("ValueWeightedAverage") && msg.contains("Budget") && !msg.contains("MO-19"),
        "{msg}"
    );
}

/// S12 (F4-2, D4). A 130/30 bound on two longs (PV 100 each, Budget 1): the
/// user bound replaces the default [0, 1] box, so maximizing the preferred
/// name gives w_A = 1.3, w_B = −0.3. Quantities: A 1.3 · 200 / 100 = 2.6,
/// B −0.3 · 200 / 100 = −0.6.
/// (Intersecting with the default box clips to w_A = 1, w_B = 0.)
#[test]
fn user_weight_bounds_replace_the_default_box() {
    let portfolio = book(vec![
        holding("A", share("A", 100.0), 1.0, 1.0),
        holding("B", share("B", 100.0), 1.0, 0.0),
    ]);
    let problem = PortfolioOptimizationProblem::new(portfolio, prefer())
        .with_constraint(Constraint::Budget { rhs: 1.0 })
        .with_constraint(weight_bounds(PositionFilter::All, -0.3, 1.3));

    let result = optimize(&problem, &note_market(), &FinstackConfig::default()).expect("optimize");

    assert_eq!(result.status, OptimizationStatus::Optimal);
    assert!((result.optimal_weights["A"] - 1.3).abs() < 1e-9);
    assert!((result.optimal_weights["B"] + 0.3).abs() < 1e-9);
    assert!((result.implied_quantities["A"] - 2.6).abs() < 1e-9);
    assert!((result.implied_quantities["B"] + 0.6).abs() < 1e-9);
}

/// S12 (F4-2, D4). A long receiver swap with PV −2 (default box [−1, 0])
/// under a cap [0, 0.1] on the swap, beside a bond with PV 100. Gross 102,
/// implicit budget Σw = 98/102. Preferring the swap, the solver takes its
/// cap: w_swap = 0.1, w_bond = 98/102 − 0.1. The swap is an adjusted
/// position, quantity 0.1 · 102 / (−2) = −5.1, not a close-out.
/// (Intersecting [−1, 0] with [0, 0.1] collapses the swap to w = 0, a
/// silent CloseOut.)
#[test]
fn negative_pv_long_takes_its_user_bound_instead_of_closing_out() {
    let portfolio = book(vec![
        holding("BOND", share("BOND", 100.0), 1.0, 0.0),
        holding("SWAP", share("SWAP", 2.0).with_quantity(-1.0), 1.0, 1.0),
    ]);
    let problem = PortfolioOptimizationProblem::new(portfolio, prefer()).with_constraint(
        weight_bounds(PositionFilter::ByPositionIds(vec!["SWAP".into()]), 0.0, 0.1),
    );

    let result = optimize(&problem, &note_market(), &FinstackConfig::default()).expect("optimize");

    assert_eq!(result.status, OptimizationStatus::Optimal);
    assert!((result.optimal_weights["SWAP"] - 0.1).abs() < 1e-9);
    assert!((result.optimal_weights["BOND"] - 0.8607843137254902).abs() < 1e-9);
    assert!((result.implied_quantities["SWAP"] + 5.1).abs() < 1e-9);
    let swap_trade = result
        .trades
        .iter()
        .find(|t| t.position_id.as_str() == "SWAP")
        .expect("swap trade");
    assert_eq!(swap_trade.trade_type, TradeType::Existing);
}

/// S12 (D4). Two user bounds on one position intersect with each other: an
/// empty intersection is an error naming the position, not a silent clip.
#[test]
fn disjoint_user_bounds_on_one_position_are_an_error() {
    let portfolio = book(vec![
        holding("A", share("A", 100.0), 1.0, 1.0),
        holding("B", share("B", 100.0), 1.0, 0.0),
    ]);
    let problem = PortfolioOptimizationProblem::new(portfolio, prefer())
        .with_constraint(weight_bounds(PositionFilter::All, 0.0, 0.4))
        .with_constraint(weight_bounds(
            PositionFilter::ByPositionIds(vec!["A".into()]),
            0.5,
            0.9,
        ));

    let err = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect_err("[0, 0.4] ∩ [0.5, 0.9] is empty");
    assert!(err.to_string().contains("'A'"), "{err}");
}

fn duration_objective() -> Objective {
    Objective::Minimize(MetricExpr::ValueWeightedAverage {
        metric: PerPositionMetric::Metric(MetricId::DurationMod),
        filter: None,
    })
}

/// Two bonds, the second of whose metric pricing fails while its PV prices.
fn book_with_failing_metrics() -> Portfolio {
    book(vec![
        holding(
            "GOOD",
            zero_rate("GOOD", usd(100.0), "USD", crate::common::base_date()),
            1.0,
            0.0,
        ),
        Position::new(
            "FAILING",
            "ENT_A",
            "MIXED",
            Arc::new(crate::common::incompatible_book_leg()),
            1.0,
            PositionUnit::Units,
        )
        .expect("position"),
    ])
}

/// S13 (F4-3). Under the default Zero policy a bond whose metric pricing
/// fails would enter with duration 0 and take the whole book; the run still
/// solves (w_FAILING = 1, objective 0), but the result lists the position as
/// degraded and as zero-filled, so the caller can see the optimum rests on a
/// failed input.
#[test]
fn failed_metric_pricing_is_listed_on_the_result() {
    let problem = PortfolioOptimizationProblem::new(
        book_with_failing_metrics(),
        Objective::Minimize(dv01_sum()),
    );

    let result = optimize(
        &problem,
        &crate::common::mixed_market(),
        &FinstackConfig::default(),
    )
    .expect("optimize");

    assert_eq!(result.status, OptimizationStatus::Optimal);
    assert_eq!(
        result
            .degraded_positions
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        ["FAILING"]
    );
    assert_eq!(
        result
            .missing_metric_positions
            .iter()
            .map(|id| id.as_str())
            .collect::<Vec<_>>(),
        ["FAILING"]
    );
}

/// S13 (F4-3, F4-12). Under Strict a failed computation is an error naming
/// the position.
#[test]
fn failed_metric_pricing_is_an_error_under_strict() {
    let mut problem = PortfolioOptimizationProblem::new(
        book_with_failing_metrics(),
        Objective::Minimize(dv01_sum()),
    );
    problem.missing_metric_policy = MissingMetricPolicy::Strict;

    let err = optimize(
        &problem,
        &crate::common::mixed_market(),
        &FinstackConfig::default(),
    )
    .expect_err("strict run fails on a failed metric");
    assert!(err.to_string().contains("FAILING"), "{err}");
}

#[test]
fn strict_missing_metric_preserves_unregistered_custom_key() {
    let portfolio = book(vec![holding("BARE", share("BARE", 100.0), 1.0, 0.0)]);
    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::CustomKey("legacy_score".to_string()),
            filter: None,
        }),
    );
    problem.missing_metric_policy = MissingMetricPolicy::Strict;
    let message = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect_err("unregistered measure remains a missing input")
        .to_string();
    assert!(
        message.contains("measure 'legacy_score' missing for position 'BARE'"),
        "{message}"
    );
}

/// S13 (F4-12). Under Strict an absent metric (one the position does not
/// report) is an error naming the position and the metric.
#[test]
fn strict_missing_metric_error_names_position_and_metric() {
    let portfolio = book(vec![
        holding("GOOD", note("GOOD", 100.0, 0.05, "USD-5"), 1.0, 0.0),
        holding("BARE", share("BARE", 100.0), 1.0, 0.0),
    ]);
    let mut problem = PortfolioOptimizationProblem::new(portfolio, duration_objective());
    problem.missing_metric_policy = MissingMetricPolicy::Strict;

    let message = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect_err("absent metric under Strict")
        .to_string();
    assert!(
        message.contains("BARE") && message.contains("duration_mod"),
        "{message}"
    );
}

/// S13 (F4-13). An empty book with two candidates under ValueWeight has no
/// gross PV to turn target weights into quantities (q = w · 0 / pv = 0 for
/// every candidate), so the run asks for a capital base instead of
/// reporting an Optimal solution that trades nothing.
#[test]
fn empty_book_with_candidates_needs_a_capital_base() {
    let portfolio = book(vec![]);
    let candidate = |id: &str, preference: f64| {
        CandidatePosition::new(id, "ENT_A", Arc::new(share(id, 100.0)), PositionUnit::Units)
            .with_attribute("pref", preference)
    };
    let universe = TradeUniverse::default()
        .with_candidate(candidate("CAND_A", 1.0))
        .with_candidate(candidate("CAND_B", 0.0));
    let problem =
        PortfolioOptimizationProblem::new(portfolio, prefer()).with_trade_universe(universe);

    let err = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect_err("no gross to size candidates against");
    assert!(err.to_string().contains("gross"), "{err}");
}

/// S14 (F4-5). Under Exclude, a value-weighted-average objective averages
/// over the names that report the metric. A (ytm 10%, PV 50) is tradeable;
/// B (no ytm, PV 50) is frozen at w = 0.5. With Σw = 1, w_A = 0.5 and the
/// average over the non-missing names is (0.5 · 0.10) / 0.5 = 0.10.
/// (Reporting Σ w·m alone gives 0.05.)
#[test]
fn exclude_value_weighted_average_objective_reports_the_average_over_reporting_names() {
    let portfolio = book(vec![
        holding("A", note("A", 50.0, 0.1, "USD-10"), 1.0, 0.0),
        holding("B", share("B", 50.0), 1.0, 0.0),
    ]);
    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::ValueWeightedAverage {
            metric: PerPositionMetric::Metric(MetricId::Ytm),
            filter: None,
        }),
    );
    problem.missing_metric_policy = MissingMetricPolicy::Exclude;

    let result = optimize(&problem, &note_market(), &FinstackConfig::default()).expect("optimize");

    assert_eq!(result.status, OptimizationStatus::Optimal);
    assert!((result.optimal_weights["B"] - 0.5).abs() < 1e-12);
    assert!(
        (result.objective_value - 0.10).abs() < 1e-12,
        "objective {}, expected 0.10",
        result.objective_value
    );
}

/// S14 (F4-7). Under UnitScaling an existing weight is a multiplier while a
/// candidate weight is a raw quantity, so one Budget or turnover row would
/// add the two; the combination is rejected.
#[test]
fn unit_scaling_with_candidates_is_rejected() {
    let portfolio = book(vec![holding("A", share("A", 100.0), 1.0, 0.0)]);
    let universe = TradeUniverse::default().with_candidate(CandidatePosition::new(
        "CAND",
        "ENT_A",
        Arc::new(share("CAND", 100.0)),
        PositionUnit::Units,
    ));
    let mut problem = PortfolioOptimizationProblem::new(portfolio, prefer())
        .with_trade_universe(universe)
        .with_constraint(Constraint::Budget { rhs: 2.0 });
    problem.weighting = WeightingScheme::UnitScaling;

    let err = optimize(&problem, &note_market(), &FinstackConfig::default())
        .expect_err("multipliers and quantities do not share a budget");
    assert!(err.to_string().contains("UnitScaling"), "{err}");
}

/// S14 (F4-10). An unlabeled metric bound is reported under the name
/// `metric_bound[<index>]` (its index in the constraint list), and two
/// constraints reporting under one name are rejected.
#[test]
fn metric_bounds_are_named_and_names_are_unique() {
    let cap = |label: Option<&str>| Constraint::MetricBound {
        label: label.map(str::to_string),
        metric: MetricExpr::WeightedSum {
            metric: PerPositionMetric::Attribute("pref".to_string()),
            filter: None,
        },
        op: Inequality::Le,
        rhs: 0.75,
    };
    let portfolio = || {
        book(vec![
            holding("A", share("A", 100.0), 1.0, 1.0),
            holding("B", share("B", 100.0), 1.0, 0.0),
        ])
    };

    // Σ w·pref = w_A ≤ 0.75 binds when maximizing w_A: slack 0.
    let problem =
        PortfolioOptimizationProblem::new(portfolio(), prefer()).with_constraint(cap(None));
    let result = optimize(&problem, &note_market(), &FinstackConfig::default()).expect("optimize");
    let slack = result.constraint_slacks["metric_bound[0]"];
    assert!(slack.abs() < 1e-12, "slack {slack}");
    assert!(
        result
            .binding_constraints
            .iter()
            .any(|name| name == "metric_bound[0]")
    );

    for duplicate in [
        vec![cap(Some("cap")), cap(Some("cap"))],
        vec![cap(Some("budget"))],
    ] {
        let mut problem = PortfolioOptimizationProblem::new(portfolio(), prefer());
        problem.constraints = duplicate;
        let err = optimize(&problem, &note_market(), &FinstackConfig::default())
            .expect_err("duplicate constraint name");
        assert!(err.to_string().contains("duplicate"), "{err}");
    }
}

/// S14 (F4-11). A candidate's bounds are checked like a WeightBounds: a
/// non-finite or inverted bound is an error naming the candidate.
#[test]
fn candidate_bounds_are_validated() {
    for (min, max) in [(0.0, f64::NAN), (f64::NEG_INFINITY, 0.5), (0.6, 0.4)] {
        let portfolio = book(vec![holding("A", share("A", 100.0), 1.0, 0.0)]);
        let universe = TradeUniverse::default().with_candidate(
            CandidatePosition::new(
                "CAND",
                "ENT_A",
                Arc::new(share("CAND", 100.0)),
                PositionUnit::Units,
            )
            .with_min_weight(min)
            .with_max_weight(max),
        );
        let problem =
            PortfolioOptimizationProblem::new(portfolio, prefer()).with_trade_universe(universe);

        let err = optimize(&problem, &note_market(), &FinstackConfig::default())
            .expect_err("invalid candidate bounds");
        assert!(err.to_string().contains("CAND"), "[{min}, {max}]: {err}");
    }
}

/// S11 (F4-0, D2) on priced instruments under NotionalWeight: a USD deposit
/// (1mm) and a EUR deposit (1mm EUR at 1.2 → 1.2mm USD), all held. The DV01
/// coefficient is DV01 · fx per unit of base notional, so the objective
/// Σ wᵢ cᵢ equals the book's base-currency DV01 total divided by gross base
/// notional 2.2mm. The total comes from portfolio metric aggregation, an
/// independent path that FX-converts each position's registry-declared DV01.
#[test]
fn notional_weight_dv01_is_book_dv01_per_unit_of_gross_notional() {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_portfolio::valuation::{
        PortfolioValuationOptions, RequestedMetrics, value_portfolio,
    };
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;

    let as_of = create_date(2024, Month::January, 1).expect("date");
    let deposit = |id: &str, notional: Money, curve: &str| {
        Deposit::builder()
            .id(id.into())
            .notional(notional)
            .start_date(as_of)
            .maturity(create_date(2025, Month::January, 1).expect("date"))
            .day_count(DayCount::Act365F)
            .discount_curve_id(curve.into())
            .fixed_rate_opt(Some(rust_decimal::Decimal::try_from(0.045).expect("rate")))
            .business_day_convention(
                finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
            )
            .build()
            .expect("deposit")
    };
    let position = |id: &str, instrument: Deposit| {
        Position::new(
            id,
            "ENT_A",
            id,
            Arc::new(instrument),
            1.0,
            PositionUnit::Units,
        )
        .expect("position")
    };
    let portfolio = book(vec![
        position("USD_DEP", deposit("USD_DEP", usd(1_000_000.0), "USD-OIS")),
        position("EUR_DEP", deposit("EUR_DEP", eur(1_000_000.0), "EUR-OIS")),
    ]);
    let market = build_multi_currency_market();
    let config = FinstackConfig::default();

    let valuation = value_portfolio(
        &portfolio,
        &market,
        &config,
        &PortfolioValuationOptions {
            strict_risk: true,
            metrics: RequestedMetrics::StandardPlus(vec![MetricId::Dv01]),
        },
    )
    .expect("valuation");
    for id in ["USD_DEP", "EUR_DEP"] {
        assert!(
            valuation.position_values[id]
                .metric_bases
                .contains_key(&MetricId::Dv01),
            "{id}: the registry declares the deposit DV01 basis"
        );
    }
    let book_dv01 = finstack_quant_portfolio::metrics::aggregate_metrics(&valuation)
        .expect("metrics")
        .get_metric("dv01")
        .expect("dv01 total")
        .total;
    // Independent 366-day ACT/365F simple payoffs at 4.5%. Discounted
    // using DF(10y)=0.6065 with a constant forward rate, then repriced
    // under ±1bp. EURUSD 1.20. Tolerance covers floating-point subtraction.
    assert!((book_dv01 + 219.28150815436177).abs() < 1e-8, "{book_dv01}");

    let mut problem = PortfolioOptimizationProblem::new(portfolio, Objective::Minimize(dv01_sum()))
        .with_trade_universe(TradeUniverse {
            held_filter: Some(PositionFilter::All),
            ..TradeUniverse::default()
        });
    problem.weighting = WeightingScheme::NotionalWeight;

    let result = optimize(&problem, &market, &config).expect("optimize");

    // The gross base notional is USD 2,200,000.
    assert!((result.objective_value + 0.00009967341279743718).abs() < 1e-12);
}

/// A position held at a declared weight bound is a binding limit, named by
/// the bound's label, the position and the side.
///
/// Three equal USD 100 shares with preferences 3, 2 and 1, a 40% cap on each
/// and a budget of 1: the LP fills A and B to 0.4 and puts the last 0.2 in C.
/// Tightening B to 0.3 under a second label moves 0.1 from B to C, and B's
/// upper bound then reports under the tighter label.
#[test]
fn binding_weight_bounds_are_reported_per_position_and_side() {
    let portfolio = || {
        book(vec![
            holding("A", share("A", 100.0), 1.0, 3.0),
            holding("B", share("B", 100.0), 1.0, 2.0),
            holding("C", share("C", 100.0), 1.0, 1.0),
        ])
    };
    let caps = Constraint::WeightBounds {
        label: Some("position_limits".to_string()),
        filter: PositionFilter::All,
        min: 0.0,
        max: 0.4,
    };
    let problem = PortfolioOptimizationProblem::new(portfolio(), prefer())
        .with_constraint(caps.clone())
        .with_constraint(Constraint::Budget { rhs: 1.0 });
    let result = optimize(&problem, &note_market(), &FinstackConfig::default()).expect("optimize");
    assert_eq!(
        result.binding_constraints,
        ["budget", "position_limits[A].max", "position_limits[B].max"]
    );
    for (name, slack) in [
        ("position_limits[A].min", 0.4),
        ("position_limits[A].max", 0.0),
        ("position_limits[C].min", 0.2),
        ("position_limits[C].max", 0.2),
    ] {
        assert!(
            (result.constraint_slacks[name] - slack).abs() < 1e-9,
            "{name}: {}",
            result.constraint_slacks[name]
        );
    }

    let tighter = PortfolioOptimizationProblem::new(portfolio(), prefer())
        .with_constraint(caps)
        .with_constraint(Constraint::WeightBounds {
            label: Some("b_cap".to_string()),
            filter: PositionFilter::ByPositionIds(vec!["B".into()]),
            min: 0.0,
            max: 0.3,
        })
        .with_constraint(Constraint::Budget { rhs: 1.0 });
    let result = optimize(&tighter, &note_market(), &FinstackConfig::default()).expect("optimize");
    assert_eq!(
        result.binding_constraints,
        ["budget", "position_limits[A].max", "b_cap[B].max"]
    );
    assert!(
        !result
            .constraint_slacks
            .contains_key("position_limits[B].max")
    );
    assert!((result.constraint_slacks["position_limits[B].min"] - 0.3).abs() < 1e-9);
}
