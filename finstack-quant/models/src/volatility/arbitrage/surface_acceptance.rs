//! Sampled call-price and volatility-bound checks.

use super::{ArbitrageType, ArbitrageViolation, ViolationLocation};
use crate::closed_form::black_call;
use finstack_quant_core::Result;
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::validation::validate_f64_slice_finite;

pub(super) fn call_price_violations(
    surface: &VolSurface,
    forwards: &[f64],
    tolerance: f64,
) -> Result<Vec<ArbitrageViolation>> {
    let strikes = surface.secondary_values();
    let expiries = surface.expiries();

    let mut violations: Vec<ArbitrageViolation> = Vec::new();

    for (i, &expiry) in expiries.iter().enumerate() {
        let fwd = forwards[i];
        let price_tol = tolerance.max(1e-12) * fwd;
        let observed_calls: Vec<f64> = strikes
            .iter()
            .map(|&k| {
                Ok(black_call(
                    fwd,
                    k,
                    crate::volatility::get_surface_vol(surface, expiry, k)?,
                    expiry,
                ))
            })
            .collect::<Result<_>>()?;

        let calls: Vec<_> = std::iter::once(fwd).chain(observed_calls).collect();
        let strikes: Vec<_> = std::iter::once(0.0)
            .chain(strikes.iter().copied())
            .collect();
        validate_f64_slice_finite(&calls, "Black call prices")?;
        validate_f64_slice_finite(&[price_tol], "call-price tolerance")?;

        for (strike_pair, call_pair) in strikes.windows(2).zip(calls.windows(2)) {
            let strike_width = strike_pair[1] - strike_pair[0];
            let spread = call_pair[0] - call_pair[1];
            if spread < -price_tol || spread > strike_width + price_tol {
                let detail = format!(
                    "Vertical spread at T={expiry:.4}y, K=[{:.4}, {:.4}] costs {spread:.6e}; \
                     expected a value in [0, strike width {strike_width:.6e}]",
                    strike_pair[0], strike_pair[1]
                );
                violations.push(violation(
                    ArbitrageType::VerticalSpread,
                    strike_pair[1],
                    expiry,
                    (-spread).max(spread - strike_width),
                    detail,
                ));
            }
        }

        for j in 1..strikes.len() - 1 {
            let (k1, k2, k3) = (strikes[j - 1], strikes[j], strikes[j + 1]);
            let (c1, c2, c3) = (calls[j - 1], calls[j], calls[j + 1]);

            // Butterfly: C(K2) must lie on or below the chord through
            // (K1, C1) and (K3, C3).
            let lambda = (k2 - k1) / (k3 - k1);
            let c_interp = c1 + lambda * (c3 - c1);
            if c2 > c_interp + price_tol {
                violations.push(violation(
                    ArbitrageType::Butterfly, k2, expiry, c2 - c_interp,
                    format!("Butterfly at T={expiry:.4}y, K={k2:.4} (call={c2:.6e} > chord={c_interp:.6e})"),
                ));
            }
        }
    }

    Ok(violations)
}

/// Validate volatility bounds.
///
/// Ensures volatility is positive and within reasonable financial limits.
///
/// # Arguments
///
/// * `surface` - Volatility surface whose annualized values are inspected.
/// * `max_volatility` - Maximum selected volatility in the surface’s native annualized quote units.
pub(super) fn bounds_violations(
    surface: &VolSurface,
    max_volatility: f64,
) -> Result<Vec<ArbitrageViolation>> {
    let axis = surface.secondary_axis();
    let quote_type = surface.quote_type();
    let mut violations = Vec::new();

    for &expiry in surface.expiries() {
        for &secondary in surface.secondary_values() {
            let vol = crate::volatility::get_surface_vol(surface, expiry, secondary)?;
            validate_f64_slice_finite(&[vol], "surface volatility")?;

            if vol <= 0.0 {
                violations.push(violation(
                    ArbitrageType::VolatilityBounds,
                    secondary,
                    expiry,
                    -vol,
                    format!(
                        "Non-positive {quote_type} volatility {vol:.6} at T={expiry}, {axis}={secondary} in {}",
                        surface.id().as_str()
                    ),
                ));
            }
            if vol > max_volatility {
                violations.push(violation(
                    ArbitrageType::VolatilityBounds,
                    secondary,
                    expiry,
                    vol - max_volatility,
                    format!(
                        "{quote_type} volatility {vol:.6} exceeds cap {max_volatility:.6} at T={expiry}, {axis}={secondary} in {}",
                        surface.id().as_str()
                    ),
                ));
            }
        }
    }

    Ok(violations)
}

fn violation(
    violation_type: ArbitrageType,
    strike: f64,
    expiry: f64,
    magnitude: f64,
    description: String,
) -> ArbitrageViolation {
    ArbitrageViolation {
        violation_type,
        location: ViolationLocation {
            strike,
            expiry,
            adjacent_expiry: None,
        },
        magnitude,
        description,
    }
}
