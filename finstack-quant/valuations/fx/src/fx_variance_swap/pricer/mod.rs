//! Pricing and observation helpers for FX variance swaps.

mod engine;
mod replication;
#[cfg(test)]
mod tests;

pub(crate) use engine::{
    annualization_factor, compute_pv, expected_variance, observation_dates,
    partial_realized_variance, realized_fraction_by_observations,
};
use engine::{load_close_history_for_schedule, prepare_schedule};
pub(crate) use replication::remaining_forward_variance;
