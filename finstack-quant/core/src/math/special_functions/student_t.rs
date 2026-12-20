//! Student-t cumulative distribution and quantile functions.
//!
//! Uses bounded regularized incomplete-beta evaluation from [`super::beta`] for
//! finite-`df` tails and a four-term Hill / Cornish-Fisher `1/df` asymptotic
//! expansion around the Gaussian kernel for large degrees of freedom
//! (`df >= 1e4` with `x² / df <= 1e-3` for the CDF or `z² / df <= 1e-3`
//! for a standard normal quantile `z`).

use super::beta::{HALF_LOG_2PI, inverse_beta, ln_beta_half, log_regularized_beta};
use super::logistic::softplus_unchecked as softplus;
use super::{norm_cdf_unchecked, standard_normal_inv_cdf};
use crate::math::elementary;
use crate::{Error, Result};
use std::f64::consts::LN_2;

/// Degrees-of-freedom threshold at or above which the 4-term Cornish-Fisher expansion
/// applies whenever `x² / df <= ASYMPTOTIC_RATIO_LIMIT`.
const LARGE_DF_THRESHOLD: f64 = 1e4;

/// Maximum `z² / df` (or `t² / df`) ratio for the 4-term Cornish-Fisher branch.
/// At `1e-3`, the omitted O((z² / df)^5) remainder is `< 1e-15`.
const ASYMPTOTIC_RATIO_LIMIT: f64 = 1e-3;

/// Four-term Cornish-Fisher expansion of the Student-t quantile `t(z, df)` around
/// standard normal variate `z` (Abramowitz & Stegun 26.7.5 / Hill ACM Alg. 396).
#[inline]
fn cornish_fisher_t_from_z(z: f64, df: f64) -> f64 {
    let z2 = z * z;
    let g1 = z * (z2 + 1.0) / 4.0;
    let g2 = z * ((5.0 * z2 + 16.0) * z2 + 3.0) / 96.0;
    let g3 = z * (((3.0 * z2 + 19.0) * z2 + 17.0) * z2 - 15.0) / 384.0;
    let g4 = z * ((((79.0 * z2 + 776.0) * z2 + 1482.0) * z2 - 1920.0) * z2 - 945.0) / 92_160.0;
    let inv = df.recip();
    z + inv * (g1 + inv * (g2 + inv * (g3 + inv * g4)))
}

/// Invert `cornish_fisher_t_from_z(z, df) == t` to machine precision via Newton
/// iteration so `student_t_cdf` and `student_t_inv_cdf` are exact mutual inverses
/// in the large-`df` asymptotic regime.
#[inline]
fn cornish_fisher_z_from_t(t: f64, df: f64) -> f64 {
    let inv = df.recip();
    let mut z = t - inv * (t * (t * t + 1.0) / 4.0);
    for _ in 0..4 {
        let z2 = z * z;
        let g1 = z * (z2 + 1.0) / 4.0;
        let g2 = z * ((5.0 * z2 + 16.0) * z2 + 3.0) / 96.0;
        let g3 = z * (((3.0 * z2 + 19.0) * z2 + 17.0) * z2 - 15.0) / 384.0;
        let g4 = z * ((((79.0 * z2 + 776.0) * z2 + 1482.0) * z2 - 1920.0) * z2 - 945.0) / 92_160.0;
        let residual = z + inv * (g1 + inv * (g2 + inv * (g3 + inv * g4))) - t;

        let dg1 = (3.0 * z2 + 1.0) / 4.0;
        let dg2 = ((25.0 * z2 + 48.0) * z2 + 3.0) / 96.0;
        let dg3 = (((21.0 * z2 + 95.0) * z2 + 51.0) * z2 - 15.0) / 384.0;
        let dg4 = ((((711.0 * z2 + 5432.0) * z2 + 7410.0) * z2 - 5760.0) * z2 - 945.0) / 92_160.0;
        let deriv = 1.0 + inv * (dg1 + inv * (dg2 + inv * (dg3 + inv * dg4)));

        let step = residual / deriv;
        z -= step;
        if step.abs() <= f64::EPSILON * z.abs().max(1.0) {
            break;
        }
    }
    z
}

