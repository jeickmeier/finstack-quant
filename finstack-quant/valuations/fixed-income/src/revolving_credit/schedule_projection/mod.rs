//! Schedule construction and floating-rate projection for revolving credit facilities.

mod schedule;
#[cfg(test)]
mod tests;

pub(crate) use schedule::{
    RevolverFloatingProjection, apply_draw_repay_event, build_observation_dates,
    build_payment_dates, build_payment_periods, build_payment_periods_to, build_reset_dates,
    build_reset_dates_to, fixed_rate_at, floating_fixing_date, floating_params_at, index_basis_at,
    principal_date, project_revolver_floating_rate, resolve_fixings,
    resolved_overnight_compounding, resolved_overnight_compounding_for_index,
};
