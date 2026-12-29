//! Shared crate-internal quadratic aggregation and NaN-preserving math primitives.
//!
//! Used by ISDA SIMM (`calculators::im::simm`), Basel FRTB SBA (`regulatory::frtb`),
//! SA-CCR (`regulatory::sa_ccr`), and sensitivity summary helpers so numerical
//! scaling, compensated summation, and `NaN` propagation live in one place.

use finstack_quant_core::math::scaled::{ScaledFloat, scaled_float_sum};
use finstack_quant_core::math::stats::exact;
use finstack_quant_core::math::summation::scaled_sum;
use num_bigint::{BigInt, Sign};
use num_rational::BigRational;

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

const CANCELLATION_BITS: i32 = 26;

fn push_weighted_product(
    r: f64,
    a: ScaledFloat,
    b: ScaledFloat,
    terms: &mut Vec<ScaledFloat>,
    max_term_exp: &mut i32,
) {
    if r == 0.0 || a.is_zero() || b.is_zero() {
        return;
    }
    let [p_hi, p_lo] = a.mul_exact(b);
    if r.to_bits() == 1.0_f64.to_bits() {
        *max_term_exp = (*max_term_exp).max(p_hi.exponent());
        terms.push(p_hi);
        if !p_lo.is_zero() {
            terms.push(p_lo);
        }
    } else if r.to_bits() == (-1.0_f64).to_bits() {
        *max_term_exp = (*max_term_exp).max(p_hi.exponent());
        terms.push(p_hi.neg_scaled());
        if !p_lo.is_zero() {
            terms.push(p_lo.neg_scaled());
        }
    } else {
        let r_sf = ScaledFloat::new(r);
        let [q_hi, q_lo] = r_sf.mul_exact(p_hi);
        *max_term_exp = (*max_term_exp).max(q_hi.exponent());
        terms.push(q_hi);
        if !q_lo.is_zero() {
            terms.push(q_lo);
        }
        if !p_lo.is_zero() {
            let e = r_sf.mul_scaled(p_lo);
            if !e.is_zero() {
                terms.push(e);
            }
        }
    }
}

fn correlated_norm_exact(ws: &[f64], rho: &impl Fn(usize, usize) -> f64) -> f64 {
    let mut qs = Vec::with_capacity(ws.len());
    for &w in ws {
        let Ok(q) = exact::rational(w) else {
            return f64::NAN;
        };
        qs.push(q);
    }
    let mut total = BigRational::from_integer(BigInt::from(0_u8));
    for (i, q_i) in qs.iter().enumerate() {
        let mut row = q_i.clone();
        for (j, q_j) in qs.iter().enumerate() {
            if i == j {
                continue;
            }
            let r = rho(i, j);
            if !r.is_finite() {
                return f64::NAN;
            }
            if r == 0.0 {
                continue;
            }
            if r.to_bits() == 1.0_f64.to_bits() {
                row += q_j;
            } else if r.to_bits() == (-1.0_f64).to_bits() {
                row -= q_j;
            } else {
                let Ok(r_q) = exact::rational(r) else {
                    return f64::NAN;
                };
                row += r_q * q_j;
            }
        }
        total += q_i * row;
    }
    match total.numer().sign() {
        Sign::NoSign | Sign::Minus => 0.0,
        Sign::Plus => exact::rational_sqrt(&total).unwrap_or(f64::NAN),
    }
}

