//! Return-based, tail-risk, and rolling analytics on simple return series.
//!
//! [`sharpe`](crate::sharpe), [`sortino`](crate::sortino),
//! [`volatility`](crate::volatility), [`max_drawdown`](crate::max_drawdown),
//! [`CagrDayCount`], [`DatedSeries`], and [`RollingMetric`](crate::RollingMetric) are re-exported at the crate root;
//! the remaining functions are crate-internal building blocks for
//! [`crate::performance::Performance`].

pub(crate) mod return_based;
pub(crate) mod rolling;
mod tail_risk;

pub(crate) use return_based::CagrDayCount;
pub(crate) use return_based::{
    cagr, downside_deviation, gain_to_pain, geometric_mean, mean_return, mean_sample_sd,
    modified_sharpe, omega_ratio, validate_cagr_context, zero_denom_ratio,
};
pub(crate) use rolling::DatedSeries;
pub(crate) use rolling::{
    rolling_returns, rolling_sharpe_prevalidated, rolling_sortino, rolling_volatility,
};
pub(crate) use tail_risk::{
    cornish_fisher_quantile, expected_shortfall_validated, historical_tail_summary, kurtosis,
    parametric_var, skewness, tail_ratio, value_at_risk_validated,
};

#[cfg(test)]
mod tests;
