//! Contractual dates, publication, settlement and pending variance for equity and FX.

mod projection;
mod publication;
mod schedule;

pub use projection::{
    PendingVarianceInterval, PendingVarianceSummary, blend_realized_and_pending_variance,
    project_pending_close_to_close,
};
pub use publication::{
    VariancePayment, VariancePhase, VariancePublication, variance_cashflow_schedule,
    variance_period_cash,
};

pub use schedule::{
    MAX_VARIANCE_OBSERVATION_DATES, MAX_VARIANCE_REPLICATION_EVALS, OhlcHistory, OhlcSeriesIds,
    PreparedVarianceSchedule, ProjectionInterval, VarianceCalendar, VarianceObservationInput,
    VarianceTheta, check_replication_work_cap, evaluate_realized_variance, load_close_history,
    load_ohlc_history, validate_annualization_factor, validate_ohlc_terms,
    variance_observation_dates,
};
