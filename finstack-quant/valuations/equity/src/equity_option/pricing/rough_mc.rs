//! Fixed-budget rough equity estimates in position PV units.
use crate::equity_option::types::EquityOption;
use finstack_quant_core::dates::Date;
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_valuations_core::{
    instruments::{
        Instrument,
        pricing::monte_carlo::{attach_mc_diagnostics, check_mc_precision},
    },
    pricer::{ModelKey, PricingError},
    results::{MonteCarloValuationDetails, ValuationDetails, ValuationResult},
};

use finstack_quant_core::{
    Error,
    math::{MAX_WORKSPACE_BYTES, time_grid::TimeGrid},
};

pub(super) struct Run {
    pub seed: u64,
    pub groups: usize,
    pub parallel: bool,
    pub paired: bool,
    pub grid: TimeGrid,
}

pub(super) fn prepare(
    option: &EquityOption,
    t: f64,
    breaks: &[f64],
) -> finstack_quant_core::Result<Run> {
    let config = &option.instrument_pricing_overrides.model_config;
    let (Some(steps), Some(groups), Some(parallel), Some(paired), Some(budget), Some(scenario)) = (
        config.rough_steps,
        config.mc_paths,
        config.rough_use_parallel,
        config.mc_antithetic,
        config.rough_history_budget,
        config.mc_seed_scenario.as_deref(),
    ) else {
        return Err(Error::Validation("rough simulation requires rough_steps, mc_paths, rough_use_parallel, mc_antithetic, rough_history_budget and mc_seed_scenario".into()));
    };
    if scenario.trim().is_empty()
        || !(2..=10_000_000).contains(&groups)
        || !(1..=9_007_199_254_740_991).contains(&budget)
    {
        return Err(Error::Validation("rough simulation requires a seed scenario, 2 through 10000000 groups and a positive safe history budget".into()));
    }
    let triangular = |n: usize| (n as u128) * (n as u128 + 1) / 2;
    if steps == 0 || triangular(steps) > (MAX_WORKSPACE_BYTES / size_of::<f64>()) as u128 {
        return Err(Error::Validation(
            "rough simulation base grid exceeds kernel capacity or is empty".into(),
        ));
    }
    let grid = TimeGrid::uniform_with_required_times(t, steps, breaks)?;
    let n = grid.get_num_steps();
    // One triangular row (including the current cell), then one state update.
    // Counts are bounded by the grid workspace and the group limit above.
    let work = (triangular(n) + n as u128) * groups as u128 * if paired { 2 } else { 1 };
    if work > budget as u128 {
        return Err(Error::Validation(format!(
            "rough simulation requires {work} history visits and state updates, budget {budget}"
        )));
    }
    Ok(Run {
        seed: finstack_quant_models::monte_carlo::seed::derive_seed(&option.id, scenario),
        groups,
        parallel,
        paired,
        grid,
    })
}

pub(super) fn finish(
    option: &EquityOption,
    as_of: Date,
    key: ModelKey,
    seed: u64,
    time_grid: Vec<f64>,
    estimate: MoneyEstimate,
) -> Result<ValuationResult, PricingError> {
    let config = &option.instrument_pricing_overrides.model_config;
    check_mc_precision(&estimate, config.mc_target_ci_half_width)?;
    let mut result = ValuationResult::stamped(option.id(), as_of, estimate.mean);
    attach_mc_diagnostics(&mut result, &estimate)?;
    Ok(
        result.with_details(ValuationDetails::MonteCarlo(MonteCarloValuationDetails {
            model_key: key,
            standard_error: estimate.stderr,
            training_paths: 0,
            training_simulated_paths: 0,
            make_whole_training_paths: 0,
            make_whole_training_simulated_paths: 0,
            estimator_paths: estimate.num_paths,
            simulated_paths: estimate.num_simulated_paths,
            seed,
            time_grid,
            sampling: estimate.sampling,
        })),
    )
}
