//! Shared crate-internal quadratic aggregation and NaN-preserving math primitives.
//!
//! Used by ISDA SIMM (`calculators::im::simm`), Basel FRTB SBA (`regulatory::frtb`),
//! SA-CCR (`regulatory::sa_ccr`), and sensitivity summary helpers so numerical
//! scaling, compensated summation, and `NaN` propagation live in one place.

use finstack_quant_core::math::summation::scaled_sum;

/// One bucket's intra-bucket result: `(K_b, S_b_uncapped)`.
///
/// `K_b` is the non-negative square-root of the intra-bucket quadratic form
/// (floored at zero while preserving `NaN`). `S_b` is the **uncapped** sum of
/// weighted sensitivities so callers such as FRTB MAR21.6 can cap `S_b` to
/// `[-K_b, K_b]` on the fly.
pub(crate) type BucketResult = (f64, f64);

/// Square root that floors negative finite quadratic forms at zero while
/// preserving non-finite values so a regulatory floor never conceals `NaN` or `-∞`.
#[inline]
pub(crate) fn non_negative_sqrt(value: f64) -> f64 {
    if value.is_nan() || (value.is_infinite() && value.is_sign_negative()) {
        f64::NAN
    } else if value <= 0.0 {
        0.0
    } else {
        value.sqrt()
    }
}

