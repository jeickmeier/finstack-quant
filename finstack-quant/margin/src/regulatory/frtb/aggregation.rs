//! Shared FRTB SBA aggregation primitives.
//!
//! The FRTB Sensitivity-Based Approach repeatedly applies two aggregation
//! shapes — intra-bucket (combine weighted sensitivities inside one bucket
//! into `(K_b, S_b)`) and inter-bucket (combine per-bucket `(K_b, S_b)` into
//! the risk-class charge with the MAR21.4-21.6 alternative fallback). These
//! helpers encapsulate that logic so delta, vega, and curvature do not drift.
//!
//! Cross-risk-class aggregation ([`aggregate_sba`]) is also simple addition —
//! the SBA, unlike SIMM, has no cross-risk-class correlation matrix.

use super::types::FrtbRiskClass;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::math::summation::{scaled_norm, scaled_sum};

/// Square root that floors negative finite quadratic forms at zero while
/// preserving non-finite values so a regulatory floor never conceals `NaN` or `-∞`.
#[inline]
fn non_negative_sqrt(value: f64) -> f64 {
    if value.is_nan() || (value.is_infinite() && value.is_sign_negative()) {
        f64::NAN
    } else if value <= 0.0 {
        0.0
    } else {
        value.sqrt()
    }
}

fn push_scaled_correlated_terms(
    ws: &[f64],
    rho: &impl Fn(usize, usize) -> f64,
    scale: f64,
) -> Option<Vec<f64>> {
    let n = ws.len();
    let inv_scale = scale.recip();
    let use_recip = inv_scale.is_finite() && scale > f64::MIN_POSITIVE;
    let norm = |v: f64| if use_recip { v * inv_scale } else { v / scale };
    if n <= 64 {
        let mut terms = Vec::with_capacity(n * n);
        for (i, &ws_i) in ws.iter().enumerate() {
            let si = norm(ws_i);
            for (j, &ws_j) in ws.iter().enumerate() {
                let r = if i == j { 1.0 } else { rho(i, j) };
                if !r.is_finite() {
                    return None;
                }
                terms.push(r * si * norm(ws_j));
            }
        }
        Some(terms)
    } else {
        let mut row_sums = Vec::with_capacity(n);
        let mut row_terms = vec![0.0_f64; n];
        for (i, &ws_i) in ws.iter().enumerate() {
            let si = norm(ws_i);
            for (j, &ws_j) in ws.iter().enumerate() {
                let r = if i == j { 1.0 } else { rho(i, j) };
                if !r.is_finite() {
                    return None;
                }
                row_terms[j] = r * norm(ws_j);
            }
            let inner = scaled_sum(&row_terms).ok()?;
            row_sums.push(si * inner);
        }
        Some(row_sums)
    }
}

/// One bucket's intra-bucket result: `(K_b, S_b_uncapped)`.
///
/// `K_b` is the non-negative square-root of the intra-bucket quadratic form
/// (capped at zero). `S_b` is the **uncapped** sum of weighted sensitivities
/// — the MAR21.6 alternative formula caps `S_b` to `[-K_b, K_b]` on-the-fly,
/// so we must preserve the raw sum here.
pub(crate) type BucketResult = (f64, f64);

/// Correlated quadratic-form norm `sqrt(max(0, Σ_i Σ_j ρ(i, j) · ws_i · ws_j))`.
///
/// The diagonal is always taken as `1`; `rho` is only consulted for `i != j`.
/// The reduction runs in index order (`i` outer, `j` inner, diagonal
/// included in sequence), so callers that need bit-reproducible numbers
/// must pass `ws` in a canonical order.
///
/// This is the single "Σ ρ_ij ws_i ws_j" shape shared by every SIMM risk
/// class and by the FRTB intra-bucket aggregations.
///
/// # Arguments
///
/// * `ws` - Weighted sensitivities (already risk-weighted and, where
///   applicable, concentration-scaled) in the caller's canonical order.
/// * `rho` - Correlation between positions `i` and `j` (`i != j`), already
///   scaled for the active correlation scenario.
pub(crate) fn correlated_norm(ws: &[f64], rho: impl Fn(usize, usize) -> f64) -> f64 {
    if ws.iter().any(|v| !v.is_finite()) {
        return f64::NAN;
    }
    if let [v] = *ws {
        return v.abs();
    }
    let scale = ws.iter().fold(0.0_f64, |acc, &v| acc.max(v.abs()));
    if scale == 0.0 {
        return 0.0;
    }
    let Some(terms) = push_scaled_correlated_terms(ws, &rho, scale) else {
        return f64::NAN;
    };
    let Ok(scaled_total) = scaled_sum(&terms) else {
        return f64::NAN;
    };
    scale * non_negative_sqrt(scaled_total)
}

