//! FRTB-specific MAR21 aggregation helpers.
//!
//! Generic quadratic-form primitives (`correlated_norm`, `inter_bucket_pairwise`,
//! `inter_bucket_quadratic`, and `NaN`-preserving helpers) live in
//! [`crate::aggregation`]. This module layers Basel MAR21.4–21.6 intra-bucket
//! pairing, alternative-formula fallback, MAR21.71 undiversified bucket
//! summation, and cross-risk-class SBA summation on top.

use super::types::FrtbRiskClass;
use crate::aggregation::{
    BucketResult, InterBucketQuadratic, correlated_norm, inter_bucket_pairwise,
    inter_bucket_quadratic, scaled_sum_or_nan,
};
use finstack_quant_core::math::summation::{scaled_norm, scaled_sum};
use std::collections::BTreeMap;

/// Intra-bucket aggregation with a pairwise correlation over factor labels.
///
/// Returns `(K_b, S_b_uncapped)` where `K_b` is [`correlated_norm`] of the
/// weighted sensitivities and `S_b` is their compensated raw sum.
///
/// # Arguments
///
/// * `entries` - `(weighted_sensitivity, factor)` pairs for one bucket in
///   canonical order.
/// * `rho` - Correlation between two distinct factors, already scaled for
///   the active correlation scenario.
pub(super) fn intra_bucket_pairwise<T>(
    entries: &[(f64, T)],
    rho: impl Fn(&T, &T) -> f64,
) -> BucketResult {
    let ws: Vec<f64> = entries.iter().map(|(ws, _)| *ws).collect();
    let k_b = correlated_norm(&ws, |i, j| match (entries.get(i), entries.get(j)) {
        (Some((_, a)), Some((_, b))) => rho(a, b),
        _ => f64::NAN,
    });
    let s_b = scaled_sum_or_nan(&ws);
    (k_b, s_b)
}

/// Inter-bucket aggregation per MAR21.4-21.6.
///
/// Tries the standard quadratic form first with uncapped
/// `S_b = sum_k WS_k`:
///
/// ```text
/// Delta² = sum_b K_b² + sum_{b != c} gamma * S_b * S_c
/// ```
///
/// If `Delta²` is non-negative, the risk-class charge is `sqrt(Delta²)`.
/// Otherwise the alternative formula (MAR21.6) fires, replacing every `S_b`
/// with `S_b_capped = max(-K_b, min(S_b, K_b))`. The capped form is
/// provably non-negative.
///
/// `gamma` must already be scaled for the active correlation scenario.
pub(super) fn inter_bucket(bucket_results: &[BucketResult], gamma: f64) -> f64 {
    inter_bucket_with(bucket_results, |_, _| gamma)
}

/// Standard and alternative aggregation for bucket-specific correlations.
pub(super) fn inter_bucket_with(
    bucket_results: &[BucketResult],
    gamma: impl Fn(usize, usize) -> f64,
) -> f64 {
    match inter_bucket_quadratic(bucket_results, &gamma) {
        InterBucketQuadratic::NonNegative(norm) => norm,
        InterBucketQuadratic::Invalid => f64::NAN,
        InterBucketQuadratic::Negative => {
            let mut capped = Vec::with_capacity(bucket_results.len());
            for &(k, s) in bucket_results {
                if !k.is_finite() || k < 0.0 || !s.is_finite() {
                    return f64::NAN;
                }
                capped.push((k, s.clamp(-k, k)));
            }
            inter_bucket_pairwise(&capped, gamma)
        }
    }
}