/// Correlated quadratic-form norm `sqrt(max(0, Σ_i Σ_j ρ(i, j) · ws_i · ws_j))`.
///
/// The diagonal is always taken as `1`; `rho` is only consulted for `i != j`.
/// Uses error-free [`ScaledFloat::mul_exact`] product splitting with
/// [`scaled_float_sum`] and falls back to exact [`BigRational`] evaluation on
/// heavy cancellation so near-offsetting products never lose surviving bits.
///
/// # Arguments
///
/// * `ws` - Weighted sensitivities in canonical order.
/// * `rho` - Correlation between distinct indices `i` and `j`.
pub(crate) fn correlated_norm(ws: &[f64], rho: impl Fn(usize, usize) -> f64) -> f64 {
    if ws.iter().any(|v| !v.is_finite()) {
        return f64::NAN;
    }
    if ws.is_empty() {
        return 0.0;
    }
    if let [v] = *ws {
        return v.abs();
    }
    if ws.iter().all(|&v| v == 0.0) {
        return 0.0;
    }
    let ws_sf: Vec<ScaledFloat> = ws.iter().copied().map(ScaledFloat::new).collect();
    let n = ws_sf.len();
    if n <= 64 {
        let mut terms = Vec::with_capacity(n * n * 2);
        let mut max_term_exp = i32::MIN;
        for (i, &w_i) in ws_sf.iter().enumerate() {
            for (j, &w_j) in ws_sf.iter().enumerate() {
                let r = if i == j { 1.0 } else { rho(i, j) };
                if !r.is_finite() {
                    return f64::NAN;
                }
                push_weighted_product(r, w_i, w_j, &mut terms, &mut max_term_exp);
            }
        }
        if max_term_exp == i32::MIN {
            return 0.0;
        }
        let Ok(total) = scaled_float_sum(terms) else {
            return f64::NAN;
        };
        if !total.is_zero() && total.exponent() > max_term_exp.saturating_sub(CANCELLATION_BITS) {
            if total.significand() <= 0.0 {
                0.0
            } else {
                total
                    .sqrt()
                    .and_then(ScaledFloat::to_f64)
                    .unwrap_or(f64::NAN)
            }
        } else {
            correlated_norm_exact(ws, &rho)
        }
    } else {
        let mut outer_terms = Vec::with_capacity(n * 2);
        let mut row_terms = Vec::with_capacity(n * 2);
        let mut max_term_exp = i32::MIN;
        let mut row_cancelled = false;
        for (i, &w_i) in ws_sf.iter().enumerate() {
            row_terms.clear();
            let mut row_max_exp = i32::MIN;
            for (j, &w_j) in ws_sf.iter().enumerate() {
                let r = if i == j { 1.0 } else { rho(i, j) };
                if !r.is_finite() {
                    return f64::NAN;
                }
                if r == 0.0 || w_j.is_zero() {
                    continue;
                }
                if r.to_bits() == 1.0_f64.to_bits() {
                    row_max_exp = row_max_exp.max(w_j.exponent());
                    row_terms.push(w_j);
                } else if r.to_bits() == (-1.0_f64).to_bits() {
                    row_max_exp = row_max_exp.max(w_j.exponent());
                    row_terms.push(w_j.neg_scaled());
                } else {
                    let [q_hi, q_lo] = ScaledFloat::new(r).mul_exact(w_j);
                    row_max_exp = row_max_exp.max(q_hi.exponent());
                    row_terms.push(q_hi);
                    if !q_lo.is_zero() {
                        row_terms.push(q_lo);
                    }
                }
            }
            if row_max_exp == i32::MIN {
                continue;
            }
            let Ok(inner) = scaled_float_sum(row_terms.iter().copied()) else {
                return f64::NAN;
            };
            if !w_i.is_zero() {
                if inner.is_zero()
                    || inner.exponent() <= row_max_exp.saturating_sub(CANCELLATION_BITS)
                {
                    row_cancelled = true;
                }
                max_term_exp = max_term_exp.max(w_i.exponent().saturating_add(row_max_exp));
                let [p_hi, p_lo] = w_i.mul_exact(inner);
                outer_terms.push(p_hi);
                if !p_lo.is_zero() {
                    outer_terms.push(p_lo);
                }
            }
        }
        if max_term_exp == i32::MIN {
            return 0.0;
        }
        let Ok(total) = scaled_float_sum(outer_terms) else {
            return f64::NAN;
        };
        if !row_cancelled
            && !total.is_zero()
            && total.exponent() > max_term_exp.saturating_sub(CANCELLATION_BITS)
        {
            if total.significand() <= 0.0 {
                0.0
            } else {
                total
                    .sqrt()
                    .and_then(ScaledFloat::to_f64)
                    .unwrap_or(f64::NAN)
            }
        } else {
            correlated_norm_exact(ws, &rho)
        }
    }
}

fn equicorrelated_norm_exact(ws: &[f64], rho: f64) -> f64 {
    let Ok(rho_q) = exact::rational(rho) else {
        return f64::NAN;
    };
    let one_minus_rho = BigRational::from_integer(BigInt::from(1_u8)) - &rho_q;
    let mut sum_q = BigRational::from_integer(BigInt::from(0_u8));
    let mut sum_sq_q = BigRational::from_integer(BigInt::from(0_u8));
    for &w in ws {
        let Ok(q) = exact::rational(w) else {
            return f64::NAN;
        };
        sum_sq_q += &q * &q;
        sum_q += q;
    }
    let total = one_minus_rho * sum_sq_q + rho_q * (&sum_q * &sum_q);
    match total.numer().sign() {
        Sign::NoSign | Sign::Minus => 0.0,
        Sign::Plus => exact::rational_sqrt(&total).unwrap_or(f64::NAN),
    }
}

