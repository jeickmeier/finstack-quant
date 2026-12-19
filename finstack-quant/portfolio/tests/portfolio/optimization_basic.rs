//! Basic integration tests for portfolio optimization.

use crate::common::{base_date, market_with_usd};
use crate::test_optimization_fixes::{note_market, share};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::optimization::{
    CandidatePosition, Constraint, MetricExpr, Objective, PerPositionMetric,
    PortfolioOptimizationProblem, PositionFilter, TradeUniverse, WeightingScheme, optimize,
};
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::rates::deposit::Deposit;
use finstack_quant_valuations::metrics::MetricId;
use std::sync::Arc;
use time::Duration;

/// Build a simple two‑deposit portfolio for optimization tests.
fn build_deposit_portfolio() -> finstack_quant_portfolio::Portfolio {
    let as_of = base_date();

    let dep1_end = as_of + Duration::days(30);
    let dep2_end = as_of + Duration::days(60);

    let dep1 = Deposit::builder()
        .id("DEP_1".into())
        .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(dep1_end)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .build()
        .expect("deposit 1 should build");

    let dep2 = Deposit::builder()
        .id("DEP_2".into())
        .notional(Money::new(2_000_000.0, Currency::USD).expect("valid money fixture"))
        .start_date(as_of)
        .maturity(dep2_end)
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD".into())
        .fixed_rate_opt(Some(
            rust_decimal::Decimal::try_from(0.045).expect("valid literal"),
        ))
        .build()
        .expect("deposit 2 should build");

    let pos1 = Position::new(
        "POS_1",
        "ENTITY_A",
        "DEP_1",
        Arc::new(dep1),
        1.0,
        PositionUnit::Units,
    )
    .expect("position 1 should build");

    let pos2 = Position::new(
        "POS_2",
        "ENTITY_A",
        "DEP_2",
        Arc::new(dep2),
        1.0,
        PositionUnit::Units,
    )
    .expect("position 2 should build");

    Portfolio::builder("TEST_PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(finstack_quant_portfolio::types::Entity::new("ENTITY_A"))
        .position(pos1)
        .position(pos2)
        .build()
        .expect("portfolio should build")
}

#[test]
fn optimize_simple_value_weighted_portfolio() {
    let portfolio = build_deposit_portfolio();
    let market = market_with_usd();
    let config = FinstackConfig::default();

    // Maximize PV in base currency subject to budget constraint.
    let problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::PvBase,
            filter: None,
        }),
    );

    let result = optimize(&problem, &market, &config).expect("optimization should succeed");

    assert!(result.status.is_feasible(), "solution should be feasible");

    // ACT/360 marks USD 1,003,750 and 2,015,000 make the second the unique LP optimum.
    assert_eq!(result.optimal_weights.len(), 2);
    assert!(result.optimal_weights["POS_1"].abs() < 1e-6);
    assert!((result.optimal_weights["POS_2"] - 1.0).abs() < 1e-6);
    assert!((result.objective_value - 2_015_000.0).abs() < 1e-6);
}