/// Student-t cumulative distribution function.
///
/// Computes the CDF of the Student-t distribution with the specified degrees of freedom.
///
/// # Definition
///
/// ```text
/// F(x; ν) = P(T ≤ x) where T ~ t(ν)
/// ```
///
/// # Arguments
///
/// * `x` - Input value (any real number)
/// * `df` - Degrees of freedom (must be > 0)
///
/// # Returns
///
/// Cumulative probability F(x; df) ∈ (0, 1)
///
/// # Use Cases
///
/// - **Copula models**: Student-t copula tail dependence calculations
/// - **Credit modeling**: Heavy-tailed default correlation
/// - **Risk metrics**: VaR with fat tails
/// - **Statistical tests**: t-tests, confidence intervals
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::student_t_cdf;
///
/// // CDF at zero should be 0.5 (symmetric distribution)
/// assert!((student_t_cdf(0.0, 5.0).expect("valid checked inputs") - 0.5).abs() < 1e-6);
///
/// // High df approaches normal distribution
/// let t_cdf = student_t_cdf(1.96, 1000.0).expect("valid checked inputs");
/// assert!((t_cdf - 0.975).abs() < 0.01);
/// ```
///
/// # Implementation
///
/// Uses a bounded regularized incomplete beta fraction for general `df`, and a
/// four-term Cornish-Fisher asymptotic expansion around the standard normal CDF
/// when `df >= 1e4` and `x² / df <= 1e-3` (avoiding complement cancellation as
/// `df / (df + x²) -> 1`).
///
/// # Errors
/// Returns a validation error for NaN `x` or non-finite or nonpositive `df`.
/// Returns a computation error if the tail cannot be evaluated.
pub fn student_t_cdf(x: f64, df: f64) -> Result<f64> {
    if x.is_nan() || !df.is_finite() || df <= 0.0 {
        return Err(Error::Validation(
            "Student-t CDF requires a non-NaN variate and finite positive degrees of freedom df"
                .into(),
        ));
    }
    if x == 0.0 {
        return Ok(0.5);
    }
    if x.is_infinite() {
        return Ok(f64::from(x.is_sign_positive()));
    }
    if df >= LARGE_DF_THRESHOLD && x.abs() / df.sqrt() <= ASYMPTOTIC_RATIO_LIMIT.sqrt() {
        let z = cornish_fisher_z_from_t(x, df);
        return Ok(norm_cdf_unchecked(z));
    }
    let shape = checked_shape(df)?;
    let log_odds = 2.0 * elementary::log(x.abs()) - elementary::log(df);
    let log_beta_x = -softplus(log_odds);
    let log_beta_complement = -softplus(-log_odds);
    // Preserve the scaled logarithm even when the complementary argument
    // underflows before multiplication by a large shape.
    let scaled_log_beta_x = if log_odds < -700.0 {
        -elementary::exp(elementary::log(shape) + log_odds)
    } else {
        shape * log_beta_x
    };
    let log_front = scaled_log_beta_x + 0.5 * log_beta_complement - ln_beta_half(shape)?;
    let log_mass = log_regularized_beta(shape, 0.5, log_beta_x, log_beta_complement, log_front)?;
    let tail = elementary::exp(log_mass - LN_2);
    Ok(if x < 0.0 { tail } else { 1.0 - tail })
}