/// O(n) scaled equicorrelation norm `sqrt(max(0, (1 - rho) * Σ ws_i² + rho * (Σ ws_i)²))`.
///
/// Uses exponent-separated [`ScaledFloat`] arithmetic with error-free product
/// splitting and falls back to exact O(n) [`BigRational`] evaluation on heavy
/// cancellation. Rejects non-finite `ws`, non-finite `rho`, or `rho` outside
/// `[-1.0, 1.0]` by returning `f64::NAN`.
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
    if ws.iter().all(|&v| v == 0.0) {
        return 0.0;
    }
    let mut ws_sf = Vec::with_capacity(ws.len());
    let mut sq_terms = Vec::with_capacity(ws.len() * 2);
    let mut max_w_exp = i32::MIN;
    for &v in ws {
        let w = ScaledFloat::new(v);
        if !w.is_zero() {
            max_w_exp = max_w_exp.max(w.exponent());
            let [s_hi, s_lo] = w.mul_exact(w);
            sq_terms.push(s_hi);
            if !s_lo.is_zero() {
                sq_terms.push(s_lo);
            }
        }
        ws_sf.push(w);
    }
    let Ok(sum_sq) = scaled_float_sum(sq_terms) else {
        return f64::NAN;
    };
    if rho == 0.0 {
        return sum_sq
            .sqrt()
            .and_then(ScaledFloat::to_f64)
            .unwrap_or(f64::NAN);
    }
    let Ok(sum_w) = scaled_float_sum(ws_sf) else {
        return f64::NAN;
    };
    let sum_w_cancelled =
        sum_w.is_zero() || sum_w.exponent() <= max_w_exp.saturating_sub(CANCELLATION_BITS);
    if !sum_w_cancelled {
        let mut quad_terms = Vec::with_capacity(6);
        let mut max_quad_exp = i32::MIN;
        let one = ScaledFloat::new(1.0);
        push_weighted_product(1.0 - rho, sum_sq, one, &mut quad_terms, &mut max_quad_exp);
        push_weighted_product(rho, sum_w, sum_w, &mut quad_terms, &mut max_quad_exp);
        if max_quad_exp == i32::MIN {
            return 0.0;
        }
        let Ok(quad) = scaled_float_sum(quad_terms) else {
            return f64::NAN;
        };
        if !quad.is_zero() && quad.exponent() > max_quad_exp.saturating_sub(CANCELLATION_BITS) {
            return if quad.significand() <= 0.0 {
                0.0
            } else {
                quad.sqrt()
                    .and_then(ScaledFloat::to_f64)
                    .unwrap_or(f64::NAN)
            };
        }
    }
    equicorrelated_norm_exact(ws, rho)
}

/// Sign-preserving outcome of an inter-bucket quadratic form evaluation.
pub(crate) enum InterBucketQuadratic {
    /// Non-negative quadratic form, already converted to its square-root norm.
    NonNegative(f64),
    /// Strictly negative quadratic form (triggers MAR21.6 capped-S fallback).
    Negative,
    /// Non-finite input, correlation, or out-of-range result.
    Invalid,
}

fn inter_bucket_quadratic_exact(
    bucket_results: &[BucketResult],
    gamma: &impl Fn(usize, usize) -> f64,
) -> InterBucketQuadratic {
    let mut s_qs = Vec::with_capacity(bucket_results.len());
    let mut total = BigRational::from_integer(BigInt::from(0_u8));
    for &(k, s) in bucket_results {
        let (Ok(k_q), Ok(s_q)) = (exact::rational(k), exact::rational(s)) else {
            return InterBucketQuadratic::Invalid;
        };
        total += &k_q * &k_q;
        s_qs.push(s_q);
    }
    for (i, s_i) in s_qs.iter().enumerate() {
        let mut row = BigRational::from_integer(BigInt::from(0_u8));
        for (j, s_j) in s_qs.iter().enumerate() {
            if i == j {
                continue;
            }
            let g = gamma(i, j);
            if !g.is_finite() {
                return InterBucketQuadratic::Invalid;
            }
            if g == 0.0 {
                continue;
            }
            if g.to_bits() == 1.0_f64.to_bits() {
                row += s_j;
            } else if g.to_bits() == (-1.0_f64).to_bits() {
                row -= s_j;
            } else {
                let Ok(g_q) = exact::rational(g) else {
                    return InterBucketQuadratic::Invalid;
                };
                row += g_q * s_j;
            }
        }
        total += s_i * row;
    }
    match total.numer().sign() {
        Sign::Minus => InterBucketQuadratic::Negative,
        Sign::NoSign => InterBucketQuadratic::NonNegative(0.0),
        Sign::Plus => exact::rational_sqrt(&total).map_or(
            InterBucketQuadratic::Invalid,
            InterBucketQuadratic::NonNegative,
        ),
    }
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
    match inter_bucket_quadratic(bucket_results, gamma) {
        InterBucketQuadratic::NonNegative(norm) => norm,
        InterBucketQuadratic::Negative => 0.0,
        InterBucketQuadratic::Invalid => f64::NAN,
    }
}

