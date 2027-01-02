//! Peak heap and allocation counts of the large bench cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-scenarios
//! ```

use finstack_quant_scenarios::{ScenarioEngine, compose_scenarios};
use finstack_quant_test_utils::memory;

#[path = "support/fixtures.rs"]
mod fixtures;
#[path = "support/scaling.rs"]
mod scaling;

use fixtures::{Inputs, apply, compose_specs};
use scaling::{
    bond_inputs, bond_spread_shock, hierarchy_hazard_market, hierarchy_market, month_roll,
    par_cds_shock, rates_shock,
};

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    memory::report(
        "scaling_hierarchy_curves/128",
        || {
            (
                ScenarioEngine::default(),
                rates_shock(),
                Inputs::market(hierarchy_market(128)),
            )
        },
        |(engine, scenario, inputs)| apply(engine, scenario, inputs),
    );
    memory::report(
        "scaling_hierarchy_par_cds_10_knots/8",
        || {
            (
                ScenarioEngine::default(),
                par_cds_shock(),
                Inputs::market(hierarchy_hazard_market(8)),
            )
        },
        |(engine, scenario, inputs)| apply(engine, scenario, inputs),
    );
    memory::report(
        "scaling_instrument_spread/500",
        || {
            (
                ScenarioEngine::default(),
                bond_spread_shock(),
                bond_inputs(500, Some(0.0)),
            )
        },
        |(engine, scenario, inputs)| apply(engine, scenario, inputs),
    );
    memory::report(
        "scaling_time_roll_instruments/80",
        || {
            (
                ScenarioEngine::default(),
                month_roll(),
                bond_inputs(80, None),
            )
        },
        |(engine, scenario, inputs)| apply(engine, scenario, inputs),
    );
    memory::report(
        "scaling_compose/200",
        || compose_specs(200),
        |specs| compose_scenarios("composed", specs.clone()).expect("compose"),
    );
}