/// Inverse Student-t cumulative distribution function.
///
/// Computes the inverse CDF (quantile function) of the Student-t distribution.
///
/// # Arguments
///
/// * `p` - Probability in `[0, 1]`
/// * `df` - Degrees of freedom (must be finite and > 0)
///
/// # Returns
///
/// x such that F(x; df) = p (`-∞` at `p = 0.0`, `+∞` at `p = 1.0`).
///
/// # Domain-edge convention
///
/// Exact boundary probabilities `p == 0.0` and `p == 1.0` return
/// `Ok(f64::NEG_INFINITY)` and `Ok(f64::INFINITY)`. Strictly out-of-domain or
/// non-finite probabilities (`p < 0.0`, `p > 1.0`, `NaN`) return a validation
/// error instead of silently saturating.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::{student_t_inv_cdf, student_t_cdf};
///
/// // Inverse of median should be zero
/// assert!((student_t_inv_cdf(0.5, 5.0).expect("valid checked inputs") - 0.0).abs() < 1e-6);
///
/// // Round-trip test
/// let x = student_t_inv_cdf(0.95, 10.0).expect("valid checked inputs");
/// let p_back = student_t_cdf(x, 10.0).expect("valid checked inputs");
/// assert!((p_back - 0.95).abs() < 1e-6);
/// ```
///
/// # Implementation
///
/// Uses bounded inverse regularized incomplete beta refinement for general `df`,
/// and a four-term Cornish-Fisher `1/df` asymptotic expansion around
/// [`standard_normal_inv_cdf`] when `df >= 1e4` and `z² / df <= 1e-3`.
///
/// # Errors
/// Returns a validation error for non-finite or nonpositive `df` or for `p`
/// outside `[0, 1]`. Returns a computation error if the interior quantile
/// cannot be resolved or represented.
pub fn student_t_inv_cdf(p: f64, df: f64) -> Result<f64> {
    if !(0.0..=1.0).contains(&p) || !df.is_finite() || df <= 0.0 {
        return Err(Error::Validation(
            "Student-t quantile requires probability p in [0, 1] and finite positive degrees of freedom df".into(),
        ));
    }
    if p == 0.0 {
        return Ok(f64::NEG_INFINITY);
    }
    if p.to_bits() == 1.0_f64.to_bits() {
        return Ok(f64::INFINITY);
    }
    if p.to_bits() == 0.5_f64.to_bits() {
        return Ok(0.0);
    }
    if df >= LARGE_DF_THRESHOLD {
        let z = standard_normal_inv_cdf(p)?;
        if z * z <= ASYMPTOTIC_RATIO_LIMIT * df {
            let quantile = cornish_fisher_t_from_z(z, df);
            if !quantile.is_finite() || quantile == 0.0 {
                return Err(computation_error(
                    "quantile is outside the representable range",
                ));
            }
            return Ok(quantile);
        }
    }
    let shape = checked_shape(df)?;
    let target = 2.0 * p.min(1.0 - p);
    // For large shape, x = df / (df + t²) can be extremely close to
    // one even for ordinary tail probabilities. Solve for t² / (df + t²)
    // directly when the complementary probability is well conditioned.
    // The floor limits the absolute half-step at 1 to 2^-49 of the tail.
    let complementary = target > 0.5 || (shape >= 10.0 && target >= 1.0 / 32.0);
    let (a, b, probability) = if complementary {
        (0.5, shape, 1.0 - target)
    } else {
        (shape, 0.5, target)
    };
    let normalization = ln_beta_half(shape)?;
    let coordinate = inverse_beta(a, b, probability, normalization)?;
    if !(0.0 < coordinate && coordinate < 1.0) {
        return Err(computation_error("unresolved inverse beta coordinate"));
    }
    let log_x = elementary::log(coordinate);
    let log_complement = elementary::log1p(-coordinate);
    let log_odds = log_complement - log_x;
    let log_odds = if complementary { -log_odds } else { log_odds };
    let quantile = elementary::exp(0.5 * (elementary::log(df) + log_odds));
    if !quantile.is_finite() || quantile == 0.0 {
        return Err(computation_error(
            "quantile is outside the representable range",
        ));
    }
    Ok(if p < 0.5 { -quantile } else { quantile })
}

fn checked_shape(df: f64) -> Result<f64> {
    let shape = df / 2.0;
    if shape <= 0.0 {
        return Err(computation_error("degrees of freedom halve to zero"));
    }
    Ok(shape)
}

fn log_pdf_with_scale(x: f64, df: f64, scale_denom: f64, log_norm: f64) -> Result<f64> {
    if x == 0.0 {
        return Ok(log_norm);
    }
    let ax = x.abs();
    let root = scale_denom.sqrt();
    let r = ax / root;
    let penalty = if r.is_finite() && r > 1e-140 && r < 1e140 {
        0.5 * (df + 1.0) * elementary::log1p(r * r)
    } else if r.is_finite() && r <= 1e-140 {
        0.5 * ((df + 1.0) / scale_denom) * (x * x)
    } else {
        let log_term = softplus(2.0 * elementary::log(ax) - elementary::log(scale_denom));
        0.5 * (df + 1.0) * log_term
    };
    let result = log_norm - penalty;
    if !result.is_finite() {
        return Err(computation_error(
            "Student-t log-density is outside the representable range",
        ));
    }
    Ok(result)
}