/// Build a small bond portfolio with rating tags for a more realistic test.
fn build_bond_portfolio() -> finstack_quant_portfolio::Portfolio {
    let as_of = base_date();
    let issue = time::macros::date!(2024 - 01 - 02);
    let maturity = time::macros::date!(2029 - 01 - 02);
    let bond_aaa = Bond::fixed(
        "BOND_AAA",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.03).expect("valid rate fixture"),
        issue,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-3",
    )
    .expect("Bond::fixed should succeed with valid parameters");

    let bond_bbb = Bond::fixed(
        "BOND_BBB",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        issue,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-5",
    )
    .expect("Bond::fixed should succeed with valid parameters");

    let bond_ccc = Bond::fixed(
        "BOND_CCC",
        Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.08).expect("valid rate fixture"),
        issue,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-8",
    )
    .expect("Bond::fixed should succeed with valid parameters");

    let pos_aaa = Position::new(
        "POS_AAA",
        "FUND_A",
        "BOND_AAA",
        Arc::new(bond_aaa),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("AAA position should build")
    .with_attribute("rating", "AAA");

    let pos_bbb = Position::new(
        "POS_BBB",
        "FUND_A",
        "BOND_BBB",
        Arc::new(bond_bbb),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("BBB position should build")
    .with_attribute("rating", "BBB");

    let pos_ccc = Position::new(
        "POS_CCC",
        "FUND_A",
        "BOND_CCC",
        Arc::new(bond_ccc),
        1.0,
        PositionUnit::FaceValue,
    )
    .expect("CCC position should build")
    .with_attribute("rating", "CCC");

    Portfolio::builder("BOND_FUND")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(finstack_quant_portfolio::types::Entity::new("FUND_A"))
        .position(pos_aaa)
        .position(pos_bbb)
        .position(pos_ccc)
        .build()
        .expect("bond portfolio should build")
}

/// Finance‑realistic test:
/// Maximize value‑weighted average yield (YTM) subject to a CCC exposure limit.
#[test]
fn optimize_max_yield_with_ccc_limit() {
    let portfolio = build_bond_portfolio();
    let market = note_market();
    let config = FinstackConfig::default();

    // Objective: maximize value‑weighted average yield.
    let objective = Objective::Maximize(MetricExpr::ValueWeightedAverage {
        metric: PerPositionMetric::Metric(MetricId::Ytm),
        filter: None,
    });

    let mut problem = PortfolioOptimizationProblem::new(portfolio, objective);
    problem.weighting = WeightingScheme::ValueWeight;

    // Constraint: CCC exposure <= 20% of portfolio.
    problem = problem.with_constraint(
        Constraint::exposure_limit("rating", "CCC", 0.20)
            .expect("valid constraint")
            .with_label("ccc_limit"),
    );

    let result = optimize(&problem, &market, &config).expect("optimization should succeed");

    assert!(
        result.status.is_feasible(),
        "solution should be feasible, got {:?}",
        result.status
    );

    // Five-year par bonds at issue yield their coupon rates. The 8% name
    // fills its 20% cap and the remaining 80% goes to the 5% name.
    assert_eq!(result.optimal_weights.len(), 3);
    assert!(result.optimal_weights["POS_AAA"].abs() < 1e-9);
    assert!((result.optimal_weights["POS_BBB"] - 0.8).abs() < 1e-9);
    assert!((result.optimal_weights["POS_CCC"] - 0.2).abs() < 1e-9);
    assert!(result.constraint_slacks["ccc_limit"].abs() < 1e-9);
    assert!((result.objective_value - 0.056).abs() < 1e-9);
}

#[test]
fn optimize_partial_trade_universe_keeps_excluded_positions_fixed() {
    let as_of = base_date();
    let fixed = Position::new(
        "POS_FIXED",
        "ENTITY_A",
        "FIXED",
        Arc::new(share("FIXED", 80.0)),
        1.0,
        PositionUnit::Units,
    )
    .expect("fixed position should build");
    let tradeable = Position::new(
        "POS_TRADE",
        "ENTITY_A",
        "TRADE",
        Arc::new(share("TRADE", 20.0)),
        1.0,
        PositionUnit::Units,
    )
    .expect("tradeable position should build");

    let portfolio = Portfolio::builder("TEST_PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(finstack_quant_portfolio::types::Entity::new("ENTITY_A"))
        .position(fixed)
        .position(tradeable)
        .build()
        .expect("portfolio should build");

    let market = market_with_usd();
    let config = FinstackConfig::default();

    let candidate = CandidatePosition::new(
        "CANDIDATE",
        "ENTITY_A",
        Arc::new(share("CANDIDATE", 30.0)),
        PositionUnit::Units,
    );

    // The objective is incidental here — every weight is pinned by the
    // budget and bounds. Use a candidate-safe constant metric: PvBase is
    // rejected in aggregated expressions when candidates are in scope
    // (candidates have pv_base = 0 and would be silently ignored).
    let problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: None,
        }),
    )
    .with_constraint(Constraint::WeightBounds {
        label: Some("close_tradeable".to_string()),
        filter: PositionFilter::ByPositionIds(vec!["POS_TRADE".into()]),
        min: 0.0,
        max: 0.0,
    })
    .with_trade_universe(
        TradeUniverse::filtered(PositionFilter::ByPositionIds(vec!["POS_TRADE".into()]))
            .with_candidate(candidate),
    );

    let result = optimize(&problem, &market, &config)
        .expect("partial universe with fixed sleeves should succeed");

    let fixed_weight = result
        .optimal_weights
        .get("POS_FIXED")
        .copied()
        .expect("fixed sleeve weight should be present");
    let trade_weight = result
        .optimal_weights
        .get("POS_TRADE")
        .copied()
        .expect("tradeable position weight should be present");
    let candidate_weight = result
        .optimal_weights
        .get("CANDIDATE")
        .copied()
        .expect("candidate weight should be present");

    assert!((fixed_weight - 0.8).abs() < 1.0e-9);
    assert!(trade_weight.abs() < 1.0e-9);
    assert!((candidate_weight - 0.2).abs() < 1.0e-9);
}