/// Signed inter-bucket quadratic form evaluated with error-free product
/// splitting and exact [`BigRational`] fallback on heavy cancellation.
///
/// # Arguments
///
/// * `bucket_results` - `(K_b, S_b)` per bucket in canonical order.
/// * `gamma` - Inter-bucket correlation (or pairwise weight) for `b != c`.
pub(crate) fn inter_bucket_quadratic(
    bucket_results: &[BucketResult],
    gamma: impl Fn(usize, usize) -> f64,
) -> InterBucketQuadratic {
    for &(k, s) in bucket_results {
        if !k.is_finite() || !s.is_finite() {
            return InterBucketQuadratic::Invalid;
        }
    }
    if bucket_results.is_empty() {
        return InterBucketQuadratic::NonNegative(0.0);
    }
    if let [(k, _)] = *bucket_results {
        return InterBucketQuadratic::NonNegative(k.abs());
    }
    let n = bucket_results.len();
    let mut terms = Vec::with_capacity(n * n * 2);
    let mut max_term_exp = i32::MIN;
    let ks: Vec<ScaledFloat> = bucket_results
        .iter()
        .map(|&(k, _)| ScaledFloat::new(k))
        .collect();
    let ss: Vec<ScaledFloat> = bucket_results
        .iter()
        .map(|&(_, s)| ScaledFloat::new(s))
        .collect();
    for i in 0..n {
        push_weighted_product(1.0, ks[i], ks[i], &mut terms, &mut max_term_exp);
        for (j, &s_j) in ss.iter().enumerate() {
            if i == j {
                continue;
            }
            let g = gamma(i, j);
            if !g.is_finite() {
                return InterBucketQuadratic::Invalid;
            }
            push_weighted_product(g, ss[i], s_j, &mut terms, &mut max_term_exp);
        }
    }
    if max_term_exp == i32::MIN {
        return InterBucketQuadratic::NonNegative(0.0);
    }
    let Ok(total) = scaled_float_sum(terms) else {
        return InterBucketQuadratic::Invalid;
    };
    if !total.is_zero() && total.exponent() > max_term_exp.saturating_sub(CANCELLATION_BITS) {
        if total.significand() < 0.0 {
            InterBucketQuadratic::Negative
        } else {
            total.sqrt().and_then(ScaledFloat::to_f64).map_or(
                InterBucketQuadratic::Invalid,
                InterBucketQuadratic::NonNegative,
            )
        }
    } else {
        inter_bucket_quadratic_exact(bucket_results, &gamma)
    }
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

    #[test]
    fn near_offset_quadratic_forms_recover_exact_unit_norm() {
        assert_eq!(
            correlated_norm(&[1_000_000_000.0, -999_999_999.0], |_, _| 1.0),
            1.0
        );
        assert_eq!(correlated_norm(&[1e16, 1.0, -1e16], |_, _| 1.0), 1.0);

        // Large-n (n > 64) row-factored path.
        let mut many = vec![0.0; 70];
        many[0] = 1_000_000_000.0;
        many[1] = -999_999_999.0;
        assert_eq!(correlated_norm(&many, |_, _| 1.0), 1.0);

        // Exact f64 integers below 2^53 whose difference is 1.0.
        assert_eq!(
            equicorrelated_norm(&[1_000_000_000.0, -999_999_999.0], 1.0),
            1.0
        );
        assert_eq!(
            equicorrelated_norm(&[3_000_000_000_000_000.0, -2_999_999_999_999_999.0], 1.0),
            1.0
        );
        assert_eq!(
            equicorrelated_norm(&[1_000_000_000.0, 999_999_999.0], -1.0),
            1.0
        );

        assert_eq!(
            inter_bucket_pairwise(
                &[
                    (1_000_000_000.0, 1_000_000_000.0),
                    (999_999_999.0, -999_999_999.0),
                ],
                |_, _| 1.0,
            ),
            1.0
        );

        // Non-finite correlation must still propagate NaN even alongside zero weights.
        assert!(correlated_norm(&[1.0, 0.0], |_, _| f64::NAN).is_nan());
    }
}