/// Evaluate the Student-t log normalization constant
/// `ln Gamma((df + 1) / 2) - ln Gamma(df / 2) - 0.5 ln(df * pi)`.
///
/// Uses Stirling cancellation for `df >= 2e4` so large degrees of freedom
/// converge smoothly to `-0.5 * ln(2 * pi)` without subtracting large log-Gamma
/// values.
///
/// # Arguments
///
/// * `df` - Finite, strictly positive degrees of freedom (`> 0`).
///
/// # Returns
///
/// Finite log-density at `x = 0` for the ordinary Student-t distribution.
///
/// # Errors
///
/// Returns a validation error if `df` is non-finite or non-positive, or a
/// computation error if the normalizer cannot be represented.
pub fn student_t_log_normalizer(df: f64) -> Result<f64> {
    if !df.is_finite() || df <= 0.0 {
        return Err(Error::Validation(
            "Student-t log-normalizer requires finite positive degrees of freedom df".into(),
        ));
    }
    let shape = checked_shape(df)?;
    let result = if shape >= LARGE_DF_THRESHOLD {
        let inv = shape.recip();
        -HALF_LOG_2PI - inv * (0.125 - inv * inv / 192.0)
    } else {
        -ln_beta_half(shape)? - 0.5 * elementary::log(df)
    };
    if !result.is_finite() {
        return Err(computation_error(
            "Student-t log-normalizer is outside the representable range",
        ));
    }
    Ok(result)
}

/// Evaluate the ordinary Student-t log probability density `ln f(x; df)`.
///
/// Avoids intermediate overflow in `x² / df` and large-`df` log-Gamma
/// cancellation.
///
/// # Arguments
///
/// * `x` - Finite evaluation point.
/// * `df` - Finite, strictly positive degrees of freedom (`> 0`).
///
/// # Returns
///
/// Finite log probability density at `x`.
///
/// # Errors
///
/// Returns a validation error if `x` is non-finite or `df` is non-finite or
/// non-positive, or a computation error if the log-density cannot be
/// represented.
pub fn student_t_log_pdf(x: f64, df: f64) -> Result<f64> {
    if !x.is_finite() || !df.is_finite() || df <= 0.0 {
        return Err(Error::Validation(
            "Student-t log-PDF requires finite variate x and finite positive degrees of freedom df"
                .into(),
        ));
    }
    let log_norm = student_t_log_normalizer(df)?;
    log_pdf_with_scale(x, df, df, log_norm)
}

/// Evaluate the unit-variance Student-t log normalization constant for
/// standardized variates `Z = sqrt((df - 2) / df) * T` with `df > 2`.
///
/// # Arguments
///
/// * `df` - Finite degrees of freedom strictly greater than `2`.
///
/// # Returns
///
/// Finite log-density at `z = 0` for unit-variance Student-t innovations.
///
/// # Errors
///
/// Returns a validation error if `df` is non-finite or `<= 2`, or a
/// computation error if the normalizer cannot be represented.
pub fn student_t_unit_variance_log_normalizer(df: f64) -> Result<f64> {
    if !df.is_finite() || df <= 2.0 {
        return Err(Error::Validation(
            "Unit-variance Student-t requires finite degrees of freedom df > 2".into(),
        ));
    }
    let adj = elementary::log1p(-2.0 / df);
    let result = if !adj.is_finite() {
        return Err(computation_error(
            "unit-variance Student-t adjustment is not representable",
        ));
    } else {
        student_t_log_normalizer(df)? - 0.5 * adj
    };
    if !result.is_finite() {
        return Err(computation_error(
            "unit-variance Student-t log-normalizer is outside the representable range",
        ));
    }
    Ok(result)
}

