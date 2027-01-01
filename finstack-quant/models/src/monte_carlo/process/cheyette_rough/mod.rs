//! Rough Cheyette paths carry the raw state `[x, y]` and project the
//! instantaneous short rate as x + phi(t). The frozen-amplitude scheme
//! compensates squared volatility with the sampled variance of the RL
//! driver. The supplied shift defines a scenario, without a bond fit or
//! any automatic discounting.
//!
//! # References
//!
//! - Cheyette, O. (1994). "Markov Representation of the Heath-Jarrow-Morton
//!   Model." Working paper. `docs/REFERENCES.md#jarrow-lando-turnbull-1997`
//! - Andersen, L. & Piterbarg, V. (2010). *Interest Rate Modeling*, Volume II,
//!   Chapter 12 (Cheyette / quasi-Gaussian models). `docs/REFERENCES.md#andersen-piterbarg-interest-rate-modeling`
//! - Bayer, C., Friz, P. & Gatheral, J. (2016). "Pricing under rough
//!   volatility." *Quantitative Finance*, 16(6), 887–904. `docs/REFERENCES.md#bayer-friz-gatheral-2016`
//! - Gatheral, J., Jaisson, T. & Rosenbaum, M. (2018). "Volatility is rough."
//!   *Quantitative Finance*, 18(6), 933–949. `docs/REFERENCES.md#gatheral-jaisson-rosenbaum-2018`
//!
//! # Examples
//!
//! ```
//! use finstack_quant_models::monte_carlo::process::cheyette_rough::{
//!     BaseVolatility, CheyetteRoughVolProcess, CheyetteRoughVolParams,
//! };
//! use finstack_quant_models::monte_carlo::traits::StochasticProcess;
//! use finstack_quant_core::math::fractional::HurstExponent;
//!
//! let params = CheyetteRoughVolParams::new(
//!     0.03,                                       // κ = 3% mean reversion
//!     BaseVolatility::flat(0.005).unwrap(),  // σ₀ = 50bps base vol
//!     HurstExponent::new(0.1).unwrap(),            // H = 0.1 (rough)
//!     1.5,                                         // η = vol-of-vol
//!     -0.3,                                        // ρ = rate-vol correlation
//!     &[(0.0, 0.02), (5.0, 0.025), (30.0, 0.03)], // φ(t) = f(0, t) curve
//! )
//! .unwrap();
//!
//! let process = CheyetteRoughVolProcess::new(params);
//! assert_eq!(process.dim(), 2);
//! assert_eq!(process.num_factors(), 3);
//! ```

mod base_volatility;
mod process;
#[cfg(test)]
mod tests;

pub use base_volatility::BaseVolatility;
pub use process::{CheyetteRoughVolParams, CheyetteRoughVolProcess};
