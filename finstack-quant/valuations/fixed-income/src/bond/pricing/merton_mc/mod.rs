//! Merton Monte Carlo engine for PIK bonds with structural credit risk.
//!
//! Orchestrates [`finstack_quant_models::credit::MertonModel`],
//! [`finstack_quant_models::credit::EndogenousHazardSpec`],
//! [`finstack_quant_models::credit::DynamicRecoverySpec`], and
//! [`finstack_quant_models::credit::ToggleExerciseModel`] into a
//! unified Monte Carlo simulation for pricing bonds with PIK (payment-in-kind)
//! features.
//!
//! # Algorithm
//!
//! For each Monte Carlo path:
//! 1. Merge coupon times exactly into the uniform base grid.
//! 2. Evolve asset value by GBM over each interval's actual width.
//! 3. Check the selected terminal or first-passage default barrier.
//! 4. At surviving coupon dates, apply cash, PIK, split or toggle terms.
//! 5. Compute terminal payment for surviving paths.
//!
//! A hazard-based toggle uses the annual intensity mapped from the already
//! accreted bond balance divided by firm assets. This is an instrument leverage
//! proxy, not a separate default model: the structural barrier still determines
//! simulated default. An invalid leverage or unresolved hazard fails valuation.
//!
//! Price uncertainty uses independent estimators. Dispersion and signed
//! 95% expected shortfall use physical legs, with losses measured relative
//! to a no-default program and normalized by initial face.
//!
//! # Runtime Contract
//!
//! This module is part of the standard valuations build and is selected through
//! `ModelKey::MertonMc`.

mod engine;
mod pricer;
mod types;

pub mod calibration;

pub use engine::MertonMcEngine;
pub(crate) use engine::{MertonBondTerms, MertonSimOptions};
pub use types::{MertonMcResult, MertonMcRun, PathStatistics};

pub(crate) use pricer::SimpleBondMertonMcPricer;