/// Evaluate the unit-variance Student-t log probability density for a
/// standardized variate `z` (`Var(Z) = 1`) with `df > 2`.
///
/// # Arguments
///
/// * `z` - Finite standardized variate.
/// * `df` - Finite degrees of freedom strictly greater than `2`.
///
/// # Returns
///
/// Finite log probability density at `z`.
///
/// # Errors
///
/// Returns a validation error if `z` is non-finite or `df` is non-finite or
/// `<= 2`, or a computation error if the log-density cannot be represented.
pub fn student_t_unit_variance_log_pdf(z: f64, df: f64) -> Result<f64> {
    if !z.is_finite() || !df.is_finite() || df <= 2.0 {
        return Err(Error::Validation(
            "Unit-variance Student-t log-PDF requires finite z and finite df > 2".into(),
        ));
    }
    let log_norm = student_t_unit_variance_log_normalizer(df)?;
    let scale_denom = df - 2.0;
    if !scale_denom.is_finite() || scale_denom <= 0.0 {
        return Err(computation_error(
            "unit-variance Student-t degrees of freedom underflowed to 2",
        ));
    }
    log_pdf_with_scale(z, df, scale_denom, log_norm)
}

/// Evaluate `E[|Z|]` where `Z` has the unit-variance Student-t distribution
/// (`df > 2`), in log space without large-`df` Gamma overflow.
///
/// # Arguments
///
/// * `df` - Finite degrees of freedom strictly greater than `2`.
///
/// # Returns
///
/// Positive first absolute moment `E[|Z|]`, approaching `sqrt(2 / pi)` as
/// `df -> infinity`.
///
/// # Errors
///
/// Returns a validation error if `df` is non-finite or `<= 2`, or a
/// computation error if the moment cannot be represented.
pub fn student_t_unit_variance_abs_moment(df: f64) -> Result<f64> {
    let log_norm = student_t_unit_variance_log_normalizer(df)?;
    let log_ratio = elementary::log1p(-1.0 / (df - 1.0));
    let val = elementary::exp(log_norm + LN_2 + log_ratio);
    if !val.is_finite() || val <= 0.0 {
        return Err(computation_error(
            "unit-variance Student-t absolute moment is outside the representable range",
        ));
    }
    Ok(val)
}

