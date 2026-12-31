//! Peak heap and allocation counts of the large model cases.
//!
//! Each case has the id and the input of the timed case.
//!
//! ```sh
//! mise run rust-bench-memory -- finstack-quant-models
//! ```

#[path = "support/lsmc.rs"]
mod lsmc;
#[path = "support/path_matrix.rs"]
mod path_matrix;
#[path = "support/portfolio_loss.rs"]
mod portfolio_loss;
#[path = "support/rates_credit.rs"]
mod rates_credit;
#[path = "support/ratings.rs"]
mod ratings;

use finstack_quant_models::correlation::simulate_portfolio_loss;
use finstack_quant_models::credit::migration::MigrationSimulator;
use finstack_quant_models::monte_carlo::simulate::simulate_paths;
use finstack_quant_models::trees::two_factor_rates_credit::RatesCreditTree;
use finstack_quant_test_utils::memory;

#[global_allocator]
static ALLOC: memory::Alloc = memory::Alloc;

fn main() {
    memory::report(
        "mc_simulate_paths/gbm_5000x100",
        path_matrix::gbm_5000x100,
        |spec| simulate_paths(spec).expect("simulated paths"),
    );
    memory::report(
        "scaling_lsmc_estimators/5000_per_stage_20000_physical_paths",
        || (lsmc::bermudan_pricer(5_000), lsmc::atm_put()),
        |(pricer, market)| {
            pricer
                .price_american(market)
                .expect("LSMC pricing")
                .estimate
        },
    );
    memory::report(
        "migration/simulate_1000_paths_from_middle/22",
        || {
            MigrationSimulator::new(ratings::build_generator(22), ratings::HORIZON)
                .expect("valid simulator")
        },
        |sim| {
            sim.simulate(
                (22 - 1) / 2,
                ratings::RECORDED_PATHS,
                42,
                0,
                ratings::WORK_BUDGET,
            )
            .expect("valid initial state")
        },
    );
    memory::report(
        "rates_credit_2f_tree/calibrate_100_steps",
        || {
            (
                rates_credit::rates_credit_config(100),
                rates_credit::rates_credit_targets(100),
            )
        },
        |(config, targets)| {
            let mut tree = RatesCreditTree::new(config.clone());
            tree.calibrate(targets).expect("2F calibrate");
            tree
        },
    );
    memory::report(
        "portfolio_loss_mc/125x5000_gaussian_parallel",
        || {
            (
                portfolio_loss::build_portfolio_exposures(),
                portfolio_loss::gaussian_loss_config(),
            )
        },
        |(exposures, config)| {
            simulate_portfolio_loss(exposures, config, None).expect("portfolio loss")
        },
    );
}