/// MAR21.71: add undiversified buckets as a sum of `K_b` after a
/// zero-correlation quadratic over the remaining buckets.
pub(super) fn inter_bucket_plus_undiversified(
    ids: &[u8],
    results: &[BucketResult],
    undiversified: impl Fn(u8) -> bool,
) -> f64 {
    if ids.len() != results.len() {
        return f64::NAN;
    }
    let mut extra_terms = Vec::new();
    let mut div_ks = Vec::new();
    for (&b, r) in ids.iter().zip(results) {
        if !r.0.is_finite() {
            return f64::NAN;
        }
        if undiversified(b) {
            extra_terms.push(r.0);
        } else {
            div_ks.push(r.0);
        }
    }
    let Ok(extra) = scaled_sum(&extra_terms) else {
        return f64::NAN;
    };
    let Ok(div) = scaled_norm(&div_ks) else {
        return f64::NAN;
    };
    scaled_sum_or_nan(&[extra, div])
}

/// Aggregate delta+vega+curvature across risk classes for one correlation scenario.
///
/// `SBA_agg = sum_rc [ Delta_rc + Vega_rc + Curvature_rc ]`
///
/// The final capital charge picks the maximum across scenarios:
///   `Capital = max(SBA_agg_low, SBA_agg_medium, SBA_agg_high) + DRC + RRAO`
///
/// # Arguments
///
/// * `delta_charges` - Per-risk-class delta charges in canonical `BTreeMap` order.
/// * `vega_charges` - Per-risk-class vega charges in canonical `BTreeMap` order.
/// * `curvature_charges` - Per-risk-class curvature charges in canonical `BTreeMap` order.
///
/// # Returns
///
/// The total SBA charge for one scenario before adding DRC/RRAO and before
/// taking the maximum across correlation scenarios, or `f64::NAN` on non-finite
/// inputs or binary64 overflow.
///
/// # References
///
/// - BCBS FRTB Minimum Capital Requirements: `docs/REFERENCES.md#bcbs-frtb-minimum-capital-requirements`
///
pub(super) fn aggregate_sba(
    delta_charges: &BTreeMap<FrtbRiskClass, f64>,
    vega_charges: &BTreeMap<FrtbRiskClass, f64>,
    curvature_charges: &BTreeMap<FrtbRiskClass, f64>,
) -> f64 {
    let mut terms =
        Vec::with_capacity(delta_charges.len() + vega_charges.len() + curvature_charges.len());
    terms.extend(delta_charges.values().copied());
    terms.extend(vega_charges.values().copied());
    terms.extend(curvature_charges.values().copied());
    scaled_sum_or_nan(&terms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inter_bucket_alternative_fallback_and_non_finite_propagation() {
        // MAR21.6 alternative fallback when standard quadratic is negative.
        let alt = inter_bucket(&[(2.0, 5.0), (2.0, -5.0)], 0.5);
        // Standard: 4 + 4 + 2*0.5*(5)*(-5) = -17 < 0 -> capped (2, 2), (2, -2): 4+4+2*0.5*(-4) = 4 -> 2.
        assert!((alt - 2.0).abs() < 1e-14);

        // Non-finite gamma propagates NaN.
        assert!(inter_bucket_with(&[(1.0, 1.0), (2.0, 2.0)], |_, _| f64::INFINITY).is_nan());
        assert!(inter_bucket_with(&[(1.0, 1.0), (2.0, 2.0)], |_, _| f64::NAN).is_nan());

        // Undiversified summation handles overflow via NaN.
        assert!(
            inter_bucket_plus_undiversified(&[1, 25], &[(f64::MAX, 0.0), (f64::MAX, 0.0)], |b| {
                b == 25
            })
            .is_nan()
        );
    }

    #[test]
    fn aggregate_sba_is_compensated_and_detects_overflow() {
        let empty = BTreeMap::new();
        let zero = aggregate_sba(&empty, &empty, &empty);
        assert_eq!(zero, 0.0);
        assert!(zero.is_sign_positive());

        let mut delta = BTreeMap::new();
        delta.insert(FrtbRiskClass::Girr, f64::MAX);
        let mut vega = BTreeMap::new();
        vega.insert(FrtbRiskClass::Equity, f64::MAX);
        assert!(aggregate_sba(&delta, &vega, &empty).is_nan());
    }
}
