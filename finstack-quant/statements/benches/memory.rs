//! Peak heap and allocation counts of the large bench cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-statements
//! ```

use finstack_quant_statements::evaluator::{Evaluator, MonteCarloConfig};
use finstack_quant_test_utils::memory;

#[path = "support/export.rs"]
mod export;
#[path = "support/models.rs"]
mod models;

use export::export_results;
use models::{build_large_lbo_model, build_mc_model, build_rolling_model};

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    memory::report("monte_carlo_scaling/1000", build_mc_model, |model| {
        let config = MonteCarloConfig::new(1_000, 42, model.nodes.keys().map(ToString::to_string));
        Evaluator::new()
            .evaluate_monte_carlo(model, &config, None)
            .expect("simulation")
    });
    memory::report(
        "rolling_window_scaling/long_history/120",
        || build_rolling_model(25, 120),
        |model| Evaluator::new().evaluate(model).expect("evaluation"),
    );
    memory::report(
        "large_lbo_model/evaluate/100x60",
        || build_large_lbo_model(100, 60),
        |model| Evaluator::new().evaluate(model).expect("evaluation"),
    );
    memory::report(
        "results_export/export_large_to_long_table",
        export_results,
        |results| results.to_table_long().expect("table"),
    );
}
