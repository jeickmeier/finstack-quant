//! Quote-space market replay and batch-local recalibration caches.
//!
//! # Entry point
//!
//! Every quote shock goes through
//! [`CachedRecalibrationProvider`](crate::recalibration::CachedRecalibrationProvider),
//! which holds the caches of one pricing batch.
//! [`pricing_options`](crate::recalibration::pricing_options) attaches a fresh provider.
//!
//! # Convention
//!
//! Rate/spread quote shocks use the valuations-owned
//! [`QuoteBump`](finstack_quant_valuations_core::recalibration::QuoteBump).
//! Direct curve and surface shocks use core `BumpSpec`/`Bumpable` instead.
//!
//! # Calibration policy
//!
//! Stored rate-calibration recipes retain the quote set, method, curve role,
//! day count, and OIS convention needed by quote replay. Synthetic bump helpers operate
//! directly on curve knots and do not recalibrate.
//!
//! ## Induced-error bound
//!
//! For recalibrated bumps, both the base curve and the bumped curve reprice
//! every input quote to within their respective calibration tolerances, so residual leakage into a
//! sensitivity is bounded by roughly the **sum of the two repricing tolerances
//! divided by the bump size**. With the default `1e-8` fit tolerance and a 1bp
//! bump this is on the order of `2e-8 / 1e-4 ≈ 2e-4` of the PV unit.

mod cache;
mod coordinates;
pub(crate) mod hazard;
mod provider;
pub(crate) mod rates;
mod replay_fit;

pub use coordinates::quote_coordinates;
pub use hazard::{
    hazard_pillar_par_spreads, hazard_spread_risk_buckets, hazard_tenor_pillar_time,
    qualify_horizon_replay, verify_hazard_discount, verify_hazard_refit, verify_hazard_source,
    verify_hazard_transition,
};
pub use provider::{CachedRecalibrationProvider, pricing_options};
pub use rates::discount::CalibrationQuoteCoordinate;

use replay_fit::ensure_replay_fit_accepted;
