//! Dupire local variance in total-variance coordinates.
//!
//! One evaluation of the Dupire formula on an implied-volatility grid, shared
//! by the arbitrage check
//! ([`check_surface`](crate::volatility::arbitrage::check_surface))
//! and the local-volatility extractor
//! ([`LocalVolSurface`](crate::volatility::local_vol::LocalVolSurface)).
//!
//! # Formula
//!
//! With total implied variance `w(k, T) = σ²(k, T)·T` and log-moneyness
//! `k = ln(K / F_T)`:
//!
//! ```text
//! σ²_loc(K, T) = (∂w/∂T) / g
//! g = 1 − (k/w)·∂w/∂k + ¼·(−¼ − 1/w + k²/w²)·(∂w/∂k)² + ½·∂²w/∂k²
//! ```
//!
//! `∂w/∂T` is taken at fixed log-moneyness, so the cash strike is remapped to
//! `F_j·e^k` at each neighbouring expiry `T_j`. `g` is proportional to the
//! risk-neutral density of the underlying: `g ≥ 0` is the absence of butterfly
//! arbitrage and `∂w/∂T ≥ 0` the absence of calendar arbitrage.
//!
//! # References
//!
//! - Dupire, B. (1994). "Pricing with a Smile." *Risk*, 7(1), 18-20.
//!   `docs/REFERENCES.md#dupire-1994`
//! - Gatheral, J. (2006). *The Volatility Surface: A Practitioner's Guide*.
//!   Wiley. Chapter 1, eq. (1.10). `docs/REFERENCES.md#gatheral-volatility-surface`

use crate::volatility::get_surface_vol;
use finstack_quant_core::Result;
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::math::{scaled::ScaledFloat as Scale, stable_positive_log_ratio};

/// Support for fixed-moneyness observations beyond a neighboring smile's strike grid.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ImpliedWingPolicy {
    /// Require all remapped strikes to lie on observed support.
    Strict,
    /// Extend each smile with the nearest boundary implied volatility.
    Flat,
}

pub(super) fn checked_region(
    surface: &VolSurface,
    region: Option<[usize; 4]>,
) -> Result<[usize; 4]> {
    let expiries = surface.expiries();
    let strikes = surface.secondary_values();
    let region = region.unwrap_or([0, expiries.len(), 0, strikes.len()]);
    let [r0, r1, c0, c1] = region;
    if r0 >= r1 || c0 >= c1 || r1 > expiries.len() || c1 > strikes.len() {
        return Err(finstack_quant_core::Error::Validation(
            "Dupire output region must be nonempty and inside the source grid".into(),
        ));
    }
    Ok(region)
}

/// A missing density means a thin smile or zero centre variance. All other
/// failures are errors, never missing observations.
pub(super) fn node_density(
    surface: &VolSurface,
    forward: f64,
    expiry_index: usize,
    strike_index: usize,
) -> Result<Option<Scale>> {
    let strikes = surface.secondary_values();
    let n = strikes.len();
    if n < 3 {
        return Ok(None);
    }
    let k = stable_positive_log_ratio(strikes[strike_index], forward)?;
    let t = Scale::new(surface.expiries()[expiry_index]);
    let sigma = |idx: usize| Scale::new(surface.vols()[expiry_index * n + idx]);
    let centre = sigma(strike_index);
    if centre.is_zero() {
        return Ok(None);
    }
    let w = centre.mul_scaled(centre).mul_scaled(t);
    let first = strike_index.saturating_sub(1).min(n - 3);
    let h0 = stable_positive_log_ratio(strikes[first + 1], strikes[first])?;
    let h1 = stable_positive_log_ratio(strikes[first + 2], strikes[first + 1])?;
    // Difference of squares before rounding either variance.
    let slope = |i, h| {
        let (l, r) = (sigma(i), sigma(i + 1));
        r.add_scaled(l.neg_scaled())
            .mul_scaled(r.add_scaled(l))
            .mul_scaled(t)
            .div_scaled(Scale::new(h))
    };
    let left = slope(first, h0);
    let right = slope(first + 1, h1);
    let a = right
        .add_scaled(left.neg_scaled())
        .div_scaled(Scale::new(h0 + h1));
    let dw = match strike_index - first {
        0 => left.add_scaled(a.mul_scaled(Scale::new(-h0))),
        1 => left.add_scaled(a.mul_scaled(Scale::new(h0))),
        _ => right.add_scaled(a.mul_scaled(Scale::new(h1))),
    };
    let ratio = dw.div_scaled(w);
    let base = Scale::new(1.).add_scaled(ratio.mul_scaled(Scale::new(-0.5 * k)));
    let correction = dw
        .mul_scaled(ratio)
        .mul_scaled(Scale::new(0.25))
        .add_scaled(dw.mul_scaled(dw).mul_scaled(Scale::new(0.0625)));
    Ok(Some(
        base.mul_scaled(base)
            .add_scaled(correction.neg_scaled())
            .add_scaled(a),
    ))
}