/// Intra-bucket aggregation with a pairwise correlation over factor labels.
///
/// Returns `(K_b, S_b_uncapped)` where `K_b` is [`correlated_norm`] of the
/// weighted sensitivities and `S_b` is their raw sum.
///
/// # Arguments
///
/// * `entries` - `(weighted_sensitivity, factor)` pairs for one bucket.
/// * `rho` - Correlation between two distinct factors, already scaled for
///   the active correlation scenario.
pub(super) fn intra_bucket_pairwise<T>(
    entries: &[(f64, T)],
    rho: impl Fn(&T, &T) -> f64,
) -> BucketResult {
    let ws: Vec<f64> = entries.iter().map(|(ws, _)| *ws).collect();
    let k_b = correlated_norm(&ws, |i, j| rho(&entries[i].1, &entries[j].1));
    let s_b = scaled_sum(&ws).unwrap_or(f64::NAN);
    (k_b, s_b)
}

/// Inter-bucket quadratic form `sqrt(max(0, Σ_b K_b² + Σ_{b≠c} γ(b, c) · S_b · S_c))`.
///
/// Shared by the FRTB MAR21.4 standard form (uniform `γ`), the FRTB
/// curvature form (`γ²·ψ`), SIMM IR currency aggregation, and the SIMM
/// credit-qualifying sector aggregation (per-pair `γ_bc`). The reduction runs
/// in index order.
///
/// # Arguments
///
/// * `bucket_results` - `(K_b, S_b)` per bucket in the caller's canonical order.
/// * `gamma` - Inter-bucket correlation (or any pairwise weight) for buckets
///   `b != c`.
pub(crate) fn inter_bucket_pairwise(
    bucket_results: &[BucketResult],
    gamma: impl Fn(usize, usize) -> f64,
) -> f64 {
    let (scaled_total, scale) = inter_bucket_quadratic_scaled(bucket_results, gamma);
    if !scaled_total.is_finite() || !scale.is_finite() {
        return f64::NAN;
    }
    scale * non_negative_sqrt(scaled_total)
}

