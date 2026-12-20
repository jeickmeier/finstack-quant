//! Numerical contracts for rate conversions, root finding, least squares, interpolation,
//! integration, statistics, summation and correlation-matrix repair.

mod brent;
mod common;
mod compounding;
mod correlation;
mod deterministic_growth;
#[path = "../data/effective_rates.rs"]
mod effective_rates;
#[path = "../data/elementary.rs"]
mod elementary;
mod integration;
mod interp;
#[path = "../data/ratio_certificates.rs"]
mod risk_ratios;
mod solver;
mod solver_multi;
mod stats;
mod summation;
