//! Path simulation for the Monte Carlo processes behind one data-driven entry point.
//!
//! [`McEngine`](crate::monte_carlo::engine::McEngine) is generic over the
//! process and the discretization scheme, so a host language cannot name the
//! pair it wants. [`simulate_paths`] closes that gap: a [`ProcessSpec`] and a
//! [`SchemeSpec`] select the concrete pair inside Rust, and the result is a
//! compact [`PathSummary`] holding every simulated state on a shared time grid.
//!
//! # Conventions
//!
//! - Rates, yields and volatilities are annualized decimals; times are year
//!   fractions measured from the simulation start.
//! - Correlation matrices are row-major `n x n` with unit diagonal.
//! - Path `p` (zero-based, before antithetic mirroring) draws from the Philox
//!   substream `p` of the root `seed`, so the output does not depend on thread
//!   count or on how many paths are requested.
//!
//! # Supported pairs
//!
//! Each request names exactly one transition. GBM (single, dividend or
//! multiasset), Brownian, multi-OU and Hull–White use `exact`. CIR and
//! CIR++ use `qe`, Heston `qe_m`, Schwartz–Smith `exact_schwartz_smith`,
//! local volatility `log_euler` and LMM `lmm_predictor_corrector`. The
//! rough processes own their chronological driver and use
//! `rough_bergomi_euler`, `rough_heston_hybrid` or
//! `cheyette_rough_frozen_amplitude`.
//!
//! # References
//!
//! - Monte Carlo path simulation and antithetic variates:
//!   `docs/REFERENCES.md#glasserman-2004-monte-carlo`
//! - Quadratic-exponential scheme: `docs/REFERENCES.md#andersen-2008-heston-qe`
//! - Full-truncation Euler: `docs/REFERENCES.md#lord-koekkoek-vandijk-2010`
//! - Schwartz-Smith exact transition: `docs/REFERENCES.md#schwartz-smith-2000`
//! - LIBOR market model: `docs/REFERENCES.md#andersen-piterbarg-interest-rate-modeling`
//! - Rough Bergomi: `docs/REFERENCES.md#bayer-friz-gatheral-2016`
//! - Hybrid scheme for the Volterra driver:
//!   `docs/REFERENCES.md#bennedsen-lunde-pakkanen-2017`

mod runner;
mod spec;
mod statistics;
#[cfg(test)]
mod tests;

pub use runner::simulate_paths;
pub(crate) use spec::MAX_STORED_VALUES;
pub use spec::{PathSimulationSpec, PathSummary, ProcessSpec, SchemeSpec, TimeGridSpec};
pub use statistics::{PathGrid, path_statistics};
