//! End-to-end `optimization::optimize` on a bond book.
//!
//! Valuation plus metric discovery dominate; the LP itself is secondary.
//! The fixture is a uniform fixed-coupon book so the timed path is the
//! optimizer workflow rather than mixed-instrument pricing.

use std::sync::Arc;

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::optimization::{
    MetricExpr, Objective, PerPositionMetric, PortfolioOptimizationProblem, optimize,
};
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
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
    group.sample_size(10);
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("as_of");
    let market = opt_market(as_of);
    let config = FinstackConfig::default();
    let objective = Objective::Maximize(MetricExpr::ValueWeightedAverage {
        metric: PerPositionMetric::Metric(MetricId::Ytm),
        filter: None,
    });

    for &n_positions in &[32_usize, 64] {
        let portfolio = bond_book(n_positions, as_of);
        let problem = PortfolioOptimizationProblem::new(portfolio, objective.clone());
        // Independent Street yield worksheet. T+1 Jan 2, 2025, ten
        // USNY-adjusted payments, 179/180 first coupon period, linear
        // DFs. The 2.5% bond has the highest yield on this rising curve
        // (dirty 105.03799761637305), with the next best at 1.45146%.
        // Long-only budget 1 has a unique vertex. Tolerances cover the
        // yield solve (decimal rate) and solver primal feasibility.
        let result = optimize(&problem, &market, &config).expect("optimization preflight");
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
        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{n_positions}bonds")),
            &n_positions,
            |b, _| {
                b.iter(|| {
                    optimize(
                        std::hint::black_box(&problem),
                        std::hint::black_box(&market),
                        std::hint::black_box(&config),
                    )
                    .expect("bench: optimize")
                });
            },
        );
    }
    group.finish();
}

criterion_group!(benches, bench_optimize);
criterion_main!(benches);
