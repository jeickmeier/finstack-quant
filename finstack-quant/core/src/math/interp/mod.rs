//! Interpolation algorithms for yield curves and term structures.
//!
//! Provides multiple interpolation schemes for constructing smooth, arbitrage-free
//! curves from discrete market quotes. Implementations are optimized for financial
//! use cases with focus on monotonicity and positive forward rates.
//!
//! # Interpolation Methods
//!
//! - [`LinearStrategy`]: Linear in discount factors (simple but may create arbitrage)
//! - [`LogLinearStrategy`]: Linear in log(DF), piecewise-constant instantaneous forwards
//! - [`MonotoneConvexStrategy`]: Hagan-West regional C¹/DF-continuous forward interpolator
//! - [`CubicHermiteStrategy`]: PCHIP shape-preserving cubic
//! - [`PiecewiseQuadraticForwardStrategy`]: Natural cubic spline in log DF (C¹ forwards)
//!
//! # Arbitrage Considerations
//!
//! These generic interpolators reproduce the supplied knots and boundary extension rules
//! without silently clamping or modifying forwards:
//! - **Linear** / **CubicHermite**: Accept arbitrary finite signed ordinates
//! - **LogLinear** / **PiecewiseQuadraticForward** / **MonotoneConvex**: Require positive
//!   finite ordinates; positivity of DFs does not enforce positive forward rates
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

/// Generic interpolator container with strategy pattern.
mod generic;
/// Concrete strategy implementations.
mod strategies;
/// Traits for interpolation.
mod traits;
/// Types, public aliases, and factory for interpolation.
mod types;
/// Shared helpers (validation and search).
mod validation;

pub use generic::Interpolator;
pub use strategies::cubic_hermite::CubicHermiteStrategy;
pub use strategies::linear::{LinearStrategy, LogLinearStrategy};
pub use strategies::monotone_convex::MonotoneConvexStrategy;
pub use strategies::piecewise_quadratic::PiecewiseQuadraticForwardStrategy;
pub use types::{ExtrapolationPolicy, InterpStyle};

pub(crate) use types::Interp;
pub use validation::validate_knots;
pub(crate) use validation::{exact_f64_eq, validate_finite_series, validate_positive_series};
