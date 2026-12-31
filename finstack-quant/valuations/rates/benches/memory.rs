//! Peak heap and allocation counts of the large rates cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-valuations-rates
//! ```

use finstack_quant_test_utils::memory;
use finstack_quant_valuations_core::pricer::Pricer;
use time::macros::date;

#[path = "support/bermudan.rs"]
mod bermudan;

use bermudan::{build_market, build_swaption, lsmc_pricer};

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    let as_of = date!(2025 - 01 - 01);
    for (case, base_steps) in [
        ("mc_bermudan_lsmc/50000", None),
        ("mc_bermudan_lsmc_axes/paths_50000/base_128", Some(128)),
    ] {
        memory::report(
            case,
            || {
                (
                    build_swaption(as_of),
                    build_market(as_of),
                    lsmc_pricer(50_000, base_steps),
                )
            },
            |(swaption, market, pricer)| {
                pricer
                    .price_dyn(swaption, market, as_of)
                    .expect("lsmc price")
            },
        );
    }
}
