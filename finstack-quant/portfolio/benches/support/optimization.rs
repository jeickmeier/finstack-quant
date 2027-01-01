//! Bond book, market and yield objective of the optimizer benches.

use std::sync::Arc;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::optimization::{
    MetricExpr, Objective, PerPositionMetric, PortfolioOptimizationProblem,
};
use finstack_quant_portfolio::position::{Position, PositionUnit};
use finstack_quant_portfolio::types::Entity;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

const AS_OF: Date = date!(2025 - 01 - 01);

pub fn opt_market() -> MarketContext {
    let curve = DiscountCurve::builder("USD")
        .base_date(AS_OF)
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

fn bond_book(n_positions: usize) -> Portfolio {
    let issue = AS_OF;
    let maturity = date!(2030 - 01 - 01);
    let mut builder = Portfolio::builder("OPT_BENCH")
        .base_currency(Currency::USD)
        .as_of(AS_OF)
        .entity(Entity::new("FUND_A"));

    for index in 0..n_positions {
        let coupon = if index == 0 {
            0.025
        } else {
            [0.03, 0.035, 0.04, 0.045, 0.05, 0.055][index % 6]
        };
        let bond = Bond::builder()
            .id(format!("BOND_{index:03}").into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(issue)
            .maturity(maturity)
            .cashflow_spec(
                finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::fixed(
                    coupon,
                    finstack_quant_core::dates::Tenor::semi_annual(),
                    finstack_quant_core::dates::DayCount::Thirty360,
                )
                .expect("valid fixed spec"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD".into())
            .settlement_convention(
                finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                    settlement_days: 1,
                    settlement_calendar_id: Some("usny".into()),
                    ..Default::default()
                },
            )
            .build()
            .expect("bench: bond")
            .with_stub(finstack_quant_core::dates::StubKind::ShortFront)
            .expect("bench: stub");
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

/// Maximize the value-weighted yield of a book of `n_positions` bonds.
pub fn yield_problem(n_positions: usize) -> PortfolioOptimizationProblem {
    PortfolioOptimizationProblem::new(
        bond_book(n_positions),
        Objective::Maximize(MetricExpr::ValueWeightedAverage {
            metric: PerPositionMetric::Metric(MetricId::Ytm),
            filter: None,
        }),
    )
}
