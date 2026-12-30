//! Bayesian VAR priors, posterior simulation and identification.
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