/// A `ValueWeightedAverage` bound is linearized as `Σ_F wᵢ(mᵢ − rhs) OP 0`,
/// the multiply-through form of `average OP rhs`, which flips its inequality
/// sense when the filtered weight sum `Σ_F wᵢ` goes negative (dividing by a
/// negative quantity reverses the inequality). Here the basket average is 1,
/// the floor demands ≥ 2, yet a net-short filtered holding "satisfies" the
/// flipped row — the optimizer must fail loudly instead of reporting
/// Optimal for a bound that enforced the opposite of what was asked.
#[test]
fn value_weighted_average_bound_with_negative_filtered_weight_sum_errors() {
    let as_of = base_date();
    let long_pos = Position::new(
        "POS_LONG",
        "ENTITY_A",
        "LONG",
        Arc::new(share("LONG", 150.0)),
        1.0,
        PositionUnit::Units,
    )
    .expect("long position should build");
    let short_pos = Position::new(
        "POS_SHORT",
        "ENTITY_A",
        "SHORT",
        Arc::new(share("SHORT", 50.0).with_quantity(-1.0)),
        1.0,
        PositionUnit::Units,
    )
    .expect("short position should build");

    let portfolio = Portfolio::builder("TEST_PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(finstack_quant_portfolio::types::Entity::new("ENTITY_A"))
        .position(long_pos)
        .position(short_pos)
        .build()
        .expect("portfolio should build");

    // The short basket's metric is a constant 1.0 and the floor demands an
    // average >= 2 — no positive holding can satisfy it. The linearized row
    // `w_short * (1 - 2) >= 0` is instead satisfied by w_short <= 0, so the
    // solver happily drives the short negative (budget 0.5 forces
    // w_long = 1, w_short = -0.5) while the true basket average (1.0)
    // violates the requested floor.
    let mut problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::Constant(1.0),
            filter: Some(PositionFilter::ByPositionIds(vec!["POS_LONG".into()])),
        }),
    );
    // Replace the default Budget { rhs: 1.0 } — the net-short book needs a
    // 0.5 budget so the short leg can go negative while the long maxes out.
    problem.constraints = vec![
        Constraint::Budget { rhs: 0.5 },
        Constraint::MetricBound {
            label: Some("short_avg".to_string()),
            metric: MetricExpr::ValueWeightedAverage {
                metric: PerPositionMetric::Constant(1.0),
                filter: Some(PositionFilter::ByPositionIds(vec!["POS_SHORT".into()])),
            },
            op: finstack_quant_portfolio::optimization::Inequality::Ge,
            rhs: 2.0,
        },
    ];

    let error = optimize(&problem, &market_with_usd(), &FinstackConfig::default())
        .expect_err("negative filtered weight sum must fail loudly");
    let message = error.to_string();
    assert!(
        message.contains("short_avg") && message.contains("weight sum"),
        "error should name the constraint and the flipped weight sum: {message}"
    );
}

