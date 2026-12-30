//! Training-initialized VARs with drifting coefficients and stochastic covariance.
//!
//! States are smoothed across post-training rows. The response at a date
//! holds its dynamics fixed, while future trajectories advance all enabled
//! random walks. Use [`crate::bayesian_var()`] for constant parameters.
mod fit;
mod innovations;
mod report;
mod states;
mod types;

pub use fit::tvp_var;
pub use types::{
    TvpDrift, TvpResponse, TvpStability, TvpVarDraw, TvpVarFit, TvpVarSpec, TvpVolatility,
};
