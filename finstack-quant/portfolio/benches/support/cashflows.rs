//! Mixed book with a cashflow schedule for each position, and its full ladder.

use crate::bench_common::{BookTerms, create_portfolio};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_portfolio::Portfolio;
use finstack_quant_portfolio::cashflows::{PortfolioCashflows, aggregate_full_cashflows};
use std::hint::black_box;
use time::macros::date;

/// Mixed book without options, which have no cashflow schedule. Its variance swaps have
/// fixed and wait for payment, so that their cash is known.
pub fn cashflow_book(num_positions: usize) -> Portfolio {
    create_portfolio(
        num_positions,
        &BookTerms {
            variance_start: date!(2024 - 12 - 30),
            variance_end: date!(2024 - 12 - 31),
            variance_payment: date!(2025 - 01 - 02),
            excluded: &["OPTION_", "SWAPTION_", "FXOPTION_", "CDSOPTION_"],
        },
    )
}

pub fn ladder(portfolio: &Portfolio, market: &MarketContext) -> PortfolioCashflows {
    aggregate_full_cashflows(
        black_box(portfolio),
        black_box(market),
        portfolio.as_of,
        true,
        &Default::default(),
    )
    .expect("cashflow ladder")
}