fn computation_error(message: &str) -> Error {
    Error::Internal(format!("Student-t distribution: {message}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn cauchy_tail_stays_positive_past_square_overflow() {
        let magnitude = 1e200_f64;
        let reference = 3.1830988618379067e-201; // 50-digit Cauchy survival.
        let actual = student_t_cdf(-magnitude, 1.0).expect("representable Cauchy tail");
        assert!((actual / reference - 1.0).abs() < 8e-14);
    }

    #[test]
    fn inverse_rejects_unresolved_tail() {
        assert!(student_t_inv_cdf(1e-12, 0.01).is_err());
    }

    #[test]
    fn inverse_refines_small_beta_coordinates_after_absolute_step_test() {
        let p = 0.499_999_95;
        let reference = -1.5707963259681117e-7; // Cauchy inverse at the binary64 input.
        let actual = student_t_inv_cdf(p, 1.0).expect("Cauchy quantile near the median");
        assert!((actual / reference - 1.0).abs() < 2e-8);
    }

    #[test]
    fn inverse_converges_for_monte_carlo_sample_sizes() {
        // Independent reference values from 60-digit exact Student-t.
        for (df, reference) in [
            (7_999.0, -1.960_260_599_632_775_8),
            (49_999.0, -1.960_011_432_042_652_5),
            (999_999.0, -1.959_966_356_816_479_1),
        ] {
            for (p, reference) in [(0.025, reference), (0.975, -reference)] {
                let quantile = student_t_inv_cdf(p, df).expect("finite Student-t CI quantile");
                let probability = student_t_cdf(quantile, df).expect("finite Student-t tail");
                assert!((quantile - reference).abs() < 1e-10);
                assert!((probability - p).abs() < 5e-10);
            }
        }
    }

    #[test]
    fn high_df_student_t_matches_exact_references_and_is_smooth_across_seam() {
        // 60-digit Decimal exact Student-t references for df in [1e5, 1e18].
        let refs = [
            (1e5_f64, -1.959_987_707_534_609_7, 0.975_000_718_402_849_2),
            (1.4e7_f64, -1.959_964_153_988_013_7, 0.975_002_094_948_610_7),
            (1.5e7_f64, -1.959_964_142_691_482_2, 0.975_002_095_608_821_9),
            (3e7_f64, -1.959_964_063_615_765_1, 0.975_002_100_230_300_8),
            (1e12_f64, -1.959_963_984_542_426_6, 0.975_002_104_851_641),
            (1e18_f64, -1.959_963_984_540_054_3, 0.975_002_104_851_779_5),
        ];
        for (df, expected_q, expected_c) in refs {
            let q = student_t_inv_cdf(0.025, df).expect("high-df quantile should succeed");
            let c = student_t_cdf(1.96, df).expect("high-df CDF should succeed");
            assert!(
                (q - expected_q).abs() < 1e-12,
                "df={df}: q={q}, expected={expected_q}"
            );
            assert!(
                (c - expected_c).abs() < 1e-12,
                "df={df}: c={c}, expected={expected_c}"
            );
        }

        // Smooth transition across adjacent doubles at both the df = 1e4 switch
        // seam and df = 1e5 (< 1e-13 jump).
        for seam in [1e4_f64, 1e5_f64] {
            let q_below = student_t_inv_cdf(0.025, seam.next_down()).unwrap();
            let q_at = student_t_inv_cdf(0.025, seam).unwrap();
            assert!(
                (q_at - q_below).abs() < 1e-12,
                "quantile seam jump at df={seam}: below={q_below}, at={q_at}"
            );

            let c_below = student_t_cdf(1.96, seam.next_down()).unwrap();
            let c_at = student_t_cdf(1.96, seam).unwrap();
            assert!(
                (c_at - c_below).abs() < 1e-13,
                "CDF seam jump at df={seam}: below={c_below}, at={c_at}"
            );
        }

        // Far tail at df = 1e18 resolves cleanly instead of fabricating 0.5 or failing.
        let far_tail = student_t_cdf(-8.0, 1e18).expect("high-df far tail resolves");
        assert!((far_tail - 6.220_960_574_271_791e-16).abs() / 6.220_960_574_271_791e-16 < 1e-12);
    }

    #[test]
    fn direct_beta_rejects_tail_geometry_lost_when_rounding_near_one() {
        // Direct incomplete-beta evaluation still fails closed when x rounds to 1.0
        // and complement precision is lost.
        let a = 5e17_f64;
        let b = 0.5_f64;
        // Decimal beta coordinates at t=8 and df=1e18. The half-beta
        // normalizer uses the Stirling ratio through the inverse shape term.
        let log_x = -6.399999999999999e-17;
        let log_comp = -37.28764859053315;
        let log_front = -30.839496991524836;
        assert!(log_regularized_beta(a, b, log_x, log_comp, log_front).is_err());
    }

    #[test]
    fn student_t_normalizer_and_log_pdf_match_cauchy_gaussian_and_large_x() {
        // df = 1 is standard Cauchy: normalizer = -ln(pi).
        let cauchy = student_t_log_normalizer(1.0).expect("cauchy normalizer");
        assert!((cauchy + PI.ln()).abs() < 1e-15);

        // Large df approaches standard normal normalizer -0.5 * ln(2 * pi).
        let norm_hi = student_t_log_normalizer(1e12).expect("high df normalizer");
        assert!((norm_hi + HALF_LOG_2PI).abs() < 1e-12);

        // Extreme x does not overflow x^2 / df inside student_t_log_pdf.
        let lp_extreme = student_t_log_pdf(1e200, 5.0).expect("extreme x finite");
        assert!(lp_extreme.is_finite() && lp_extreme < -2700.0);

        // Unit-variance domain checks and large-df limit.
        assert!(student_t_unit_variance_log_normalizer(2.0).is_err());
        assert!(student_t_unit_variance_abs_moment(2.0).is_err());
        assert!((student_t_unit_variance_abs_moment(6.0).expect("df=6") - 0.75).abs() < 1e-14);
        let gauss_abs_mean = (2.0 / PI).sqrt();
        let hi_abs_mean = student_t_unit_variance_abs_moment(1e10).expect("df=1e10");
        assert!((hi_abs_mean - gauss_abs_mean).abs() < 1e-10);
        let lp_unit = student_t_unit_variance_log_pdf(1.5, 6.0).expect("unit pdf");
        let lp_raw = student_t_log_pdf(1.5 * (6.0_f64 / 4.0).sqrt(), 6.0).expect("raw pdf")
            + 0.5 * (6.0_f64 / 4.0).ln();
        assert!((lp_unit - lp_raw).abs() < 1e-14);
    }
}
