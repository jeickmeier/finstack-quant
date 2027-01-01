//! Peak heap and allocation counts of the large bench cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-attribution
//! ```

use finstack_quant_attribution::{ReturnContributionSpec, attribute_return_contribution};
use finstack_quant_test_utils::memory;

#[path = "support/credit.rs"]
mod credit;
#[path = "support/fixtures.rs"]
mod fixtures;

use credit::{CreditFixture, run_attribution_with_credit_model};
use fixtures::return_contribution_spec;

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    memory::report(
        "attribution_credit/parallel_with_credit_model/200",
        || CreditFixture::new(200),
        run_attribution_with_credit_model,
    );
    memory::report(
        "return_contribution/brinson/10000",
        || return_contribution_spec(10_000, true),
        |spec| attribute_return_contribution(spec).expect("contributions"),
    );
    memory::report(
        "attribution_hot_paths/return_contribution_json_1k",
        || serde_json::to_string(&return_contribution_spec(1_000, false)).expect("request JSON"),
        |request| {
            let spec: ReturnContributionSpec = serde_json::from_str(request).expect("decode");
            let result = attribute_return_contribution(&spec).expect("contributions");
            serde_json::to_string(&result).expect("encode")
        },
    );
}
