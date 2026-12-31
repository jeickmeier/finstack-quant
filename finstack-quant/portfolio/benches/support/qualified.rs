//! A book that reports a distinct spread risk key for each bond.

use crate::bench_common::{base_date, create_market_context};
use finstack_quant_core::config::FinstackConfig;
use finstack_quant_core::{currency::Currency, math::Compounding, money::Money};
use finstack_quant_portfolio::valuation::{
    PortfolioValuation, PortfolioValuationOptions, RequestedMetrics, value_portfolio,
};
use finstack_quant_portfolio::{
    Portfolio,
    position::{Position, PositionUnit},
    types::Entity,
};
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::metrics::MetricId;
use std::sync::Arc;
use time::macros::date;

/// One-year zeros, alternating between a USD and a EUR fund.
fn zero_coupon_book(count: usize) -> Portfolio {
    let mut builder = Portfolio::builder("QUALIFIED")
        .base_currency(Currency::USD)
        .as_of(base_date())
        .entity(Entity::new("DOMESTIC"))
        .entity(Entity::new("FOREIGN"));
    for i in 0..count {
        let (ccy, curve, fund) = if i % 2 == 0 {
            (Currency::USD, "USD-OIS", "DOMESTIC")
        } else {
            (Currency::EUR, "EUR-OIS", "FOREIGN")
        };
        let id = format!("B{i}");
        let bond = Bond::zero_coupon(
            id.clone(),
            Money::from((100_000_i64, ccy)),
            base_date(),
            date!(2026 - 01 - 01),
            Compounding::Continuous,
            curve,
        )
        .expect("one-year zero");
        builder = builder.position(
            Position::new(
                format!("P{i}"),
                fund,
                id,
                Arc::new(bond),
                1.0,
                PositionUnit::Units,
            )
            .expect("holding"),
        );
    }
    builder.build().expect("qualified book")
}

/// `count` one-year zeros, valued with spread risk.
pub fn qualified_valuation(count: usize) -> PortfolioValuation {
    value_portfolio(
        &zero_coupon_book(count),
        &create_market_context(),
        &FinstackConfig::default(),
        &PortfolioValuationOptions {
            strict_risk: true,
            metrics: RequestedMetrics::Only(vec![MetricId::Cs01]),
        },
    )
    .expect("spread risk")
}
