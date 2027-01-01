//! Peak heap and allocation counts of the large `curve_fit_fit` cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-curve_fit
//! ```

use finstack_quant_curve_fit::fit;
use finstack_quant_test_utils::memory;

#[path = "support/fixtures.rs"]
mod fixtures;

use fixtures::{by_cohort, by_cohort_in, cohort_rows, ordered, pooled, pooled_rows};

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    memory::report(
        "fit_rows_squared/16000",
        || (pooled(8), pooled_rows(16_000, 0)),
        |(spec, data)| fit(spec, data).expect("fit"),
    );
    memory::report(
        "fit_joint_cohorts/joint_huber/40",
        || {
            (
                by_cohort_in("joint", "shared", 40, true),
                cohort_rows(40, 500),
            )
        },
        |(spec, data)| fit(spec, data).expect("fit"),
    );
    memory::report(
        "fit_constrained_cohorts/ordered_huber/20",
        || (ordered(20, true), cohort_rows(20, 500)),
        |(spec, data)| fit(spec, data).expect("fit"),
    );
    memory::report(
        "predict_rows/100000",
        || {
            let model = fit(&by_cohort(20, false), &cohort_rows(20, 500)).expect("fit");
            (model, cohort_rows(20, 5_000))
        },
        |(model, data)| model.predict(data).expect("predict"),
    );
}
