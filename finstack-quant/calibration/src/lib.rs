//! Calibration framework — the canonical path to build a `MarketContext` from
//! raw market quotes.
//!
//! # Building a MarketContext from quotes
//!
//! The supported workflow is JSON-in / `MarketContext`-out:
//!
//! ```rust
//! use finstack_quant_calibration::api::{engine, schema::CalibrationEnvelope};
//! use finstack_quant_core::market_data::context::MarketContext;
//!
//! # let envelope_json = include_str!("../examples/market_bootstrap/01_usd_discount.json");
//! let envelope: CalibrationEnvelope =
//!     serde_json::from_str(envelope_json).expect("parse envelope");
//! let result = engine::calibrate(&envelope).expect("calibration succeeded");
//! let market = MarketContext::try_from(result.result.final_market)
//!     .expect("rehydrate market");
//! let discount = market.get_discount("USD-OIS").expect("discount curve");
//! // May 12 spot to June 12, ACT/360 at 5.25%. Log-linear interpolation
//! // back to May 8 gives a 35-day discount. Allow bootstrap residual noise.
//! let df = discount.df_on_date(time::macros::date!(2026-06-12)).expect("June discount");
//! assert!((df - 0.9949202818482888).abs() < 1e-8);
//! ```
//!
//! Python's `finstack_quant.calibration.calibrate(json)` returns a
//! `CalibrationResultEnvelope` wrapper with `.market`, `.report`, and per-step
//! residual access. JavaScript's `calibration.calibrate(envelope)` returns the
//! plain result envelope, including `result.final_market` and `result.step_reports`.
//!
//! See `finstack-quant/calibration/examples/market_bootstrap/` for canonical envelope JSON examples
//! covering discount curves, hazard curves layered on snapshot inputs in `market_data`,
//! and FX matrices supplied as snapshot data.
//!
//! # Two-track envelope structure
//!
//! A `CalibrationEnvelope` carries quotes in two complementary places:
//!
//! - **Track A — bootstrapping (`plan.quote_sets` + `plan.steps`).** Quotes that drive a
//!   solver — rates, CDS, swaptions, vols, tranche spreads, etc. Each `step` reads its
//!   `quote_set` and produces a curve or surface added to the in-progress context.
//!   Step kinds: `discount`, `forward`, `hazard`, `inflation`, `vol_surface`,
//!   `swaption_vol`, `base_correlation`, `student_t`, `hull_white`, `cap_floor_hull_white`,
//!   `svi_surface`, `xccy_basis`, `parametric`.
//! - **Track B — snapshot data (`market_data` entries).** FX matrices, bond prices, equity
//!   spot prices, and dividend schedules are not bootstrapped today — they are supplied
//!   as materialized state via `fx_spot`, `price`, and `dividend_schedule` entries in
//!   `market_data` (with pre-built calibrated objects optionally supplied via
//!   `prior_market`).
//!
//! Both tracks are valid in the same envelope; the engine merges `market_data` and
//! `prior_market` into the working context before running steps.
//!
//! # When to use `MarketContext::try_from(MarketContextState)` directly
//!
//! `MarketContext::try_from(state)` (paired with `serde_json::from_str::<MarketContextState>`)
//! is the materialized-snapshot deserializer — it rehydrates a *previously-saved*
//! `MarketContext`. It does **not** build one from quotes. Use the calibration path
//! (above) for quote-driven construction; reserve direct deserialization for replaying
//! an already-calibrated context (e.g., from a saved snapshot, a downstream consumer,
//! or a regression-test fixture).
//!
//! # Documentation Rules For Calibration APIs
//!
//! Calibration docs should make three things explicit:
//!
//! - **Which quotes and conventions are assumed**: quote style, day count, curve
//!   time basis, interpolation, and market-standard construction choices should be
//!   stated near the public API that uses them.
//! - **Which tolerance is being discussed**: solver convergence tolerances and
//!   post-solve validation tolerances are distinct and should not be conflated.
//! - **Which canonical source applies**: model-heavy and convention-heavy APIs
//!   should include `# References` sections pointing to `docs/REFERENCES.md`.
//!
//! # Features
//! - **Plan-Driven API**: Uses `"finstack_quant.calibration/1"` schema for structured calibration plans.
//! - **Flexible Solvers**: Supports both sequential bootstrapping and global optimization (Newton/LM).
//! - **Market Standards**: Implements post-2008 multi-curve frameworks and strict pricing conventions.
//!
//! # See Also
//! - `api` for the plan schema and engine.
//! - `solver` for the underlying numerical solvers.
//! - [`crate::quotes`] for market data representation.
//!
//! # References
//!
//! - Multi-curve discounting and construction: `docs/REFERENCES.md#andersen-piterbarg-interest-rate-modeling`
//! - Curve interpolation: `docs/REFERENCES.md#hagan-west-monotone-convex`
//! - Core rates/derivatives background: `docs/REFERENCES.md#hull-options-futures`

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unreachable)]
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::indexing_slicing,
        clippy::float_cmp,
    )
)]
#![doc(test(attr(allow(clippy::expect_used))))]

/// Plan-driven calibration API (schema + execution engine).
pub mod api;
/// Quote-to-instrument construction and date resolution.
pub(crate) mod build;
/// Hull-White one-factor model calibration to European swaptions.
pub mod hull_white;
/// Bermudan LMM loading-scale calibration.
mod lmm;
pub use lmm::{calibrate_bermudan_lmm_base_vol, calibrate_bermudan_lmm_base_vol_with_config};
/// Raw market quote data-transfer objects.
pub mod quotes;
/// Checked-in JSON Schema artifacts owned by this crate.
pub mod schema;
/// Solver utilities and implementations used by calibration.
pub(crate) mod solver;
/// Calibration targets mapping API steps to domain execution.
pub(crate) mod targets;

// Shared infrastructure
mod config;
mod report;
pub(crate) mod step_runtime;
/// Curve and surface validators, preflight checks, and rate-bound policy.
pub mod validation;

/// Quote-space replay and batch-local recalibration provider.
///
/// Quote shocks use the valuations-owned `QuoteBump` contract. Direct curve
/// and surface shocks remain core `BumpSpec`/`Bumpable` operations.
pub mod recalibration;

/// Shared constants (tolerances, magic numbers).
pub(crate) mod constants;

#[cfg(test)]
#[path = "tests/hazard_curve.rs"]
mod hazard_curve_tests;
#[cfg(test)]
#[path = "tests/repricing.rs"]
mod repricing_tests;
// The same market fixtures compile in the library tests and standalone targets.
#[cfg(test)]
extern crate self as finstack_quant_calibration;
#[cfg(test)]
#[path = "../tests/support/market.rs"]
mod test_support;

// These types form the supported public API for calibration configuration.
// They are used by wasm/py bindings and external consumers.

/// Configuration types for calibration.
pub use config::{
    CalibrationConfig, CalibrationMethod, DiscountCurveSolveConfig, ForwardCurveSolveConfig,
    HazardCurveSolveConfig, InflationCurveSolveConfig, MarketFreshnessPolicy, RatesStepConventions,
    ResidualWeightingScheme, VolSurfaceSolveConfig,
};

/// Solver configuration (Brent/Newton).
pub use solver::config::SolverConfig;

/// Calibration diagnostics and results.
pub use report::{
    CalibrationDiagnostics, CalibrationReport, DiagnosticUnavailableReason, FittedSlice,
    FittedSliceParameters, QuoteQuality, ResidualUnits, SolverMethod,
};

/// Calibration methodology identifiers recorded in audit reports.
pub(crate) mod versions;
