//! Bayesian VAR priors, posterior simulation and identification.
//!
//! The law module constructs the training update, fit selects any calibrated
//! prior, and simulation generates parameter and predictive draws. Compare
//! [`crate::bvar()`] for holdout scoring and [`crate::tvp_var()`] for drifting
//! parameters. These models condition on different objects at the forecast origin.
mod fit;
mod law;
mod model;
mod simulation;

pub use fit::bayesian_var;
pub(crate) use law::minnesota_step;
pub use model::{
    BayesianVarCalibration, BayesianVarDraw, BayesianVarFit, BayesianVarMoments, BayesianVarPrior,
    BayesianVarSampler, BayesianVarSpec, BayesianVarStructural, BayesianVarSummary, MinnesotaPrior,
};
