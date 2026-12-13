//! Sampled call-price and volatility-bound checks.

use super::{ArbitrageType, ArbitrageViolation, ViolationLocation};
use crate::closed_form::black76_price;
use crate::types::OptionType;
use crate::volatility::premium_grid::Grid;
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
        let observed_calls: Vec<f64> = strikes
            .iter()
            .map(|&k| {
                black76_price(
                    fwd,
                    k,
                    crate::volatility::get_surface_vol(surface, expiry, k)?,
                    expiry,
                    OptionType::Call,
                )
            })
            .collect::<Result<_>>()?;

        if !certifies_black_row(fwd, strikes, &observed_calls) {
            let grid = Grid::new(fwd, strikes, &observed_calls, Some(0.0))?;
            violations.extend(grid.violations(expiry, tolerance)?);
        }
    }

    Ok(violations)
}

/// Starting at C(0) = F, nonnegative, nonincreasing spread slopes bounded by
/// one imply both vertical bounds, intrinsic and convexity. Check C >= 0 too.
/// Round each subtraction and quotient outwards. Overlapping intervals leave
/// the row to the exact grid, which also owns tolerances and diagnostics.
fn certifies_black_row(forward: f64, strikes: &[f64], calls: &[f64]) -> bool {
    if !forward.is_finite() || strikes.is_empty() || strikes.len() != calls.len() {
        return false;
    }
    let (mut left, mut previous) = (0.0, forward);
    let mut lower = 1.0;
    for (&strike, &call) in strikes.iter().zip(calls) {
        if !strike.is_finite() || strike <= left || !(0.0..=previous).contains(&call) {
            return false;
        }
        let width = strike - left;
        let drop = previous - call;
        if drop == 0.0 {
            lower = 0.0;
        } else {
            let upper = (drop.next_up() / width.next_down()).next_up();
            if upper > lower {
                return false;
            }
            lower = (drop.next_down() / width.next_up()).next_down().max(0.0);
        }
        (left, previous) = (strike, call);
    }
    true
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_row_certificate_agrees_with_exact_grid_at_adjacent_slopes() {
        let strikes = [90.0, 100.0];
        let certified = |middle| certifies_black_row(100.0, &strikes, &[middle, 10.0]);
        assert!(certified(18.0));
        // The slopes at 19 are exactly equal. One ulp above violates convexity.
        assert!(!certified(19.0));
        for middle in [18.0, 19_f64.next_down(), 19.0, 19_f64.next_up(), 20.0] {
            let grid = Grid::new(100.0, &strikes, &[middle, 10.0], Some(0.0)).unwrap();
            let clean = grid.violations(1.0, 0.0).unwrap().is_empty();
            assert_eq!(clean, middle <= 19.0);
            assert!(!certified(middle) || clean);
        }
        assert!(certifies_black_row(
            100.0,
            &[100.0, 200.0, 300.0],
            &[5.0, 0.0, 0.0]
        ));
        assert!(!certifies_black_row(100.0, &[90.0], &[9.0]));
        assert!(!certifies_black_row(100.0, &[90.0], &[f64::NAN]));
    }
}
