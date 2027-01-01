//! Peak heap and allocation counts of large `analytics_scaling` cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-analytics
//! ```

use finstack_quant_analytics::Performance;
use finstack_quant_analytics::regression::constrained_least_squares;
use finstack_quant_core::dates::PeriodKind;
use finstack_quant_test_utils::memory;

#[path = "support/exposures.rs"]
mod exposures;
#[path = "support/fixtures.rs"]
mod fixtures;

use exposures::constrained_ls_inputs;
use fixtures::{perf_from_returns, perf_panel, returns_panel, synthetic_dates, synthetic_returns};

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    memory::report(
        "scaling_from_returns/2520",
        || (synthetic_dates(2_521), synthetic_returns(2_520, 3)),
        |(dates, returns)| {
            Performance::new(&returns_panel(
                dates.clone(),
                vec![returns.clone()],
                vec!["X".to_string()],
                None,
                PeriodKind::Daily,
            ))
            .expect("from_returns")
        },
    );
    memory::report(
        "scaling_rolling_risk/sharpe_w252/2520",
        || perf_from_returns(2_520, 17),
        |perf| perf.rolling_sharpe(0, 252, 0.02).expect("rolling Sharpe"),
    );
    memory::report(
        "scaling_rolling_greeks/2520",
        || perf_panel(2_520, 2, 17),
        |perf| perf.rolling_greeks(1, 63, 0.0).expect("rolling greeks"),
    );
    memory::report(
        "scaling_correlation_matrix/100",
        || perf_panel(1_000, 100, 31),
        |perf| {
            perf.correlation_matrix()
                .expect("valid common-sample correlation")
        },
    );
    memory::report(
        "scaling_constrained_least_squares/2000x8",
        || constrained_ls_inputs(2_000, 8),
        |(exposures, returns, weights)| {
            constrained_least_squares(exposures, 8, returns, weights).expect("full rank")
        },
    );
}
