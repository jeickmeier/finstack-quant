//! Shared validation for paired observations and optional control designs.
//! Require the same finite rows on both axes. The control width also fixes
//! the shape of a spline's prediction controls.

use finstack_quant_core::{Error, Result};

pub(super) fn invalid(message: &str) -> Error {
    Error::Validation(message.into())
}

pub(super) fn finite(value: f64) -> Result<f64> {
    crate::ensure_finite_computation(value, "smoother calculation outside finite range")
}

pub(super) fn check_xy(x: &[f64], y: &[f64]) -> Result<()> {
    if x.is_empty() || x.len() != y.len() {
        return Err(invalid(
            "expected nonempty aligned predictor and outcome rows",
        ));
    }
    crate::check_finite(x)?;
    crate::check_finite(y)
}

pub(super) fn positive(h: f64) -> Result<f64> {
    if h.is_finite() && h > 0. {
        Ok(h)
    } else {
        Err(invalid("smoothing bandwidth must be finite and positive"))
    }
}

pub(super) fn control_width(rows: Option<&[Vec<f64>]>, n: usize) -> Result<usize> {
    let Some(rows) = rows else {
        return Ok(0);
    };
    let width = rows.first().map_or(0, Vec::len);
    if rows.len() != n || width == 0 || rows.iter().any(|row| row.len() != width) {
        return Err(invalid(
            "controls require one equal nonempty row per observation",
        ));
    }
    crate::check_finite(rows.iter().flatten())?;
    Ok(width)
}
