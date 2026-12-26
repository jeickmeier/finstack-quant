//! Python bindings for the `finstack-quant-models` crate.
//!
//! Exposes path simulation for the built-in processes (Markov diffusions, the
//! LIBOR market model and the rough-volatility models) and canonical
//! European, Asian, LSMC, Heston, and Greek workflows; closed-form
//! Black-Scholes references live at `finstack_quant.models`. `simulate_paths`
//! selects a process and discretization scheme by spec; the process,
//! discretization, RNG, and payoff types themselves remain Rust-only.
//!
//! Simulated paths retain at most 100,000 random streams and 64 million scalar
//! values across paths and shared time grids. LSMC accepts at most 10 million independent
//! paths and 100,000 steps; each pricing pass limits retained spots to 64 million
//! values, including time zero and antithetic partners.

mod engine;
mod greeks;
mod pricers;
pub(crate) mod results;

use crate::bindings::pydoc::pydoc;
use pyo3::prelude::*;

/// Register the `finstack_quant.models.monte_carlo` submodule.
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::bindings::module_utils::register_submodule(
        parent,
        "monte_carlo",
        pydoc!("finstack_quant.models.monte_carlo", "__module__"),
        &[
            "Estimate",
            "EuropeanPricer",
            "ExerciseBoundaryPoint",
            "FiniteDiffEstimate",
            "LrmGreeks",
            "LsmcPricer",
            "LsmcResult",
            "MoneyEstimate",
            "MonteCarloResult",
            "PathDependentPricer",
            "PathSummary",
            "estimate_panel",
            "finite_diff_delta",
            "finite_diff_gamma",
            "price_heston",
            "simulate_paths",
            "strong_error_table",
        ],
        |m| {
            results::register(m)?;
            engine::register(m)?;
            pricers::register(m)?;
            greeks::register(m)?;
            Ok(())
        },
    )
}
