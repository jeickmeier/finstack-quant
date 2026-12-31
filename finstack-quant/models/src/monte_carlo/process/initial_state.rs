//! Shared process input checks and scaled coefficient arithmetic.
//! The process trait checks dimensions and finite coordinates first.

use finstack_quant_core::{Error, Result};

pub(super) fn validate_initial_spots(state: &[f64]) -> Result<()> {
    if state.iter().any(|&spot| spot <= 0.0) {
        return Err(Error::Validation(
            "initial_state spots must be strictly positive".into(),
        ));
    }
    Ok(())
}

pub(super) fn validate_heston_state(state: &[f64], v0: f64) -> Result<()> {
    if !matches!(state, [spot, v] if spot.is_finite() && *spot > 0.0 && *v >= 0.0 && v.to_bits() == v0.to_bits())
    {
        return Err(Error::Validation(
            "initial_state must contain a strictly positive spot and model variance v0".into(),
        ));
    }
    Ok(())
}

/// A missing matrix means independent innovations and has no pivot decision.
pub(super) fn validate_driver(
    matrix: Option<&[f64]>,
    dimension: usize,
    tolerance: Option<f64>,
) -> finstack_quant_core::Result<()> {
    match (matrix, tolerance) {
        (None, None) => Ok(()),
        (Some(m), Some(t)) => {
            Ok(finstack_quant_core::math::linalg::validate_correlation_matrix(m, dimension, t)?)
        }
        _ => Err(finstack_quant_core::Error::Validation(
            "correlation and pivot_tolerance must be supplied together".into(),
        )),
    }
}

/// Checked diagonal coefficient query, also used outside the engine.
pub(super) fn validate_query(
    n: usize,
    t: f64,
    x: &[f64],
    out: &[f64],
) -> finstack_quant_core::Result<()> {
    if !t.is_finite()
        || t < 0.0
        || x.len() != n
        || out.len() != n
        || x.iter().any(|v| !v.is_finite())
    {
        return Err(finstack_quant_core::Error::Validation(
            "invalid time, state or output dimensions for diagonal coefficients".into(),
        ));
    }
    Ok(())
}

/// Resolve (a-b)c even when the unscaled difference overflows.
pub(super) fn scaled_difference(a: f64, b: f64, c: f64) -> finstack_quant_core::Result<f64> {
    use finstack_quant_core::math::scaled::ScaledFloat as Scale;
    Scale::new(a)
        .add_scaled(Scale::new(-b))
        .mul_scaled(Scale::new(c))
        .checked_value()
}