/// Maximum of two floats that propagates `NaN` rather than silently selecting
/// the non-`NaN` operand.
#[inline]
pub(crate) fn max_or_nan(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// Minimum of two floats that propagates `NaN` rather than silently selecting
/// the non-`NaN` operand.
#[inline]
pub(crate) fn min_or_nan(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// Floor finite non-positive values at `+0.0` while preserving `NaN`, `-∞`
/// (mapped to `NaN`), and `+∞` overflow signals.
#[inline]
pub(crate) fn floor_zero_preserving_nan(value: f64) -> f64 {
    if value.is_nan() || (value.is_infinite() && value.is_sign_negative()) {
        f64::NAN
    } else if value <= 0.0 {
        0.0
    } else {
        value
    }
}

/// Exponent-retaining compensated sum returning `f64::NAN` on non-finite inputs
/// or binary64 overflow, and `+0.0` on empty slices.
#[inline]
pub(crate) fn scaled_sum_or_nan(values: &[f64]) -> f64 {
    scaled_sum(values).unwrap_or(f64::NAN)
}

/// Canonical order-invariant compensated sum.
///
/// Sorts `values` in place by IEEE-754 total order ([`f64::total_cmp`]) before
/// delegating to [`scaled_sum`], guaranteeing bit-identical results across all
/// input permutations even when terms straddle half-ULP tie boundaries where
/// `scaled_sum`'s fast Neumaier path is otherwise order-sensitive.
///
/// # Arguments
///
/// * `values` - Slice of summands sorted in place into canonical total order.
///
/// # Errors
///
/// Propagates any non-finite input or binary64 overflow error from
/// [`scaled_sum`].
#[inline]
pub(crate) fn canonical_scaled_sum(values: &mut [f64]) -> finstack_quant_core::Result<f64> {
    values.sort_by(f64::total_cmp);
    scaled_sum(values)
}

/// Canonical order-invariant compensated sum returning `f64::NAN` on non-finite
/// inputs or binary64 overflow, and `+0.0` on empty slices.
///
/// # Arguments
///
/// * `values` - Slice of summands sorted in place into canonical total order.
#[inline]
pub(crate) fn canonical_scaled_sum_or_nan(values: &mut [f64]) -> f64 {
    canonical_scaled_sum(values).unwrap_or(f64::NAN)
}

fn push_scaled_correlated_terms(
    ws: &[f64],
    rho: &impl Fn(usize, usize) -> f64,
    scale: f64,
) -> Option<Vec<f64>> {
    let n = ws.len();
    let inv_scale = scale.recip();
    let use_recip = inv_scale.is_normal() && scale.is_normal();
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
        let mut row_terms = Vec::with_capacity(n);
        for (i, &ws_i) in ws.iter().enumerate() {
            let si = norm(ws_i);
            row_terms.clear();
            for (j, &ws_j) in ws.iter().enumerate() {
                let r = if i == j { 1.0 } else { rho(i, j) };
                if !r.is_finite() {
                    return None;
                }
                row_terms.push(r * norm(ws_j));
            }
            let inner = scaled_sum(&row_terms).ok()?;
            row_sums.push(si * inner);
        }
        Some(row_sums)
    }
}

/// Correlated quadratic-form norm `sqrt(max(0, Σ_i Σ_j ρ(i, j) · ws_i · ws_j))`.
///
/// The diagonal is always taken as `1`; `rho` is only consulted for `i != j`.
/// The reduction runs in index order (`i` outer, `j` inner, diagonal included
/// in sequence), so callers that need bit-reproducible numbers must pass `ws`
/// in a canonical order.
///
/// # Arguments
///
/// * `ws` - Weighted sensitivities in canonical order.
/// * `rho` - Correlation between distinct indices `i` and `j`.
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

/// O(n) scaled equicorrelation norm `sqrt(max(0, (1 - rho) * Σ ws_i² + rho * (Σ ws_i)²))`.
///
/// Normalizes `ws` by `max_i |ws_i|` prior to squaring and sums via
/// [`scaled_sum`] so large inputs do not spuriously overflow at `sqrt(f64::MAX)`
/// and cancelling terms retain accuracy. Rejects non-finite `ws`, non-finite
/// `rho`, or `rho` outside `[-1.0, 1.0]` by returning `f64::NAN`.
///
/// # Arguments
///
/// * `ws` - Weighted sensitivities in canonical order.
/// * `rho` - Uniform off-diagonal correlation in `[-1.0, 1.0]`.
pub(crate) fn equicorrelated_norm(ws: &[f64], rho: f64) -> f64 {
    if !rho.is_finite() || !(-1.0..=1.0).contains(&rho) || ws.iter().any(|v| !v.is_finite()) {
        return f64::NAN;
    }
    if ws.is_empty() {
        return 0.0;
    }
    if let [v] = *ws {
        return v.abs();
    }
    let scale = ws.iter().fold(0.0_f64, |acc, &v| acc.max(v.abs()));
    if scale == 0.0 {
        return 0.0;
    }
    let inv_scale = scale.recip();
    let use_recip = inv_scale.is_normal() && scale.is_normal();
    let norm = |v: f64| if use_recip { v * inv_scale } else { v / scale };
    let mut scaled_ws = Vec::with_capacity(ws.len());
    let mut scaled_sq = Vec::with_capacity(ws.len());
    for &v in ws {
        let u = norm(v);
        scaled_ws.push(u);
        scaled_sq.push(u * u);
    }
    let Ok(sum_u) = scaled_sum(&scaled_ws) else {
        return f64::NAN;
    };
    let Ok(sum_u_sq) = scaled_sum(&scaled_sq) else {
        return f64::NAN;
    };
    let Ok(quad) = scaled_sum(&[(1.0 - rho) * sum_u_sq, rho * (sum_u * sum_u)]) else {
        return f64::NAN;
    };
    scale * non_negative_sqrt(quad)
}

/// Inter-bucket quadratic form `sqrt(max(0, Σ_b K_b² + Σ_{b≠c} γ(b, c) · S_b · S_c))`.
///
/// Shared by FRTB MAR21.4/curvature and SIMM IR/credit inter-bucket aggregation.
///
/// # Arguments
///
/// * `bucket_results` - `(K_b, S_b)` per bucket in canonical order.
/// * `gamma` - Inter-bucket correlation (or pairwise weight) for `b != c`.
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
///
/// # Arguments
///
/// * `bucket_results` - `(K_b, S_b)` per bucket in canonical order.
/// * `gamma` - Inter-bucket correlation (or pairwise weight) for `b != c`.
pub(crate) fn inter_bucket_quadratic_scaled(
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
    let use_recip = inv_scale.is_normal() && scale.is_normal();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inter_bucket_and_correlated_norm_handle_cancellation_scaling_and_nan() {
        assert_eq!(inter_bucket_pairwise(&[], |_, _| 0.5), 0.0);
        assert_eq!(inter_bucket_pairwise(&[(3.0, 2.0)], |_, _| 0.5), 3.0);

        // Scale homogeneity across 1e-200, 1.0, 1e200 against fixed independent sqrt(24).
        let unit = inter_bucket_pairwise(&[(3.0, 2.0), (4.0, -1.0)], |_, _| 0.25);
        let tiny = inter_bucket_pairwise(&[(3e-200, 2e-200), (4e-200, -1e-200)], |_, _| 0.25);
        let huge = inter_bucket_pairwise(&[(3e200, 2e200), (4e200, -1e200)], |_, _| 0.25);
        const EXPECTED_UNIT: f64 = 4.898_979_485_566_356;
        const EXPECTED_TINY: f64 = 4.898_979_485_566_356e-200;
        const EXPECTED_HUGE: f64 = 4.898_979_485_566_356e200;
        assert!((unit - EXPECTED_UNIT).abs() <= 1e-14, "got unit={unit}");
        assert!((tiny - EXPECTED_TINY).abs() <= 1e-214, "got tiny={tiny}");
        assert!(
            (huge - EXPECTED_HUGE).abs() / EXPECTED_HUGE < 1e-14,
            "got huge={huge}"
        );

        // Nearly cancelling off-diagonal buckets match an exact ordered double sum.
        let cancelling = [(1.0, 1e8), (1.0, -1e8), (3.0, 2.0)];
        let got = inter_bucket_pairwise(&cancelling, |_, _| 0.5);
        assert_eq!(got, 0.0);

        // Nearly cancelling correlated_norm recovers surviving unit term.
        let ws = [1e8, 1.0, -1e8];
        let norm = correlated_norm(&ws, |_, _| 1.0);
        assert!((norm - 1.0).abs() < 1e-12, "got norm={norm}");

        // Large-n path (n > 64) matches exact unit sum for rho = 1.0.
        let many = vec![1.0; 70];
        let large_norm = correlated_norm(&many, |_, _| 1.0);
        assert!((large_norm - 70.0).abs() < 1e-12, "got {large_norm}");

        // Floor must never conceal non-finite arithmetic.
        assert!(correlated_norm(&[f64::NAN, 1.0], |_, _| 0.0).is_nan());
        assert!(correlated_norm(&[f64::INFINITY, 1.0], |_, _| 0.0).is_nan());
        assert!(inter_bucket_pairwise(&[(1.0, 1.0), (2.0, 2.0)], |_, _| f64::NAN).is_nan());
    }

    #[test]
    fn equicorrelated_norm_handles_scaling_cancellation_and_invalid_inputs() {
        assert_eq!(equicorrelated_norm(&[], 0.60), 0.0);
        assert_eq!(equicorrelated_norm(&[-150.0], 0.60), 150.0);

        // Exact analytical value: sqrt((1 - 0.60) * (150^2 + 150^2) + 0.60 * 0^2) = sqrt(18_000) = 134.16407864998737.
        let base = equicorrelated_norm(&[150.0, -150.0], 0.60);
        assert!(
            (base - 134.164_078_649_987_37).abs() < 1e-12,
            "got base={base}"
        );

        // Scale homogeneity at 1e200 (would overflow unscaled ws * ws above 1.34e154).
        let huge = equicorrelated_norm(&[1.5e202, -1.5e202], 0.60);
        let expected_huge = 1.341_640_786_499_873_8e202;
        assert!(
            huge.is_finite() && (huge - expected_huge).abs() / expected_huge < 1e-14,
            "got huge={huge}"
        );

        // Cancellation under rho = 1.0 recovers the surviving 1.0.
        let cancelled = equicorrelated_norm(&[1e16, 1.0, -1e16], 1.0);
        assert!((cancelled - 1.0).abs() < 1e-12, "got cancelled={cancelled}");

        // Invalid rho or non-finite inputs propagate NaN.
        assert!(equicorrelated_norm(&[1.0, 2.0], f64::NAN).is_nan());
        assert!(equicorrelated_norm(&[1.0, 2.0], 1.5).is_nan());
        assert!(equicorrelated_norm(&[1.0, 2.0], -1.5).is_nan());
        assert!(equicorrelated_norm(&[f64::NAN, 2.0], 0.6).is_nan());
        assert!(equicorrelated_norm(&[f64::INFINITY, 2.0], 0.6).is_nan());
    }

    #[test]
    fn nan_preserving_helpers_never_swallow_nan_or_negative_infinity() {
        assert!(max_or_nan(f64::NAN, 1.0).is_nan());
        assert!(max_or_nan(1.0, f64::NAN).is_nan());
        assert_eq!(max_or_nan(2.0, -3.0), 2.0);

        assert!(min_or_nan(f64::NAN, 1.0).is_nan());
        assert!(min_or_nan(1.0, f64::NAN).is_nan());
        assert_eq!(min_or_nan(2.0, -3.0), -3.0);

        assert!(floor_zero_preserving_nan(f64::NAN).is_nan());
        assert!(floor_zero_preserving_nan(f64::NEG_INFINITY).is_nan());
        assert_eq!(floor_zero_preserving_nan(f64::INFINITY), f64::INFINITY);
        let zero = floor_zero_preserving_nan(-0.0);
        assert_eq!(zero, 0.0);
        assert!(zero.is_sign_positive());
        assert_eq!(floor_zero_preserving_nan(-5.0), 0.0);
        assert_eq!(floor_zero_preserving_nan(5.0), 5.0);

        assert!(non_negative_sqrt(f64::NAN).is_nan());
        assert!(non_negative_sqrt(f64::NEG_INFINITY).is_nan());
        assert_eq!(non_negative_sqrt(f64::INFINITY), f64::INFINITY);
        assert_eq!(non_negative_sqrt(-1.0), 0.0);
        assert_eq!(non_negative_sqrt(9.0), 3.0);

        let empty = scaled_sum_or_nan(&[]);
        assert_eq!(empty, 0.0);
        assert!(empty.is_sign_positive());
        assert!(scaled_sum_or_nan(&[f64::MAX, f64::MAX]).is_nan());
        assert!(scaled_sum_or_nan(&[1.0, f64::NAN]).is_nan());
    }

    #[test]
    fn canonical_scaled_sum_is_bit_invariant_across_half_ulp_permutations_and_propagates_errors() {
        // Exact sum: 1 + 2^-53 + 3 * 2^-106 > 1 + 2^-53, so the nearest binary64
        // double is 1 + 2^-52 (0x3ff0_0000_0000_0001).
        let half_ulp = 2.0_f64.powi(-53);
        let tail = 2.0_f64.powi(-106);
        let mut fwd = [1.0, half_ulp, tail, tail, tail];
        let mut rev = [tail, tail, tail, half_ulp, 1.0];
        let mut mid = [tail, 1.0, tail, half_ulp, tail];

        let s_fwd = canonical_scaled_sum(&mut fwd).expect("finite half-ulp forward sum");
        let s_rev = canonical_scaled_sum(&mut rev).expect("finite half-ulp reverse sum");
        let s_mid = canonical_scaled_sum(&mut mid).expect("finite half-ulp mixed sum");
        assert_eq!(s_fwd.to_bits(), 0x3ff0_0000_0000_0001_u64);
        assert_eq!(s_fwd.to_bits(), s_rev.to_bits());
        assert_eq!(s_fwd.to_bits(), s_mid.to_bits());

        let mut fwd_or_nan = [1.0, half_ulp, tail, tail, tail];
        let mut rev_or_nan = [tail, tail, tail, half_ulp, 1.0];
        assert_eq!(
            canonical_scaled_sum_or_nan(&mut fwd_or_nan).to_bits(),
            canonical_scaled_sum_or_nan(&mut rev_or_nan).to_bits(),
        );
        assert_eq!(
            canonical_scaled_sum_or_nan(&mut [1.0, half_ulp, tail, tail, tail]).to_bits(),
            0x3ff0_0000_0000_0001_u64,
        );

        // Exact sum: 2^53 + 1 + 6e-16 > 2^53 + 1 (half-ULP midpoint between 2^53 and 2^53 + 2),
        // so the nearest binary64 double is 2^53 + 2 = 9_007_199_254_740_994 (0x4340_0000_0000_0001).
        let big = 9_007_199_254_740_992.0_f64;
        let mut dec_fwd = [big, 1.0, 1e-16, 1e-16, 1e-16, 1e-16, 1e-16, 1e-16];
        let mut dec_rev = dec_fwd;
        dec_rev.reverse();
        let d_fwd = canonical_scaled_sum(&mut dec_fwd).expect("finite 2^53 forward sum");
        let d_rev = canonical_scaled_sum(&mut dec_rev).expect("finite 2^53 reverse sum");
        assert_eq!(d_fwd.to_bits(), 0x4340_0000_0000_0001_u64);
        assert_eq!(d_fwd.to_bits(), d_rev.to_bits());

        // Empty slice returns +0.0.
        let empty = canonical_scaled_sum(&mut []).expect("empty sum");
        assert_eq!(empty, 0.0);
        assert!(empty.is_sign_positive());
        let empty_or_nan = canonical_scaled_sum_or_nan(&mut []);
        assert_eq!(empty_or_nan, 0.0);
        assert!(empty_or_nan.is_sign_positive());

        // Non-finite inputs and binary64 overflow return Err / NaN.
        assert!(canonical_scaled_sum(&mut [1.0, f64::NAN]).is_err());
        assert!(canonical_scaled_sum(&mut [1.0, f64::INFINITY]).is_err());
        assert!(canonical_scaled_sum(&mut [1.0, f64::NEG_INFINITY]).is_err());
        assert!(canonical_scaled_sum(&mut [f64::MAX, f64::MAX]).is_err());
        assert!(canonical_scaled_sum_or_nan(&mut [1.0, f64::NAN]).is_nan());
        assert!(canonical_scaled_sum_or_nan(&mut [1.0, f64::INFINITY]).is_nan());
        assert!(canonical_scaled_sum_or_nan(&mut [1.0, f64::NEG_INFINITY]).is_nan());
        assert!(canonical_scaled_sum_or_nan(&mut [f64::MAX, f64::MAX]).is_nan());
    }

    #[test]
    fn subnormal_reciprocal_boundary_near_f64_max_preserves_full_precision() {
        // scale = 5e307 has subnormal reciprocal inv_scale = 2e-308 < f64::MIN_POSITIVE (~2.225e-308).
        // With rho = 0.0 and equal opposite weights, exact norm is sqrt(2) * 5e307 = 7.071067811865475e307.
        let s = 5.0e307_f64;
        let expected = 7.071_067_811_865_475_e307_f64;
        let corr = correlated_norm(&[s, -s], |_, _| 0.0);
        let equi = equicorrelated_norm(&[s, -s], 0.0);
        let inter = inter_bucket_pairwise(&[(s, 0.0), (s, 0.0)], |_, _| 0.0);
        assert!((corr - expected).abs() / expected < 1e-15, "corr={corr}");
        assert!((equi - expected).abs() / expected < 1e-15, "equi={equi}");
        assert!((inter - expected).abs() / expected < 1e-15, "inter={inter}");
    }
}
