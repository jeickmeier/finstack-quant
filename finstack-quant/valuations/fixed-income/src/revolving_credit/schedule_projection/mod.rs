//! Schedule construction and floating-rate projection for revolving credit facilities.

mod schedule;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use schedule::build_observation_dates;
pub(crate) use schedule::{
    OvernightParentAccrual, RevolverOvernightProjection, accrual_context, apply_draw_repay_event,
    build_payment_periods, build_payment_periods_to, build_refined_observation_dates,
    build_reset_dates, fixed_rate_at, floating_fixing_date, floating_params_at,
    project_revolver_overnight_rate, project_term_index, project_term_index_interval,
    resolve_fixings, resolved_overnight_compounding,
};