/// Signed (un-floored) scaled inter-bucket quadratic form `(total / scale², scale)`
/// preserving sign without intermediate `K_b²` or `S_b·S_c` overflow or underflow.
fn inter_bucket_quadratic_scaled(
    bucket_results: &[BucketResult],
    gamma: impl Fn(usize, usize) -> f64,
) -> (f64, f64) {
    let mut scale = 0.0_f64;
    for &(k, s) in bucket_results {
        if !k.is_finite() || !s.is_finite() {
            return (f64::NAN, f64::NAN);
        }
        scale = scale.max(k.abs()).max(s.abs());
    }
    if scale == 0.0 {
        return (0.0, 0.0);
    }
    let n = bucket_results.len();
    let inv_scale = scale.recip();
    let use_recip = inv_scale.is_finite() && scale > f64::MIN_POSITIVE;
    let norm = |v: f64| if use_recip { v * inv_scale } else { v / scale };
    let mut terms = Vec::with_capacity(n * n);
    for (i, &(k_i, s_i)) in bucket_results.iter().enumerate() {
        let sk = norm(k_i);
        let ss_i = norm(s_i);
        terms.push(sk * sk);
        for (j, &(_, s_j)) in bucket_results.iter().enumerate() {
            if i != j {
                let g = gamma(i, j);
                if !g.is_finite() {
                    return (f64::NAN, f64::NAN);
                }
                terms.push(g * ss_i * norm(s_j));
            }
        }
    }
    let Ok(scaled_total) = scaled_sum(&terms) else {
        return (f64::NAN, f64::NAN);
    };
    (scaled_total, scale)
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
    let (scaled_total, scale) = inter_bucket_quadratic_scaled(bucket_results, &gamma);
    if !scaled_total.is_finite() || !scale.is_finite() {
        return f64::NAN;
    }
    if scaled_total >= 0.0 {
        scale * scaled_total.sqrt()
    } else {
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

/// MAR21.71: add undiversified buckets as a sum of `K_b` after a
/// zero-correlation quadratic over the remaining buckets.
pub(super) fn inter_bucket_plus_undiversified(
    ids: &[u8],
    results: &[BucketResult],
    undiversified: impl Fn(u8) -> bool,
) -> f64 {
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
    extra + div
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
/// * `delta_charges` - Per-risk-class delta charges for one correlation scenario.
/// * `vega_charges` - Per-risk-class vega charges for the same scenario.
/// * `curvature_charges` - Per-risk-class curvature charges for the same scenario.
///
/// # Returns
///
/// The total SBA charge for one scenario before adding DRC/RRAO and before
/// taking the maximum across correlation scenarios.
///
/// # References
///
/// - BCBS FRTB Minimum Capital Requirements: `docs/REFERENCES.md#bcbs-frtb-minimum-capital-requirements`
///
pub(super) fn aggregate_sba(
    delta_charges: &FxHashMap<FrtbRiskClass, f64>,
    vega_charges: &FxHashMap<FrtbRiskClass, f64>,
    curvature_charges: &FxHashMap<FrtbRiskClass, f64>,
) -> f64 {
    let sum_delta: f64 = delta_charges.values().sum();
    let sum_vega: f64 = vega_charges.values().sum();
    let sum_curvature: f64 = curvature_charges.values().sum();
    sum_delta + sum_vega + sum_curvature
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inter_bucket_and_correlated_norm_handle_cancellation_scaling_and_nan() {
        assert_eq!(inter_bucket_pairwise(&[], |_, _| 0.5), 0.0);
        assert_eq!(inter_bucket_pairwise(&[(3.0, 2.0)], |_, _| 0.5), 3.0);

        // Scale homogeneity across 1e-200, 1.0, 1e200.
        let unit = inter_bucket_pairwise(&[(3.0, 2.0), (4.0, -1.0)], |_, _| 0.25);
        let tiny = inter_bucket_pairwise(&[(3e-200, 2e-200), (4e-200, -1e-200)], |_, _| 0.25);
        let huge = inter_bucket_pairwise(&[(3e200, 2e200), (4e200, -1e200)], |_, _| 0.25);
        assert!((tiny - unit * 1e-200).abs() <= 1e-214);
        assert!((huge - unit * 1e200).abs() / huge < 1e-14);

        // Nearly cancelling off-diagonal buckets match an exact ordered double sum.
        let cancelling = [(1.0, 1e8), (1.0, -1e8), (3.0, 2.0)];
        let got = inter_bucket_pairwise(&cancelling, |_, _| 0.5);
        // 1 + 1 + 9 + 0.5*(2*(-1e16 + 2e8 - 2e8))? Wait: S = [1e8, -1e8, 2]:
        // off-diag = 0.5 * (1e8*(-1e8 + 2) - 1e8*(1e8 + 2) + 2*(1e8 - 1e8)) = -1e16 -> clamped to 0.
        assert_eq!(got, 0.0);

        // Nearly cancelling correlated_norm recovers surviving unit term.
        let ws = [1e8, 1.0, -1e8];
        let norm = correlated_norm(&ws, |_, _| 1.0);
        assert!((norm - 1.0).abs() < 1e-12, "got norm={norm}");

        // MAR21.6 alternative fallback when standard quadratic is negative.
        let alt = inter_bucket(&[(2.0, 5.0), (2.0, -5.0)], 0.5);
        // Standard: 4 + 4 + 2*0.5*(5)*(-5) = -17 < 0 -> capped (2, 2), (2, -2): 4+4+2*0.5*(-4) = 4 -> 2.
        assert!((alt - 2.0).abs() < 1e-14);

        // Floor must never conceal non-finite arithmetic.
        assert!(correlated_norm(&[f64::NAN, 1.0], |_, _| 0.0).is_nan());
        assert!(inter_bucket_pairwise(&[(1.0, 1.0), (2.0, 2.0)], |_, _| f64::NAN).is_nan());
        assert!(inter_bucket_with(&[(1.0, 1.0), (2.0, 2.0)], |_, _| f64::INFINITY).is_nan());
    }
}
