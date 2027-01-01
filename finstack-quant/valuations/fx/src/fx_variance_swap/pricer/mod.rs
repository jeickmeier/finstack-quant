//! Pricing and observation helpers for FX variance swaps.

mod engine;
mod replication;
#[cfg(test)]
mod tests;

use engine::load_close_history_for_schedule;
pub(crate) use engine::prepare_schedule;
pub(crate) use engine::{
    annualization_factor, compute_pv, compute_pv_raw, expected_variance, observation_dates,
    outstanding_cash, partial_realized_variance, payment_factor, qualified_schedule,
    validate_history,
};
pub(crate) use replication::{remaining_forward_variance, require_live_basis};
