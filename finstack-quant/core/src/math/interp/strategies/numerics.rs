//! Shared finite/positive checks, safe slopes, and extrapolation kernels.

use super::super::validation::exact_f64_eq;
use std::vec::Vec;

#[inline]
pub(super) fn checked_finite(val: f64, context: &str) -> crate::Result<f64> {
    if !val.is_finite() {
        return Err(crate::Error::Computation(format!(
            "{context} produced non-finite result ({val})"
        )));
    }
    Ok(val)
}

#[inline]
pub(super) fn checked_scale(val: f64, source: f64, context: &str) -> crate::Result<f64> {
    if val == 0.0 && source != 0.0 {
        return Err(crate::Error::Computation(format!(
            "{context} underflowed to zero"
        )));
    }
    checked_finite(val, context)
}

#[inline]
pub(super) fn safe_unit_coord(x: f64, x0: f64, x1: f64) -> f64 {
    let dx = x1 - x0;
    if dx.is_finite() {
        (x - x0) / dx
    } else {
        (0.5 * x - 0.5 * x0) / (0.5 * x1 - 0.5 * x0)
    }
}

#[inline]
pub(super) fn safe_slope(x0: f64, y0: f64, x1: f64, y1: f64) -> crate::Result<f64> {
    let dy = y1 - y0;
    let dx = x1 - x0;
    let slope = if dy.is_finite() && dx.is_finite() {
        dy / dx
    } else {
        (0.5 * y1 - 0.5 * y0) / (0.5 * x1 - 0.5 * x0)
    };
    checked_scale(slope, dy, "segment slope")
}

#[inline]
pub(super) fn safe_log_ratio(y0: f64, y1: f64) -> crate::Result<f64> {
    if exact_f64_eq(y0, y1) {
        return Ok(0.0);
    }
    let dl = crate::math::log_ratio::stable_positive_log_ratio(y1, y0)?;
    if !dl.is_finite() || dl == 0.0 {
        return Err(crate::Error::Computation(format!(
            "log-ratio between distinct positive values ({y0}, {y1}) overflowed or collapsed to zero"
        )));
    }
    Ok(dl)
}

#[inline]
pub(super) fn eval_scaled_exp(anchor: f64, exponent: f64, context: &str) -> crate::Result<f64> {
    // Keep the ordinary interpolation product on the curve's native exp
    // path. If the multiplier loses its increment or either operation
    // leaves normal range, use compensated scaling before rounding.
    let multiplier = exponent.exp();
    let value = anchor * multiplier;
    if multiplier.is_normal()
        && multiplier.to_bits() != 1.0_f64.to_bits()
        && value.is_normal()
        && value > 0.0
    {
        return Ok(value);
    }
    crate::math::scale_mul_exp(anchor, exponent)
        .map_err(|err| crate::Error::Computation(format!("{context}: {err}")))
}

#[inline]
pub(super) fn linear_extrapolate(
    x: f64,
    anchor_x: f64,
    anchor_y: f64,
    slope: f64,
    context: &str,
) -> crate::Result<f64> {
    let y = if slope == 0.0 {
        anchor_y
    } else {
        slope.mul_add(x - anchor_x, anchor_y)
    };
    checked_finite(y, context)
}

#[inline]
pub(super) fn exp_extrapolate(
    x: f64,
    anchor_x: f64,
    anchor_y: f64,
    log_slope: f64,
    context: &str,
) -> crate::Result<f64> {
    let exponent = if log_slope == 0.0 {
        0.0
    } else {
        log_slope * (x - anchor_x)
    };
    eval_scaled_exp(anchor_y, exponent, context)
}

pub(super) fn discrete_forwards(
    knots: &[f64],
    values: &[f64],
    width_label: &str,
    fwd_label: &str,
) -> crate::Result<(Vec<f64>, Vec<f64>)> {
    let n = knots.len();
    debug_assert!(n >= 2);
    let mut widths = Vec::with_capacity(n - 1);
    let mut forwards = Vec::with_capacity(n - 1);
    for i in 0..n - 1 {
        let width = knots[i + 1] - knots[i];
        if !width.is_finite() || width <= 0.0 {
            return Err(crate::Error::Computation(format!(
                "{width_label} segment width must be finite and positive (got {width})"
            )));
        }
        let dy = -safe_log_ratio(values[i], values[i + 1])?;
        let fwd = checked_scale(dy / width, dy, fwd_label)?;
        widths.push(width);
        forwards.push(fwd);
    }
    Ok((widths, forwards))
}

#[test]
fn interpolation_exp_preserves_small_increments_and_extreme_scale() {
    // Offline 500-digit Decimal exponentials on exact binary64 inputs.
    // Two ulps cover rounding of the exponential and the multiplication.
    for (anchor, increment, expected, tolerance) in [
        (0.96, -0.03, 0.9316277122065678, 2.3e-16),
        (1e300, -740.0, 4.1887398800480493e-22, 1e-37),
        (1e-300, 740.0, 2.387352828384581e21, 1.05e6),
    ] {
        let value = eval_scaled_exp(anchor, increment, "interpolate").unwrap();
        assert!((value - expected).abs() <= tolerance, "{value}");
    }
    // exp(1e-16) rounds to one, but the requested level moves by one ulp.
    assert_eq!(
        eval_scaled_exp(1.75, 1e-16, "interpolate").unwrap(),
        1.7500000000000002
    );
    assert_eq!(eval_scaled_exp(1.0, -744.0, "interpolate").unwrap(), 1e-323);
    for increment in [-800.0, 800.0] {
        assert!(matches!(
            eval_scaled_exp(1.0, increment, "interpolate"),
            Err(crate::Error::Computation(_))
        ));
    }
}

#[test]
fn regression_extreme_log_midpoint() {
    let a = 1.5 * 2_f64.powi(537);
    let b = 2_f64.powi(-537);
    for (x, y) in [(a, b), (b, a)] {
        let midpoint = eval_scaled_exp(x, safe_log_ratio(x, y).unwrap() / 2., "midpoint").unwrap();
        assert!((midpoint - 1.5_f64.sqrt()).abs() < 1e-13);
    }
    assert!(safe_log_ratio(1., 1. + f64::EPSILON).unwrap() > 0.);
}
