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
use finstack_quant_core::market_data::surfaces::VolSurface;

/// Support for fixed-moneyness observations beyond a neighboring smile's strike grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpliedWingPolicy {
    /// Require all remapped strikes to lie on observed support.
    Strict,
    /// Extend each smile with the nearest boundary implied volatility.
    Flat,
}

/// Dupire inputs at one grid node.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DupireNode {
    /// Slope of total variance in expiry at fixed log-moneyness, `∂w/∂T`;
    /// `None` when a neighbouring expiry cannot be read (see
    /// [`ImpliedWingPolicy::Strict`]) or the expiries coincide.
    pub(crate) dw_dt: Option<f64>,
    /// Denominator `g` of the Dupire formula.
    pub(crate) density: f64,
}

/// Evaluate the Dupire numerator and denominator at grid node
/// (`expiry_index`, `strike_index`) of `surface`.
///
/// `forwards` holds one finite positive forward per surface expiry. Returns
/// `None` when the node's total variance is zero.
/// The caller guarantees at least two expiries and three strikes.
pub(crate) fn dupire_node(
    surface: &VolSurface,
    forwards: &[f64],
    expiry_index: usize,
    strike_index: usize,
    lookup: ImpliedWingPolicy,
) -> Option<DupireNode> {
    let density = node_density(surface, forwards[expiry_index], expiry_index, strike_index)?;
    let dw_dt = finite_diff_time(
        surface,
        surface.expiries(),
        forwards,
        expiry_index,
        surface.secondary_values()[strike_index],
        lookup,
    );
    Some(DupireNode { dw_dt, density })
}

pub(super) fn node_density(
    surface: &VolSurface,
    forward: f64,
    expiry_index: usize,
    strike_index: usize,
) -> Option<f64> {
    let expiries = surface.expiries();
    let strikes = surface.secondary_values();
    let t = expiries[expiry_index];
    let big_k = strikes[strike_index];
    let k = (big_k / forward).ln(); // log-moneyness
    let n = strikes.len();
    if n < 3 {
        return None;
    }
    let variance = |j: usize| surface.vols()[expiry_index * n + j].powi(2) * t;
    let w = variance(strike_index);
    if w <= 0.0 {
        return None;
    }
    // The same log-strike quadratic supplies interior and edge derivatives.
    let first = strike_index.saturating_sub(1).min(n - 3);
    let [x, y, z] = [strikes[first], strikes[first + 1], strikes[first + 2]];
    let h0 = ((y - x) / x).ln_1p();
    let h1 = ((z - y) / y).ln_1p();
    let left = (variance(first + 1) - variance(first)) / h0;
    let right = (variance(first + 2) - variance(first + 1)) / h1;
    let a = (right - left) / (h0 + h1);
    let dw_dk = match strike_index - first {
        0 => left - a * h0,
        1 => left + a * h0,
        _ => right + a * h1,
    };
    let d2w_dk2 = 2.0 * a;

    let term1 = 1.0 - k / w * dw_dk;
    let term2 = 0.25 * (-0.25 - 1.0 / w + k * k / (w * w)) * dw_dk * dw_dk;
    let term3 = 0.5 * d2w_dk2;
    Some(term1 + term2 + term3)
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
) -> Option<f64> {
    let total_var = |idx: usize| -> Option<f64> {
        let t = expiries[idx];
        let strikes = surface.secondary_values();
        let strike = matched_strike(
            center_strike,
            forwards[ei],
            forwards[idx],
            *strikes.first()?,
            *strikes.last()?,
            lookup,
        )?;
        let v = get_surface_vol(surface, t, strike).ok()?;
        Some(v * v * t)
    };
    let n = expiries.len();
    if n < 2 {
        return None;
    }
    let t = expiries[ei];
    let center = total_var(ei)?;
    if ei == 0 {
        return Some((total_var(1)? - center) / (expiries[1] - t));
    }
    let h_left = t - expiries[ei - 1];
    let left = (center - total_var(ei - 1)?) / h_left;
    if ei == n - 1 {
        return Some(left);
    }
    let h_right = expiries[ei + 1] - t;
    let right = (total_var(ei + 1)? - center) / h_right;
    let span = h_left + h_right;
    Some(left * (h_right / span) + right * (h_left / span))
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
