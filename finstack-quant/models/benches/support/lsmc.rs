//! A one-year put with monthly exercise, priced by least-squares Monte Carlo.

use finstack_quant_core::currency::Currency;
use finstack_quant_models::monte_carlo::pricer::lsmc::{LsmcPricer, LsmcSettings};
use finstack_quant_models::monte_carlo::simulate::TimeGridSpec;
use finstack_quant_models::types::{OptionMarketParams, OptionType};

/// Serial pricer with `estimators` antithetic pairs in each of its two stages.
pub(crate) fn bermudan_pricer(estimators: usize) -> LsmcPricer {
    LsmcPricer::new(LsmcSettings {
        training_paths: estimators,
        num_paths: estimators,
        use_parallel: false,
        basis_degree: 2,
        ..LsmcSettings::new(
            TimeGridSpec::Uniform {
                expiry: 1.0,
                num_steps: 12,
            },
            false,
            Currency::USD,
        )
    })
    .expect("monthly Bermudan grid")
}

pub(crate) fn atm_put() -> OptionMarketParams {
    OptionMarketParams {
        spot: 100.0,
        strike: 100.0,
        rate: 0.05,
        dividend_yield: 0.02,
        volatility: 0.20,
        time_to_expiry: 1.0,
        option_type: OptionType::Put,
    }
}
