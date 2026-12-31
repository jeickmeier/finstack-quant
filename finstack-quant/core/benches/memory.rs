//! Peak heap and allocation counts of large cases from the core suites.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-core
//! ```

use finstack_quant_core::canonical::to_canonical_bytes;
use finstack_quant_core::contract::{LoadLimits, parse_json_value};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::math::linalg::ledoit_wolf_shrinkage;
use finstack_quant_core::math::stats::ols;
use finstack_quant_test_utils::memory;
use time::Month;

#[path = "support/curves.rs"]
mod curves;
#[path = "support/factor_returns.rs"]
mod factor_returns;
#[path = "../tests/performance/context_bump_inputs.rs"]
mod inputs;
#[path = "support/market_state.rs"]
mod market_state;
#[path = "support/mixed_context.rs"]
mod mixed_context;
#[path = "support/regression.rs"]
mod regression;

use factor_returns::factor_returns;
use market_state::build_market_state;
use mixed_context::{build_context, mixed_context};
use regression::regression_sample;

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    let ref_date = Date::from_calendar_date(2025, Month::July, 2).expect("valid ref date");
    memory::report(
        "context_condition/64_curves",
        || build_context(64),
        |(ctx, _)| ctx.condition(ref_date).expect("condition"),
    );
    memory::report(
        "context_state_roundtrip/json_roundtrip/64_curves",
        || mixed_context(64),
        |ctx| {
            let state = MarketContextState::try_from(ctx).expect("to_state");
            let json = serde_json::to_string(&state).expect("serialize");
            let parsed: MarketContextState = serde_json::from_str(&json).expect("deserialize");
            MarketContext::try_from(parsed).expect("restore")
        },
    );
    memory::report(
        "canonical_bytes/large_market_128_curves",
        || build_market_state(128, 16),
        |state| to_canonical_bytes(state).expect("canonical state"),
    );
    memory::report(
        "contract_parse_json_value/large_market_128_curves",
        || {
            let state = build_market_state(128, 16);
            let bytes = to_canonical_bytes(&state).expect("canonical bytes");
            (bytes, LoadLimits::default())
        },
        |(bytes, limits)| parse_json_value(bytes, limits).expect("parse_json_value"),
    );
    memory::report(
        "ols/10000x10",
        || regression_sample(10_000, 10),
        |(x, y)| ols(x, 10_000, 10, y, true).expect("ols"),
    );
    memory::report(
        "ledoit_wolf_shrinkage/252x100",
        || factor_returns(252, 100),
        |obs| ledoit_wolf_shrinkage(obs, 252, 100).expect("ledoit_wolf_shrinkage"),
    );
}
