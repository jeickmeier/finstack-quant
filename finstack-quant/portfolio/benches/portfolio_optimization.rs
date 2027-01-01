//! End-to-end `optimization::optimize` on a bond book.
//!
//! Valuation plus metric discovery dominate; the LP itself is secondary.
//! The fixture is a uniform fixed-coupon book so the timed path is the
//! optimizer workflow rather than mixed-instrument pricing.

use std::cell::LazyCell;
use std::collections::BTreeMap;
use std::hint::black_box;
use std::sync::Arc;

use criterion::{
    BenchmarkGroup, BenchmarkId, Criterion, criterion_group, criterion_main, measurement::WallTime,
};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::wire::DecimalWire;
use finstack_quant_portfolio::allocation::{
    AllocationCovarianceProvenance, WeightAllocationResult, WeightAllocationSpec, allocate_weights,
};
use finstack_quant_portfolio::optimization::{
    MetricExpr, Objective, PerPositionMetric, PortfolioOptimizationProblem,
    PortfolioOptimizationResult, optimize,
};
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_portfolio::{Error, Portfolio};
use finstack_quant_valuations::metrics::MetricId;
use time::Month;

fn opt_market(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::builder("USD")
        .base_date(as_of)
        .knots(vec![
            (0., 1.),
            (1., 0.99),
            (3., 0.96),
            (5., 0.93),
            (7., 0.90),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("bench: discount curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

fn bond_book(n_positions: usize, as_of: Date) -> finstack_quant_portfolio::Portfolio {
    let issue = as_of;
    let maturity = time::macros::date!(2030 - 01 - 01);
    let mut builder = Portfolio::builder("OPT_BENCH")
        .base_currency(Currency::USD)
        .as_of(as_of)
        .entity(Entity::new("FUND_A"));

    for index in 0..n_positions {
        let coupon = if index == 0 {
            0.025
        } else {
            [0.03, 0.035, 0.04, 0.045, 0.05, 0.055][index % 6]
        };
        let bond = {
    let __issue = issue;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(coupon).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id((format!("BOND_{index:03}")).into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
        .expect("bench: bond");
        let rating = match index % 3 {
            0 => "AAA",
            1 => "BBB",
            _ => "CCC",
        };
        let position = Position::new(
            format!("POS_{index:03}"),
            "FUND_A",
            format!("BOND_{index:03}"),
            Arc::new(bond),
            1.0,
            PositionUnit::FaceValue,
        )
        .expect("bench: position")
        .with_attribute("rating", rating);
        builder = builder.position(position);
    }
    builder.build().expect("bench: opt portfolio")
}

fn bench_optimize(c: &mut Criterion) {
    let mut group = c.benchmark_group("portfolio_optimization");
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("as_of");
    let market = opt_market(as_of);
    let config = FinstackConfig::default();
    let objective = Objective::Maximize(MetricExpr::ValueWeightedAverage {
        metric: PerPositionMetric::Metric(MetricId::Ytm),
        filter: None,
    });

    // Independent linear-DF coupon PV worksheet. Ten full coupon amounts,
    // USNY-adjusted payment dates, common T+1 divisor. Moving all weight to
    // the first bond trades both legs of the rebalance. The primal tolerance
    // below applies to turnover as well as individual portfolio weights.
    for (n_positions, first_weight, turnover) in [
        (32_usize, 0.02902443659993724, 1.9419511268001255),
        (64, 0.01448811048058794, 1.9710237790388241),
    ] {
        let portfolio = bond_book(n_positions, as_of);
        let problem = PortfolioOptimizationProblem::new(portfolio, objective.clone());
        // Independent Street yield worksheet. T+1 Jan 2, 2025, ten
        // USNY-adjusted payments, 179/180 first coupon period, linear
        // DFs. The 2.5% bond has the highest yield on this rising curve
        // (dirty 105.03799761637305), with the next best at 1.45146%.
        // Long-only budget 1 has a unique vertex. Tolerances cover the
        // yield solve (decimal rate) and solver primal feasibility.
        let run = || {
            optimize(black_box(&problem), black_box(&market), black_box(&config))
                .expect("bench: optimize")
        };
        let check = |result: &PortfolioOptimizationResult| {
            assert!(result.degraded_positions.is_empty());
            assert!(result.missing_metric_positions.is_empty());
            assert_eq!(result.binding_constraints, ["budget"]);
            assert_eq!(result.constraint_slacks.len(), 1);
            assert!(result.constraint_slacks["budget"].abs() < 1e-8);
            assert_eq!(result.trades.len(), n_positions);
            assert!((result.current_weights["POS_000"] - first_weight).abs() < 1e-8);
            assert!((result.turnover - turnover).abs() < 1e-8);

            assert!(result.status.is_feasible(), "{:?}", result.status);
            assert_eq!(result.optimal_weights.len(), n_positions);
            assert!(
                (result.objective_value - 0.014525924115596).abs() < 1e-9,
                "{}",
                result.objective_value
            );
            assert!((result.optimal_weights["POS_000"] - 1.).abs() < 1e-8);
            for (id, weight) in &result.optimal_weights {
                if id.as_str() != "POS_000" {
                    assert!(weight.abs() < 1e-8, "{id}: {weight}");
                }
            }
        };
        let id = format!("{n_positions}bonds");
        let checked = LazyCell::new(|| {
            check(&run());
        });
        group.bench_function(&id, |b| {
            LazyCell::force(&checked);
            b.iter(run);
        });
    }
    group.finish();
}

#[derive(serde::Deserialize)]
struct AllocationCase {
    request: WeightAllocationSpec,
    #[serde(flatten)]
    reference: AllocationReference,
}

#[derive(serde::Deserialize)]
struct AllocationReference {
    active_count: Option<usize>,
    risk_shares: Option<Vec<f64>>,
    portfolio_volatility: Option<f64>,
    weights: Vec<f64>,
    weight_tolerance: f64,
    capital: Vec<DecimalWire>,
    volatility: Option<Vec<f64>>,
    residuals: Option<Vec<f64>>,
    max_relative_error: Option<f64>,
    sweeps: Option<usize>,
}

impl AllocationCase {
    fn check(&self, result: &WeightAllocationResult) {
        let n = self.request.strategies.len();
        assert_eq!(result.allocations.len(), n);
        assert_eq!(self.reference.weights.len(), n);
        assert_eq!(self.reference.capital.len(), n);
        if let Some(shares) = &self.reference.risk_shares {
            assert_eq!(shares.len(), n);
        }
        assert_eq!(result.scheme, self.request.scheme);
        assert_eq!(result.source, self.request);
        assert_eq!(
            result.diagnostics.requested_total_capital,
            self.request.total_capital
        );
        assert_eq!(
            result.diagnostics.rounded_total_capital,
            self.request.total_capital
        );
        assert_eq!(
            result.diagnostics.capital_decimal_places,
            self.request.capital_decimal_places
        );
        assert_eq!(result.diagnostics.weights_sum, 1.0);
        assert_eq!(result.diagnostics.leverage, 1.0);
        for (i, row) in result.allocations.iter().enumerate() {
            assert_eq!(row.id, self.request.strategies[i].id);
            assert!(
                (row.weight - self.reference.weights[i]).abs() <= self.reference.weight_tolerance
            );
            assert_eq!(row.capital, self.reference.capital[i]);
            assert_eq!(row.exact_weight, self.request.strategies[i].fixed_weight);
            assert_eq!(
                row.target_risk_budget,
                self.request.strategies[i].risk_budget
            );
            if let Some(sweeps) = self.reference.sweeps {
                let share = row.risk_contribution.expect("risk share");
                assert_eq!(row.is_active, Some(self.reference.weights[i] > 0.0));
                if let Some(shares) = &self.reference.risk_shares {
                    // The full active diagonal book has equal weights, yet
                    // two distinct exact risk shares. Neither can be inferred
                    // from its rounded display weights.
                    assert_eq!(share.to_bits(), shares[i].to_bits());
                    assert_eq!(row.risk_contribution_residual, Some(0.0));
                    assert_eq!(row.relative_risk_error, Some(0.0));
                    assert_eq!(row.capital_f64, 1.0);
                } else if sweeps == 0 {
                    // Unit covariance, the symmetric dense book, and the
                    // single active sleeve all have matching risk and weight.
                    assert_eq!(share, self.reference.weights[i]);
                } else {
                    assert!((share - [0.05, 0.95][i]).abs() <= 1e-10);
                }
            }
            if let Some(volatility) = &self.reference.volatility {
                assert_eq!(row.volatility, Some(volatility[i]));
            }
            if let Some(residuals) = &self.reference.residuals {
                assert_eq!(row.risk_contribution_residual, Some(residuals[i]));
            }
        }
        let risk = result.diagnostics.risk_budget.as_ref();
        assert_eq!(risk.map(|r| r.sweeps), self.reference.sweeps);
        if let Some(risk) = risk {
            let controls = self.request.risk_budget_controls.expect("risk controls");
            assert_eq!(risk.max_sweeps, controls.max_sweeps);
            assert_eq!(risk.tolerance, controls.tolerance);
            assert!(risk.max_relative_error <= controls.tolerance);
            assert_eq!(risk.risk_contributions_sum, 1.0);
            if let Some(count) = self.reference.active_count {
                assert_eq!(risk.active_count, count);
            }
            if let Some(volatility) = self.reference.portfolio_volatility {
                assert_eq!(risk.portfolio_volatility, Some(volatility));
            }
        }
        if let Some(error) = self.reference.max_relative_error {
            assert_eq!(risk.map(|r| r.max_relative_error), Some(error));
        }
    }
}

// A filter only enters the requested stage. This avoids unrelated large solves
// and keeps the untimed observation separate from every Criterion iteration.
fn stage<T>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    operation: &str,
    name: &str,
    run: impl Fn() -> T,
    check: impl Fn(&T),
) {
    prepared_stage(group, operation, name, || (), |()| run(), check);
}

fn prepared_stage<P, T>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    operation: &str,
    name: &str,
    prepare: impl FnOnce() -> P,
    run: impl Fn(&P) -> T,
    check: impl Fn(&T),
) {
    let prepared = LazyCell::new(|| {
        let input = prepare();
        let output = run(&input);
        check(&output);
        drop(output);
        input
    });
    group.bench_function(BenchmarkId::new(operation, name), |b| {
        let input = &*prepared;
        b.iter(|| run(input));
    });
}

fn successful_stages(
    group: &mut BenchmarkGroup<'_, WallTime>,
    name: &str,
    source: &str,
    case: &AllocationCase,
) {
    let request = &case.request;
    let prepare_result = || {
        let value = allocate_weights(request).expect("prepare result");
        case.check(&value);
        value
    };
    let prepare_payload = || {
        let bytes = serde_json::to_vec(&prepare_result()).expect("prepare result JSON");
        eprintln!(
            "allocation/{name} sleeves={} source_bytes={} result_bytes={} sweeps={:?}",
            request.strategies.len(),
            source.len(),
            bytes.len(),
            case.reference.sweeps
        );
        bytes
    };
    stage(
        group,
        "decode",
        name,
        || WeightAllocationSpec::from_json(black_box(source)).expect("decode source"),
        |decoded| assert_eq!(decoded, request),
    );
    stage(
        group,
        "solve",
        name,
        || allocate_weights(black_box(request)).expect("solve"),
        |output| case.check(output),
    );
    stage(
        group,
        "solve_to_json",
        name,
        || {
            let decoded = WeightAllocationSpec::from_json(black_box(source)).expect("decode");
            let solved = allocate_weights(&decoded).expect("solve");
            serde_json::to_vec(&solved).expect("encode")
        },
        |wire| {
            let decoded: WeightAllocationResult =
                serde_json::from_slice(wire).expect("checked wire");
            case.check(&decoded);
        },
    );
    stage(
        group,
        "pipeline",
        name,
        || {
            let spec = WeightAllocationSpec::from_json(black_box(source)).expect("decode");
            let result = allocate_weights(&spec).expect("solve");
            let wire = serde_json::to_string(&result).expect("encode");
            let replay = WeightAllocationResult::from_json(&wire).expect("restore");
            (spec, result, wire, replay)
        },
        |(decoded, solved, _, restored)| {
            assert_eq!(decoded, request);
            case.check(solved);
            case.check(restored);
        },
    );
    prepared_stage(
        group,
        "encode",
        name,
        prepare_result,
        |input| serde_json::to_vec(black_box(input)).expect("encode"),
        |wire| case.check(&serde_json::from_slice(wire).expect("checked wire")),
    );
    prepared_stage(
        group,
        "restore",
        name,
        prepare_payload,
        |input| serde_json::from_slice(black_box(input)).expect("replay"),
        |output| case.check(output),
    );
    prepared_stage(
        group,
        "restore_json",
        name,
        || String::from_utf8(prepare_payload()).expect("UTF-8"),
        |input| WeightAllocationResult::from_json(black_box(input)).expect("checked JSON replay"),
        |output| case.check(output),
    );
}

fn bench_allocation(c: &mut Criterion) {
    let cases: BTreeMap<String, AllocationCase> =
        serde_json::from_str(include_str!("../tests/fixtures/allocation_cases.json"))
            .expect("allocation reference cases");
    let mut group = c.benchmark_group("allocation");
    for (name, case) in &cases {
        let source = serde_json::to_string(&case.request).expect("fixture JSON");
        successful_stages(&mut group, name, &source, case);
    }
    let mut invalid = cases["fixed_ordinary"].request.clone();
    invalid.strategies[1].id = "a".into();
    stage(
        &mut group,
        "reject_solve",
        "duplicate_id",
        || allocate_weights(black_box(&invalid)).expect_err("duplicate"),
        |err| assert!(matches!(err, Error::InvalidInput(m) if m.contains("duplicated"))),
    );
    prepared_stage(
        &mut group,
        "reject_restore",
        "contradictory",
        || {
            let mut report = allocate_weights(&cases["fixed_ordinary"].request).expect("fixed");
            report.allocations[0].weight = 0.99;
            report.allocations[1].weight = 0.01;
            serde_json::to_string(&report).expect("invalid report")
        },
        |wire| WeightAllocationResult::from_json(black_box(wire)).expect_err("contradiction"),
        |err| assert!(matches!(err, Error::InvalidInput(m) if m.contains("disagree"))),
    );

    // Deterministic training and held-out streams, each with one rejection.
    for (label, sequence) in [
        (
            "mixed",
            ["equal_ordinary", "risk_slow", "invalid", "fixed_sub_ulp"],
        ),
        (
            "held_out",
            [
                "inverse_subnormal",
                "invalid",
                "dense_active",
                "fixed_ordinary",
            ],
        ),
    ] {
        let inputs = sequence.map(|name| cases.get(name).map_or(&invalid, |case| &case.request));
        stage(
            &mut group,
            "stream",
            label,
            || inputs.map(|request| allocate_weights(black_box(request))),
            |results| {
                for (result, name) in results.iter().zip(sequence) {
                    if name == "invalid" {
                        assert!(
                            matches!(result, Err(Error::InvalidInput(m)) if m.contains("duplicated"))
                        );
                    } else {
                        cases[name].check(result.as_ref().expect("stream success"));
                    }
                }
            },
        );
    }

    let mut exhausted = cases["risk_slow"].request.clone();
    exhausted.covariance.as_mut().expect("covariance").values =
        vec![vec![1.0, -0.9999], vec![-0.9999, 1.0]];
    exhausted
        .risk_budget_controls
        .as_mut()
        .expect("controls")
        .max_sweeps = 10_000;
    let reject = || allocate_weights(black_box(&exhausted)).expect_err("solver exhaustion");
    let preflight = LazyCell::new(|| {
        assert!(matches!(
            reject(),
            Error::SolverExhausted { sweeps: 10_000, .. }
        ));
    });
    group.bench_function("exhaustion_10000", |b| {
        LazyCell::force(&preflight);
        b.iter(reject);
    });
    let admit = || {
        AllocationCovarianceProvenance::check_shape(black_box(1975), black_box(1975))
            .expect("within workspace limit")
    };
    let shape = LazyCell::new(admit);
    group.bench_function("shape_admit_1975", |b| {
        LazyCell::force(&shape);
        b.iter(admit);
    });
    for n in [1976, usize::MAX] {
        stage(
            &mut group,
            "shape_reject",
            &n.to_string(),
            || {
                AllocationCovarianceProvenance::check_shape(black_box(n), black_box(n))
                    .expect_err("size rejection")
            },
            |err| assert!(matches!(err, Error::ContractLimitExceeded { .. })),
        );
    }
    group.finish();
}

criterion_group!(benches, bench_optimize, bench_allocation);
criterion_main!(benches);
