//! Peak heap and allocation counts of the large fixed-income cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-valuations-fixed-income
//! ```

use finstack_quant_test_utils::memory;
use finstack_quant_valuations_core::instruments::{GreekBumps, Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::bond::pricing::merton_mc::MertonMcEngine;
use finstack_quant_valuations_fixed_income::convertible::calculate_convertible_greeks;
use finstack_quant_valuations_fixed_income::mbs_passthrough::AgencyProgram;

#[path = "support/bond.rs"]
mod bond;
#[path = "support/convertible.rs"]
mod convertible;
#[path = "../../benches/support/discount.rs"]
mod discount;
#[path = "support/fi_misc.rs"]
mod fi_misc;
#[path = "support/merton.rs"]
mod merton;

use convertible::{
    DIV_YIELD, SPOT_PRICE, VOL_STANDARD, base_date, create_market_context,
    create_standard_convertible, with_tree_steps,
};

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    memory::report(
        "agency_mbs_oas_scaling_10_knots/paths_8192_months_360",
        || fi_misc::mbs_oas(8192, 360, AgencyProgram::Fnma, None, false, false),
        |(mbs, market, as_of)| {
            mbs.price_with_metrics(market, *as_of, &[MetricId::Oas], PricingOptions::default())
                .expect("MBS OAS")
        },
    );
    memory::report(
        "bond_stochastic_hazard_lsmc_10_knots/fixed_daily_call_10Y_64paths",
        || {
            (
                bond::create_stochastic_hazard_callable(10, false, 64),
                bond::create_hazard_market(),
            )
        },
        |(bond, market)| {
            bond.value(market, bond::AS_OF)
                .expect("stochastic hazard bond")
        },
    );
    memory::report(
        "convertible_greeks_10_knots/100steps",
        || {
            (
                with_tree_steps(create_standard_convertible(), 100),
                create_market_context(SPOT_PRICE, VOL_STANDARD, DIV_YIELD),
            )
        },
        |(bond, market)| {
            calculate_convertible_greeks(bond, market, GreekBumps::default(), base_date())
                .expect("convertible Greeks")
        },
    );
    memory::report(
        "merton_mc_antithetic/antithetic_off",
        || (merton::pik_config(), merton::mc_run(10_000, false)),
        |(config, run)| {
            MertonMcEngine::price(100.0, 0.08, 5.0, 2, config, run, 0.04).expect("Merton MC price")
        },
    );
    memory::report(
        "revolving_credit_mc/3Y_512_paths",
        || {
            (
                fi_misc::stochastic_revolver(),
                fi_misc::revolving_credit_market(),
            )
        },
        |(facility, market)| {
            facility
                .value(market, fi_misc::AS_OF)
                .expect("revolving_credit_mc")
        },
    );
}
