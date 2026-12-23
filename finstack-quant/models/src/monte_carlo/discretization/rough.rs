//! Shared rough-volatility helpers.

/// Loading `√(1 − ρ²)` of the spot or rate shock on its independent normal.
#[inline]
pub(super) fn independent_weight(rho: f64) -> f64 {
    (1.0 - rho * rho).max(0.0).sqrt()
}

/// Scale a deterministic variance (power 1) or amplitude (power 1/2) by
/// the normalized lognormal Volterra driver at the left endpoint using a
/// precomputed convexity term `0.5 * eta * eta * t.powf(2.0 * h)`.
#[inline]
pub(super) fn rough_level_with_convexity(
    base: f64,
    eta: f64,
    history: f64,
    t: f64,
    convexity: f64,
    power: f64,
) -> finstack_quant_core::Result<f64> {
    if !history.is_finite() || !eta.is_finite() || eta <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "invalid rough volatility history or vol-of-vol".into(),
        ));
    }
    if base == 0.0 || (t == 0.0 && history == 0.0) {
        return Ok(base);
    }
    let exponent = power * (eta * history - convexity);
    let mut level = base * exponent.exp();
    if level == 0.0 || !level.is_finite() {
        level = (base.ln() + exponent).exp();
    }
    if !level.is_finite() || level <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(
            "rough volatility level is outside the representable range".into(),
        ));
    }
    Ok(level)
}
