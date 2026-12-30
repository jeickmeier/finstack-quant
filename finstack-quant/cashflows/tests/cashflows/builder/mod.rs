//! Cashflow builder integration tests.
//!
//! This module contains tests for the cashflow builder, covering:
//!
//! - **amortization**: Notional and amortization spec validation
//! - **schedule**: Schedule generation, flow ordering, stub detection, outstanding tracking
//! - **credit_models**: PSA/SDA prepayment and default model published values
//! - **principal_events**: Principal event date validation

mod amortization;
mod compiler_regressions;
mod conventions;
mod coupons;
mod credit_models;
mod curve_shapes;
mod floating_rate;
mod overnight_replay;
mod principal_events;
mod rate_helpers;
mod roll_rule;
mod schedule;
mod sofr_calendar;
mod table;

fn zero_index_market(
    base: finstack_quant_core::dates::Date,
    id: &str,
) -> finstack_quant_core::market_data::context::MarketContext {
    use finstack_quant_core::{
        dates::DayCount,
        market_data::{context::MarketContext, term_structures::ForwardCurve},
    };
    MarketContext::new()
        .insert(ForwardCurve::flat(id, base, 0.0, DayCount::Act360).unwrap())
        .unwrap()
}
