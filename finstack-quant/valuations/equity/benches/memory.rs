//! Peak heap and allocation counts of the large equity cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-valuations-equity
//! ```

use finstack_quant_test_utils::memory;
use finstack_quant_valuations_core::instruments::Instrument;
use time::macros::date;

#[path = "../../benches/support/equity_mc.rs"]
mod equity_mc;
#[path = "support/exotics.rs"]
mod exotics;
#[path = "support/fund.rs"]
mod fund;
#[path = "support/variance_swap.rs"]
mod variance_swap;

use equity_mc::{as_of, create_mc_market};

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    memory::report(
        "variance_swap_pv/cap_1000000",
        || {
            let as_of = variance_swap::base_date();
            (
                variance_swap::variance_swap(date!(2025 - 01 - 02), date!(2025 - 07 - 01), as_of),
                variance_swap::variance_strip_market(8935),
                as_of,
            )
        },
        |(swap, market, as_of)| {
            swap.value(market, *as_of)
                .expect("Carr-Madan equity variance-swap PV")
        },
    );
    memory::report(
        "pe_fund_waterfall_complexity/full_clawback",
        || {
            fund::make_fund(
                fund::make_clawback_events(30),
                fund::full_waterfall_with_clawback(),
                false,
            )
        },
        |fund| fund.run_waterfall().expect("PE complexity waterfall"),
    );
    memory::report(
        "autocallable_mc_10_knots/2500",
        || (exotics::autocallable_note(2_500), create_mc_market(as_of())),
        |(note, market)| {
            note.value(market, as_of())
                .expect("autocallable Monte Carlo price")
        },
    );
    memory::report(
        "cliquet_option_mc/12resets",
        || {
            (
                exotics::make_cliquet(as_of(), 12),
                create_mc_market(as_of()),
            )
        },
        |(option, market)| {
            option
                .value(market, as_of())
                .expect("cliquet Monte Carlo price")
        },
    );
}