/// Round K * F_j / F_i once and enforce support on the unrounded ratio.
fn matched_strike(
    strike: f64,
    forward: f64,
    adjacent: f64,
    lo: f64,
    hi: f64,
    lookup: ImpliedWingPolicy,
) -> Option<f64> {
    if forward.to_bits() == adjacent.to_bits() {
        return Some(strike);
    }
    let product = strike * adjacent;
    let quotient = product / forward;
    // Away from underflow, the two FMA residuals recover the multiplication
    // and division errors. They are O(epsilon) of the product, so summing and
    // dividing them costs O(epsilon²) of the quotient. Require both ends of
    // a conservative error interval to round to the same supported strike.
    const EPS: f64 = f64::EPSILON;
    const MIN: f64 = f64::MIN_POSITIVE / (EPS * EPS);
    if (MIN..f64::MAX).contains(&product) && (MIN..f64::MAX).contains(&quotient) {
        let residual = strike.mul_add(adjacent, -product) + (-quotient).mul_add(forward, product);
        let correction = residual / forward;
        let bound = 16.0 * EPS * EPS * quotient;
        let lower = quotient + (correction - bound);
        let upper = quotient + (correction + bound);
        if lower.to_bits() == upper.to_bits()
            && lower.to_bits() != lo.to_bits()
            && upper.to_bits() != hi.to_bits()
        {
            return match lookup {
                ImpliedWingPolicy::Strict if lower < lo || lower > hi => None,
                _ => Some(lower.clamp(lo, hi)),
            };
        }
    }
    // Rounding ties, support endpoints and extreme scales need an exact
    // comparison, including when the intermediate product overflows.
    use num_rational::BigRational;
    use num_traits::ToPrimitive;
    let exact = BigRational::from_float;
    let matched = exact(strike)? * exact(adjacent)? / exact(forward)?;
    let (lo, hi) = (exact(lo)?, exact(hi)?);
    match lookup {
        ImpliedWingPolicy::Strict if matched < lo || matched > hi => None,
        _ => matched.clamp(lo, hi).to_f64(),
    }
}

/// Compute dw/dT at fixed log-moneyness, remapping the cash strike at each expiry.
///
/// Uses central differences for interior points and one-sided differences at
/// boundaries.
pub(crate) fn finite_diff_time(
    surface: &VolSurface,
    expiries: &[f64],
    forwards: &[f64],
    ei: usize,
    center_strike: f64,
    lookup: ImpliedWingPolicy,
) -> Result<Option<Scale>> {
    let n = expiries.len();
    if n < 2 {
        return Ok(None);
    }
    let strikes = surface.secondary_values();
    let sample = |i: usize| -> Result<Option<Scale>> {
        let Some(k) = matched_strike(
            center_strike,
            forwards[ei],
            forwards[i],
            strikes[0],
            strikes[strikes.len() - 1],
            lookup,
        ) else {
            return Ok(None);
        };
        Ok(Some(Scale::new(get_surface_vol(surface, expiries[i], k)?)))
    };
    let secant = |i: usize| -> Result<Option<Scale>> {
        let Some(l) = sample(i)? else {
            return Ok(None);
        };
        let Some(r) = sample(i + 1)? else {
            return Ok(None);
        };
        let gap = Scale::new(expiries[i + 1] - expiries[i]);
        // Keep exact constants and retain small moves across close tenors.
        let change = r.add_scaled(l.neg_scaled()).mul_scaled(r.add_scaled(l));
        Ok(Some(r.mul_scaled(r).add_scaled(
            change.mul_scaled(Scale::new(expiries[i])).div_scaled(gap),
        )))
    };
    if ei == 0 {
        return secant(0);
    }
    if ei == n - 1 {
        return secant(ei - 1);
    }
    let Some(left) = secant(ei - 1)? else {
        return Ok(None);
    };
    let Some(right) = secant(ei)? else {
        return Ok(None);
    };
    let h0 = Scale::new(expiries[ei] - expiries[ei - 1]);
    let h1 = Scale::new(expiries[ei + 1] - expiries[ei]);
    Ok(Some(
        left.mul_scaled(h1)
            .add_scaled(right.mul_scaled(h0))
            .div_scaled(h0.add_scaled(h1)),
    ))
}

#[cfg(test)]
mod tests {
    use super::{ImpliedWingPolicy, matched_strike};

    #[test]
    fn remap_rounds_once_and_tests_support_before_rounding() {
        let strict = ImpliedWingPolicy::Strict;
        let result = matched_strike(80.0, 101.24, 1.27, 1.0, 200.0, strict);
        assert_eq!(result, Some(1.003555906756223));
        assert_eq!(
            matched_strike(110.0, 1.0, 0.91, 100.1, 120.0, strict),
            Some(100.10000000000001)
        );
        // The product of the represented inputs is strictly below 100.1,
        // even though its nearest binary64 is the lower boundary itself.
        assert_eq!(
            matched_strike(100.0, 1.0, 1.001, 100.1, 120.0, strict),
            None
        );
        assert_eq!(
            matched_strike(100.0, 1.0, 1.001, 100.1, 120.0, ImpliedWingPolicy::Flat),
            Some(100.1)
        );
        assert_eq!(
            matched_strike(1e200, 1e250, 1e251, 1.0, 1e205, strict),
            Some(1e201)
        );
    }
}
