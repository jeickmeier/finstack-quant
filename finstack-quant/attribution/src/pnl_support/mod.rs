//! Shared P&L endpoint, execution-policy, sensitivity-step, and carry primitives.

mod carry;
mod endpoints;
mod horizon;
#[cfg(test)]
mod tests;

pub(crate) use carry::{
    TotalReturnCarryInputs, apply_simulated_carry, apply_total_return_carry, apply_window_carry,
    frozen_market_at_horizon, opening_rolled_to, reanchor_surface_clock,
    should_reanchor_vol_clocks, total_return_carry_inputs, with_window_theta,
};
pub(crate) use endpoints::{
    FactorWorking, InstrumentFactorUse, attribution_dependencies, compute_pnl, compute_pnl_with_fx,
    endpoint_values, factor_money_or_invalid, finalize_attribution, instrument_at_t0, map_policy,
    measured_unless_missing, money_or_zero, rate_forwards, recorded_instrument, seed_attribution,
    sensitivity_step, stamp_endpoints, stamp_fx_policy, try_map_policy, uniform_vol_surface_shift,
    validate_attribution_period, volatility_expiry_times,
};
pub(crate) use horizon::{HorizonWindow, book_realized_period_cash};