/// `PvBase` in an aggregated objective must be rejected when candidate
/// positions are in scope: candidates carry `pv_base = 0` (no held value),
/// so their objective coefficient would silently be zero and the LP would
/// ignore their actual value instead of optimizing their economic exposure.
#[test]
fn pv_base_objective_with_candidate_in_scope_is_rejected() {
    let as_of = base_date();
    let existing = Position::new(
        "POS_A",
        "ENTITY_A",
        "A",
        Arc::new(share("A", 80.0)),
        1.0,
        PositionUnit::Units,
    )
    .expect("position should build");

    let portfolio = Portfolio::builder("TEST_PORTFOLIO")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(finstack_quant_portfolio::types::Entity::new("ENTITY_A"))
        .position(existing)
        .build()
        .expect("portfolio should build");

    let candidate = CandidatePosition::new(
        "CANDIDATE",
        "ENTITY_A",
        Arc::new(share("CANDIDATE", 30.0)),
        PositionUnit::Units,
    );

    let problem = PortfolioOptimizationProblem::new(
        portfolio,
        Objective::Maximize(MetricExpr::WeightedSum {
            metric: PerPositionMetric::PvBase,
            filter: None,
        }),
    )
    .with_trade_universe(TradeUniverse::default().with_candidate(candidate));

    let error = optimize(&problem, &market_with_usd(), &FinstackConfig::default())
        .expect_err("PvBase objective with a candidate in scope must error, not ignore it");
    let message = error.to_string();
    assert!(
        message.contains("PvBase") && message.contains("candidate"),
        "error should name PvBase and candidates: {message}"
    );
}

