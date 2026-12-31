//! Portfolio optimization on a bond book, and strategy-level capital allocation.
//!
//! `optimization::optimize` spends most of its time on valuation and metrics, not on the
//! linear program. The allocation group times each step from the JSON request to the
//! restored report.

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
use finstack_quant_core::wire::{DateWire, DecimalWire};
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::allocation::{
    AllocationCovarianceProvenance, AllocationSampleProvenance, AllocationScheme,
    RiskBudgetControls, StrategyAllocationInput, WeightAllocationResult, WeightAllocationSpec,
    allocate_weights,
};
use finstack_quant_portfolio::optimization::{
    MetricExpr, Objective, PerPositionMetric, PortfolioOptimizationProblem, optimize,
};
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::metrics::MetricId;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::macros::date;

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

fn bond_book(n_positions: usize, as_of: Date) -> Portfolio {
    let issue = as_of;
    let maturity = date!(2030 - 01 - 01);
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
        let bond = Bond::fixed(
            format!("BOND_{index:03}"),
            Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
            finstack_quant_core::types::Rate::from_decimal(coupon).expect("valid rate fixture"),
            issue,
            maturity,
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD",
        )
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
    let as_of = date!(2025 - 01 - 01);
    let market = opt_market(as_of);
    let config = FinstackConfig::default();
    let objective = Objective::Maximize(MetricExpr::ValueWeightedAverage {
        metric: PerPositionMetric::Metric(MetricId::Ytm),
        filter: None,
    });

    for n_positions in [32_usize, 64] {
        let portfolio = bond_book(n_positions, as_of);
        let problem = PortfolioOptimizationProblem::new(portfolio, objective.clone());
        group.bench_function(format!("{n_positions}bonds"), |b| {
            let run = || {
                optimize(black_box(&problem), black_box(&market), black_box(&config))
                    .expect("bench: optimize")
            };
            let result = run();
            assert!(result.status.is_feasible(), "{:?}", result.status);
            assert!(result.missing_metric_positions.is_empty());
            b.iter(run);
        });
    }
    group.finish();
}

/// Request for sleeves `a`, `b`, ... with one weight or risk budget each.
fn request(
    scheme: AllocationScheme,
    (total_capital, capital_decimal_places): (Decimal, u32),
    sleeves: &[Option<Decimal>],
) -> WeightAllocationSpec {
    let given =
        |wanted, value: &Option<Decimal>| value.filter(|_| scheme == wanted).map(DecimalWire);
    WeightAllocationSpec {
        scheme,
        total_capital: DecimalWire(total_capital),
        capital_decimal_places,
        strategies: ('a'..='z')
            .zip(sleeves)
            .map(|(id, value)| StrategyAllocationInput {
                id: id.into(),
                fixed_weight: given(AllocationScheme::Fixed, value),
                returns: vec![],
                risk_budget: given(AllocationScheme::RiskBudget, value),
            })
            .collect(),
        sample: None,
        covariance: None,
        risk_budget_controls: None,
    }
}

/// Risk-budget request on unit variances with one common covariance.
fn risk_request(
    budgets: &[Decimal],
    covariance: f64,
    tolerance: f64,
    max_sweeps: usize,
) -> WeightAllocationSpec {
    let sleeves: Vec<_> = budgets.iter().copied().map(Some).collect();
    let mut spec = request(AllocationScheme::RiskBudget, (dec!(100), 2), &sleeves);
    let ids: Vec<_> = spec.strategies.iter().map(|s| s.id.clone()).collect();
    let row = |i| {
        (0..ids.len())
            .map(|j| if i == j { 1.0 } else { covariance })
            .collect()
    };
    spec.covariance = Some(AllocationCovarianceProvenance {
        values: (0..ids.len()).map(row).collect(),
        strategy_ids: ids.clone(),
        column_ids: ids,
        return_basis: "simple_total_return".into(),
        currency: "USD".into(),
        cutoff: DateWire(date!(2025 - 01 - 03)),
        horizon: "annual".into(),
        source: "sample".into(),
    });
    spec.risk_budget_controls = Some(RiskBudgetControls {
        tolerance,
        max_sweeps,
    });
    spec
}

/// Inverse-volatility request whose return histories are the smallest positive numbers.
fn subnormal_request() -> WeightAllocationSpec {
    let mut spec = request(
        AllocationScheme::InverseVolatility,
        (dec!(3), 0),
        &[None, None],
    );
    for (bits, strategy) in (1..).zip(&mut spec.strategies) {
        strategy.returns = vec![0.0, f64::from_bits(bits)];
    }
    let dates = [
        date!(2025 - 01 - 01),
        date!(2025 - 01 - 02),
        date!(2025 - 01 - 03),
    ];
    spec.sample = Some(AllocationSampleProvenance {
        dates: dates.map(DateWire).to_vec(),
        sampling: "daily".into(),
        cutoff: DateWire(dates[2]),
        fees: "net".into(),
        flows: "external flows removed".into(),
        return_basis: "simple_total_return".into(),
        currency: "USD".into(),
    });
    spec
}

fn time_stage<T>(
    group: &mut BenchmarkGroup<'_, WallTime>,
    operation: &str,
    name: &str,
    run: impl Fn() -> T,
) {
    group.bench_function(BenchmarkId::new(operation, name), |b| b.iter(&run));
}

