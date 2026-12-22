//! Bond metrics calculator tests.
//!
//! Comprehensive tests for all bond metrics calculators organized by category:
//!
//! - `accrued`: Accrued interest calculation
//! - `prices`: Clean and dirty price
//! - `quote_face`: Principal a price per 100 applies to
//! - `ytm`: Yield to maturity
//! - `duration`: Macaulay and modified duration
//! - `convexity`: Bond convexity
//! - `spreads`: Z-spread and I-spread
//! - `g_spread`: Yield over a named government curve
//! - `asw`: Asset swap spreads (par, market, forward variants)
//! - `dm`: Discount margin for FRNs
//! - `cs01`: Credit spread sensitivity
//! - `spread_duration`: CS01 normalized to years
//! - `oas`: Option-adjusted spread
//! - `ytw`: Yield to worst
//! - `theta`: Time decay
//!
//! Note: DV01 tests are consolidated in `tests/metrics/tests/dv01.rs` which provides
//! comprehensive coverage across Bond, IRS, and Deposit instruments.

mod accrued;
mod asw;
mod breakeven_ladder;
mod bucketed_dv01;
mod convexity;
mod dm;
mod duration;
mod g_spread;
mod japanese_simple_yield;
mod moosmuller_ytm;
mod oas;
mod oas_live_option;
mod oas_whole_spread;
mod prices;
mod quote_engine;
mod quote_face;
mod quote_set;
mod spreads;
mod theta;
mod wal;
mod workout_ladder;
mod xirr;
mod ytm;
mod ytw;

fn sofr_3m_fixing(
    on: finstack_quant_core::dates::Date,
    rate: f64,
) -> finstack_quant_core::market_data::scalars::ScalarTimeSeries {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };

    ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![(on, rate)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .expect("observed three-month term SOFR")
}
