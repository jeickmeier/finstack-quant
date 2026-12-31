//! Hull-White one-factor Monte Carlo and Longstaff-Schwartz engines.
//!
//! Product-independent simulation machinery for path-dependent and callable
//! rate products driven by an exact HW1F short-rate discretization. The
//! closed-form HW1F analytics (bond-price coefficients, caplet and bond-option
//! formulas, calibration parameters) live in [`crate::rates::hull_white`]; the
//! process and its exact scheme in [`crate::monte_carlo::process::ou`] and
//! [`crate::monte_carlo::discretization::exact_hw1f`]. This module adds what a
//! product pricer needs on top of them:
//!
//! - Dated curve fitting and affine term-forward
//!   reconstruction ([`FittedHullWhite`], [`Hw1fTermForward`],
//!   [`PeriodForwardCoeffs`]).
//! - The generic [`Hw1fMcPricer`] orchestrator for payoffs without
//!   exercise, with event-aligned grids and pathwise bank-account numeraire.
//! - The [`Hw1fLsmcPricer`] Longstaff-Schwartz harness for payoffs
//!   implementing [`ExerciseBoundaryPayoff`].
//! - [`Hw1fSampling`] literal pricing controls, separate from the product
//!   configuration [`Hw1fMcConfig`].
//! - Coupon-event and regression-basis data ([`CouponEvent`], [`ShortRateBasis`]).
//!
//! Instrument-level concerns (reading pricing overrides, resolving calibrated
//! market scalars, contract terms such as call schedules) stay in
//! `finstack-quant-valuations`.
//!
//! # Quick Example
//!
//! ```rust
//! use finstack_quant_models::rates::hw1f::{Hw1fMcConfig, ShortRateBasis};
//!
//! let config = Hw1fMcConfig::default();
//! assert!(config.num_paths > 0);
//! assert_eq!(ShortRateBasis::new(config.basis_degree).unwrap().row(0.03).len(), 3);
//! ```

mod fitted;
pub use fitted::{FittedHullWhite, FittedHullWhiteStep};

/// Runtime Monte Carlo configuration shared by the HW1F engines.
mod config;
pub use config::{Hw1fMcConfig, Hw1fSampling, SampleSplit};

/// Coupon event data for path-dependent products (TARN, snowball).
mod coupon_event;
pub use coupon_event::CouponEvent;

/// HW1F term-forward bond reconstruction.
mod curve;
pub use curve::{Hw1fTermForward, PeriodForwardCoeffs};

/// Exercise-boundary protocol and regression basis for LSMC-priced rate exotics.
mod exercise;
pub use exercise::{ExerciseBoundaryPayoff, ShortRateBasis};

/// Generic HW1F Longstaff-Schwartz Monte Carlo pricer for callable rate exotics.
mod lsmc;
pub use lsmc::Hw1fLsmcPricer;

/// Generic HW1F Monte Carlo orchestrator for path-dependent rate exotics.
mod mc;
pub use mc::{Hw1fMcPricer, build_event_aligned_grid, discount_cash, money_estimate_from_pairs};
