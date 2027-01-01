//! Peak heap and allocation counts of the large calibration cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-calibration
//! ```

#[path = "support/cds.rs"]
mod cds;
#[path = "support/cds_replay.rs"]
mod cds_replay;
#[path = "support/credit_plans.rs"]
mod credit_plans;
#[path = "support/discount.rs"]
mod discount;
#[path = "support/forward_plan.rs"]
mod forward_plan;
#[path = "support/fra_quotes.rs"]
mod fra_quotes;
#[path = "support/global_plan.rs"]
mod global_plan;
#[path = "support/ois_quotes.rs"]
mod ois_quotes;
#[path = "support/plan.rs"]
mod plan;
#[path = "support/prior.rs"]
mod prior;
#[path = "support/usd_strip.rs"]
mod usd_strip;

use cds_replay::DiscountReplay;
use finstack_quant_test_utils::memory;
use plan::calibrate;

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    memory::report(
        "calibration_discount_then_forward_steps/22_12",
        || forward_plan::discount_then_forward_plan(22, 12),
        calibrate,
    );
    memory::report(
        "global_discount_curve/numeric_jac/22",
        || global_plan::discount_plan(22, global_plan::NUMERICAL),
        calibrate,
    );
    memory::report(
        "calibration_base_correlation_full_plan_5_knots",
        credit_plans::base_correlation_plan,
        calibrate,
    );
    memory::report(
        "credit_vol/10x21",
        credit_plans::credit_vol_10x21,
        calibrate,
    );
    memory::report(
        "cds_dependency_replay_10_knots/shared_recipe",
        || DiscountReplay::new(true),
        |replay| replay.price(true),
    );
}