/// The notional-weighted LP reproduces the funded ticket. Reprice the actual
/// rebalanced positions against a separate mark-to-market loss limit.
#[test]
fn credit_ticket_matches_rebalanced_linear_program() {
    use finstack_quant_portfolio::optimization::{Inequality, MissingMetricPolicy, rebalance};
    use finstack_quant_portfolio::scenarios::scenario_pnl;
    use finstack_quant_portfolio::{CreditAllocationSpec, credit_allocation, schema::ARTIFACTS};
    use finstack_quant_scenarios::{CurveKind, OperationSpec, ScenarioSpec};

    let schema = ARTIFACTS
        .iter()
        .find(|s| s.type_name() == "CreditAllocationSpec")
        .expect("registered credit allocation input")
        .generate()
        .unwrap();
    let mut study: CreditAllocationSpec =
        serde_json::from_value(schema["examples"][0].clone()).unwrap();
    let market = crate::common::build_test_market_at(study.as_of);
    let config = FinstackConfig::default();
    let face = Money::from((1_000_i64, Currency::USD));
    let bond = |id: &str, coupon: f64| {
        Arc::new(
            Bond::fixed(
                id,
                face,
                finstack_quant_core::types::Rate::from_decimal(coupon).unwrap(),
                study.as_of,
                study.as_of + Duration::days(730),
                finstack_quant_core::dates::StubKind::ShortFront,
                "USD-OIS",
            )
            .unwrap(),
        )
    };
    let held = Position::new(
        "A",
        "fund",
        "A",
        bond("A", 0.04),
        8_000.0,
        PositionUnit::Units,
    )
    .unwrap()
    .with_attribute("parent", "P")
    .with_attribute("net", 0.07)
    .with_attribute("downside", 0.1);
    let overnight = Deposit::builder()
        .id("cash".into())
        .notional(face)
        .start_date(study.as_of)
        .maturity(study.as_of + Duration::days(1))
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .discount_curve_id("USD-OIS".into())
        .fixed_rate_opt(Some(rust_decimal::Decimal::new(2, 2)))
        .build()
        .unwrap();
    let cash = Position::new(
        "cash",
        "fund",
        "cash",
        Arc::new(overnight),
        92_000.0,
        PositionUnit::Units,
    )
    .unwrap()
    .with_attribute("parent", "cash")
    .with_attribute("net", 0.02)
    .with_attribute("downside", 0.0);
    let book = Portfolio::builder("credit")
        .base_currency(Currency::USD)
        .as_of(study.as_of)
        .entity(finstack_quant_portfolio::types::Entity::new("fund"))
        .position(held)
        .position(cash)
        .build()
        .unwrap();
    let new = CandidatePosition::new("B", "fund", bond("B", 0.06), PositionUnit::Units)
        .with_attribute("parent", "P")
        .with_attribute("net", 0.069)
        .with_attribute("downside", 0.1)
        .with_max_weight(0.05);
    let weighted = |key: &str| MetricExpr::WeightedSum {
        metric: PerPositionMetric::Attribute(key.into()),
        filter: None,
    };
    let shocks = [ScenarioSpec {
        id: "rates-up".into(),
        operations: vec![OperationSpec::CurveParallelBp {
            curve_kind: CurveKind::Discount,
            curve_id: "USD-OIS".into(),
            discount_curve_id: None,
            bp: 100.0,
        }],
        ..Default::default()
    }];
    let reprice = |portfolio: &Portfolio| {
        scenario_pnl(portfolio, &shocks, &market, &config)
            .unwrap()
            .remove(0)
            .pnl
    };
    let opening = reprice(&book);
    let mtm_limit = 165_000.0;
    assert!(opening.by_position["A"].amount() < 0.0);
    assert!(-opening.total.amount() < mtm_limit);
    for (limit, ratio, b, cash, funded, cash_value, ticket_amount, stress, net, net_rate) in [
        (
            950_000.0, 0.0095, 1500.0, 90500.0, 9500000.0, 90500000.0, 1500000.0, 950000.0,
            2473500.0, 0.024735,
        ),
        (
            2000000.0, 0.02, 2000.0, 90000.0, 10000000.0, 90000000.0, 2000000.0, 1000000.0,
            2498000.0, 0.02498,
        ),
    ] {
        study.limits.stress_limit = limit;
        let ticket = credit_allocation(&study).unwrap();
        let mut problem =
            PortfolioOptimizationProblem::new(book.clone(), Objective::Maximize(weighted("net")))
                .with_trade_universe(
                    TradeUniverse::filtered(PositionFilter::ByPositionIds(vec!["cash".into()]))
                        .with_candidate(new.clone()),
                )
                .with_constraint(Constraint::exposure_limit("parent", "P", 0.10).unwrap())
                .with_constraint(Constraint::MetricBound {
                    label: Some("stress".to_string()),
                    metric: weighted("downside"),
                    op: Inequality::Le,
                    rhs: ratio,
                });
        problem.weighting = WeightingScheme::NotionalWeight;
        problem.missing_metric_policy = MissingMetricPolicy::Strict;
        let solved = optimize(&problem, &market, &config).unwrap();
        assert!(solved.is_feasible());
        let target = rebalance(book.clone(), &problem.trade_universe.candidates, &solved).unwrap();
        // USD 100m gross capital. The first limit binds at USD 9.5m
        // funded, then the parent cap binds at USD 10m. Net rates
        // are 7% held, 6.9% candidate and 2% overnight.
        assert!((target.get_position("A").unwrap().quantity - 8000.0).abs() < 1e-9);
        assert!((target.get_position("B").unwrap().quantity - b).abs() < 1e-9);
        assert!((target.get_position("cash").unwrap().quantity - cash).abs() < 1e-9);
        assert!((ticket.amount - ticket_amount).abs() < 1e-6);
        assert!((ticket.after.funded - funded).abs() < 1e-6);
        assert!((ticket.after.cash - cash_value).abs() < 1e-6);
        assert!((ticket.after.net_return - net).abs() < 1e-6);
        assert!((ticket.after.stress_loss - stress).abs() < 1e-6);
        assert!((solved.objective_value - net_rate).abs() < 1e-14);

        // The supplied physical downside clears the mandate. A separate
        // instantaneous rates shock breaches the desk's market loss limit.
        assert!(ticket.after.stress_loss <= limit);
        let closing = reprice(&target);
        assert_eq!(closing.by_position["A"], opening.by_position["A"]);
        assert!(closing.by_position["B"].amount() < 0.0);
        assert!(-closing.total.amount() > mtm_limit);
    }
}
