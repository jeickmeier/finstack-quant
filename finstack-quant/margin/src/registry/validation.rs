//! Generic value-range validators used during registry parsing.
//!
//! These small predicates are split out of [`super`]'s 1.6k-line module
//! so adding a new bound check (e.g. for a future SIMM v2.7 parameter)
//! does not require navigating around the much larger SIMM-specific
//! correlation-matrix validators that live next to the parser code.

use finstack_quant_core::{Error, Result};

/// Reject negative, NaN, or infinite numeric inputs (rates, risk weights,
/// vega weights, concentration thresholds, etc.).
pub(super) fn validate_non_negative(name: &str, v: f64) -> Result<()> {
    finstack_quant_core::validation::validate_f64_non_negative(v, name)
}

/// Reject haircuts outside the closed unit interval `[0, 1]`. Haircuts
/// outside this range either understate (negative) or fully consume
/// (>1) collateral value and are always operator errors.
pub(super) fn validate_haircut(name: &str, v: f64) -> Result<()> {
    finstack_quant_core::validation::validate_f64_unit_interval(v, name)
}

/// Wrap a `serde_json::Error` in [`Error::Validation`] with the
/// margin-registry context.
pub(super) fn to_validation(err: serde_json::Error) -> Error {
    Error::Validation(format!("Failed to parse margin registry: {err}"))
}