fn successful_stages(
    group: &mut BenchmarkGroup<'_, WallTime>,
    name: &str,
    request: &WeightAllocationSpec,
) {
    let source = serde_json::to_string(request).expect("request JSON");
    let solved = allocate_weights(request).expect("solve");
    let report = serde_json::to_string(&solved).expect("report JSON");
    time_stage(group, "decode", name, || {
        WeightAllocationSpec::from_json(black_box(&source)).expect("decode")
    });
    time_stage(group, "solve", name, || {
        allocate_weights(black_box(request)).expect("solve")
    });
    time_stage(group, "solve_to_json", name, || {
        let decoded = WeightAllocationSpec::from_json(black_box(&source)).expect("decode");
        let solved = allocate_weights(&decoded).expect("solve");
        serde_json::to_vec(&solved).expect("encode")
    });
    time_stage(group, "pipeline", name, || {
        let spec = WeightAllocationSpec::from_json(black_box(&source)).expect("decode");
        let result = allocate_weights(&spec).expect("solve");
        let wire = serde_json::to_string(&result).expect("encode");
        let restored = WeightAllocationResult::from_json(&wire).expect("restore");
        (spec, result, wire, restored)
    });
    time_stage(group, "encode", name, || {
        serde_json::to_vec(black_box(&solved)).expect("encode")
    });
    time_stage(group, "restore", name, || {
        serde_json::from_slice::<WeightAllocationResult>(black_box(report.as_bytes()))
            .expect("restore")
    });
    time_stage(group, "restore_json", name, || {
        WeightAllocationResult::from_json(black_box(&report)).expect("restore")
    });
}

fn bench_allocation(c: &mut Criterion) {
    // Neither value is a half, but both round to 0.5 in binary.
    let below_half = dec!(0.4999999999999999999999999999);
    let above_half = dec!(0.5000000000000000000000000001);
    let half = Some(dec!(0.5));
    let equal_ordinary = request(AllocationScheme::Equal, (dec!(100), 2), &[None, None]);
    let equal_large = request(
        AllocationScheme::Equal,
        (dec!(70000000000000000000000000000), 12),
        &[None],
    );
    let fixed_ordinary = request(AllocationScheme::Fixed, (dec!(100), 2), &[half, half]);
    let fixed_sub_ulp = request(
        AllocationScheme::Fixed,
        (dec!(1), 0),
        &[Some(below_half), Some(above_half)],
    );
    let inverse_subnormal = subnormal_request();
    let risk_initial = risk_request(&[below_half, above_half], 0.0, 1e-25, 10);
    // Strong negative correlation and unequal budgets need many sweeps.
    let risk_slow = risk_request(&[dec!(0.05), dec!(0.95)], -0.9, 1e-10, 1_000);
    let dense_active = risk_request(&[dec!(0.125); 8], 0.25, 1e-10, 1_000);

    let mut group = c.benchmark_group("allocation");
    for (name, request) in [
        ("dense_active", &dense_active),
        ("equal_large", &equal_large),
        ("equal_ordinary", &equal_ordinary),
        ("fixed_ordinary", &fixed_ordinary),
        ("fixed_sub_ulp", &fixed_sub_ulp),
        ("inverse_subnormal", &inverse_subnormal),
        ("risk_initial", &risk_initial),
        ("risk_slow", &risk_slow),
    ] {
        successful_stages(&mut group, name, request);
    }

    let mut duplicate = fixed_ordinary.clone();
    duplicate.strategies[1].id = "a".into();
    time_stage(&mut group, "reject_solve", "duplicate_id", || {
        allocate_weights(black_box(&duplicate)).expect_err("duplicate id")
    });
    // The report's weights disagree with its request.
    let mut report = allocate_weights(&fixed_ordinary).expect("solve");
    report.allocations[0].weight = 0.99;
    report.allocations[1].weight = 0.01;
    let contradictory = serde_json::to_string(&report).expect("report JSON");
    time_stage(&mut group, "reject_restore", "contradictory", || {
        WeightAllocationResult::from_json(black_box(&contradictory)).expect_err("contradiction")
    });

    // Mixed request streams, each with one rejection.
    for (label, requests) in [
        (
            "mixed",
            [&equal_ordinary, &risk_slow, &duplicate, &fixed_sub_ulp],
        ),
        (
            "held_out",
            [
                &inverse_subnormal,
                &duplicate,
                &dense_active,
                &fixed_ordinary,
            ],
        ),
    ] {
        time_stage(&mut group, "stream", label, || {
            requests.map(|request| allocate_weights(black_box(request)))
        });
    }

    let exhausted = risk_request(&[dec!(0.05), dec!(0.95)], -0.9999, 1e-10, 10_000);
    group.bench_function("exhaustion_10000", |b| {
        b.iter(|| allocate_weights(black_box(&exhausted)).expect_err("solver exhaustion"));
    });
    // The largest covariance within the workspace limit, and two over it.
    group.bench_function("shape_admit_1975", |b| {
        b.iter(|| {
            AllocationCovarianceProvenance::check_shape(black_box(1975), black_box(1975))
                .expect("within workspace limit")
        });
    });
    for n in [1976, usize::MAX] {
        time_stage(&mut group, "shape_reject", &n.to_string(), || {
            AllocationCovarianceProvenance::check_shape(black_box(n), black_box(n))
                .expect_err("size rejection")
        });
    }
    group.finish();
}

criterion_group!(benches, bench_optimize, bench_allocation);
criterion_main!(benches);
