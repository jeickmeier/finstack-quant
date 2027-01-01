//! Peak heap and allocation counts of the large bench cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-portfolio
//! ```

use finstack_quant_core::config::FinstackConfig;
use finstack_quant_portfolio::metrics::aggregate_metrics;
use finstack_quant_portfolio::optimization::optimize;
use finstack_quant_portfolio::sensitivity::compute_pnl_profiles;
use finstack_quant_portfolio::valuation::value_portfolio;
use finstack_quant_test_utils::memory;
use time::macros::date;

#[path = "bench_common.rs"]
mod bench_common;
#[path = "support/cashflows.rs"]
mod cashflows;
#[path = "support/optimization.rs"]
mod optimization;
#[path = "support/options.rs"]
mod options;
#[path = "support/qualified.rs"]
mod qualified;
#[path = "support/repricing.rs"]
mod repricing;

use bench_common::{BookTerms, create_market_context, create_portfolio};
use cashflows::{cashflow_book, ladder};
use optimization::{opt_market, yield_problem};
use options::only;
use qualified::qualified_valuation;
use repricing::{bench_portfolio, repricing_factors, repricing_instruments, repricing_market};

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    let config = FinstackConfig::default();
    memory::report(
        "portfolio_pv_scaling/3000pos",
        || {
            (
                create_portfolio(3_000, &BookTerms::default()),
                create_market_context(),
                only(&[]),
            )
        },
        |(book, market, options)| {
            value_portfolio(book, market, &config, options).expect("portfolio valuation")
        },
    );
    memory::report(
        "portfolio_metrics_qualified/3000pos",
        || qualified_valuation(3_000),
        |valuation| aggregate_metrics(valuation).expect("metric aggregation"),
    );
    memory::report(
        "portfolio_cashflows_full/231pos",
        || (cashflow_book(250), create_market_context()),
        |(book, market)| ladder(book, market),
    );
    memory::report(
        "full_repricing_pnl_profiles/compute_pnl_profiles/1024p_x_24f",
        || {
            let as_of = date!(2025 - 01 - 01);
            (
                bench_portfolio(repricing_instruments(1_024), as_of),
                repricing_factors(24),
                repricing_market(as_of),
                as_of,
            )
        },
        |(book, factors, market, as_of)| {
            compute_pnl_profiles(
                book,
                factors,
                market,
                *as_of,
                Some(finstack_quant_factor::BumpSizeConfig {
                    rates_bp: Some(1.0),
                    ..Default::default()
                }),
                Some(5),
            )
            .expect("P&L profiles")
        },
    );
    memory::report(
        "portfolio_optimization/64bonds",
        || (yield_problem(64), opt_market()),
        |(problem, market)| optimize(problem, market, &config).expect("optimize"),
    );
}
