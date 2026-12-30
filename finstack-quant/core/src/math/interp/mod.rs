//! Validated scalar interpolation with explicit boundary behavior.
//!
//! Construct an [Interpolator] with a chosen [InterpStyle] and
//! [ExtrapolationPolicy]. Linear interpolation and PCHIP admit signed
//! ordinates. Log-linear and forward methods require positive ordinates.
//! Curve owners enforce economic restrictions such as positive forwards.
//!
//! The natural spline has continuous first derivatives of forwards.
//! Hagan-West regional forwards may jump at zero-deviation axes.
//!
//! # References
//!
//! - Hagan, P. S., & West, G. (2006). "Interpolation Methods for Curve Construction."
//!   *Applied Mathematical Finance*, 13(2), 89-129. See
//!   [Hagan-West Monotone Convex](../../../../docs/REFERENCES.md#hagan-west-monotone-convex).
//! - Hagan, P. S., & West, G. (2008). "Methods for Constructing a Yield Curve."
//!   *Wilmott Magazine*, May 2008.
//! - Fritsch, F. N., & Carlson, R. E. (1980). "Monotone Piecewise Cubic
//!   Interpolation." See
//!   [Fritsch-Carlson 1980](../../../../docs/REFERENCES.md#fritsch-carlson-1980).
//! - de Boor, C. *A Practical Guide to Splines*. See
//!   [De Boor Splines](../../../../docs/REFERENCES.md#de-boor-splines).

mod interpolator;
/// Concrete strategy implementations.
mod strategies;
/// Traits for interpolation.
mod traits;
/// Types, public aliases, and factory for interpolation.
mod types;
/// Shared helpers (validation and search).
mod validation;

pub use interpolator::Interpolator;
pub use types::{ExtrapolationPolicy, InterpStyle};

pub use validation::validate_knots;
pub(crate) use validation::{exact_f64_eq, validate_finite_series, validate_positive_series};
