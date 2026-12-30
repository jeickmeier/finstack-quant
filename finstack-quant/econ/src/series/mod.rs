//! Time-series models, lag diagnostics, transformations and principal components.
//! Most estimators take complete, consecutive histories. A correlogram can
//! use explicit integer lags across gaps, while Kalman models advance on
//! each date and condition on the measurements available for that date.

pub(crate) mod adf;
pub(crate) mod arima;
pub(crate) mod correlogram;
pub(crate) mod hp;
pub(crate) mod metric;
pub(crate) mod pca;
pub(crate) mod reversion;
pub(crate) mod sharpe;
pub(crate) mod spectrum;
pub(crate) mod state_space;
pub(crate) mod transform;
pub(crate) mod var;
