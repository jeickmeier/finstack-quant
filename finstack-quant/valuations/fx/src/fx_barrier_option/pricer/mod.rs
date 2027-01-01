//! FX barrier option pricers (Monte Carlo and analytical).

mod analytical;
mod mc;
mod state;
#[cfg(test)]
mod tests;

pub(crate) use analytical::FxBarrierOptionAnalyticalPricer;
pub(crate) use mc::FxBarrierOptionMcPricer;
pub(crate) use mc::compute_pv;
#[cfg(test)]
use state::collect_fx_barrier_inputs;
use state::{
    BarrierState, FxBarrierLiveInputs, barrier_pricing_context, barrier_state,
    validate_monitoring_state,
};
pub(crate) use state::{cash_fx_rate, input_request, resolve_expiry_fixing, resolve_fx_spot};
