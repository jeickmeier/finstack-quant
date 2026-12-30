//! Checked upper-tail probabilities for joint restrictions and specification tests.

use super::beta::{ln_beta, log_regularized_beta_bounded, stirling_correction};
use super::logistic::softplus_unchecked as softplus;
use crate::math::distributions::{MAX_CHI_SQUARED_DF, incomplete_gamma::gamma_log_tail_direct};
use crate::math::log_ratio::checked_log_cross_ratio;
use crate::math::stats::MAX_EXACT_COUNT;
use crate::{Error, Result};
use std::f64::consts::{LN_2, TAU};

/// Return the upper-tail probability `P(F > x)` of a central Fisher F variable.
///
/// Evaluates the regularized beta tail on the survival side to preserve small
/// p-values. The final probability can round to zero or one.
///
/// # Arguments
///
/// * `x` - Nonnegative F statistic. Zero gives one and positive infinity gives zero.
/// * `df1` - Positive numerator degrees of freedom, at most 2^53.
/// * `df2` - Positive denominator degrees of freedom, at most 2^53.
///
/// # Errors
///
/// Returns a validation error for a negative or NaN statistic or invalid degrees
/// of freedom. Returns a computation error on unresolved beta geometry or
/// nonconvergence of the bounded continued fraction.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::f_survival;
/// assert!((f_survival(3.0, 2, 2)? - 0.25).abs() < 1e-14);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn f_survival(x: f64, df1: usize, df2: usize) -> Result<f64> {
    if x.is_nan()
        || x < 0.0
        || df1 == 0
        || df2 == 0
        || df1 > MAX_EXACT_COUNT
        || df2 > MAX_EXACT_COUNT
    {
        return Err(Error::Validation(format!(
            "F survival requires x >= 0 and positive df1, df2 <= 2^53, got x={x}, df1={df1}, df2={df2}"
        )));
    }
    f_survival_fractional(x, df1 as f64, df2 as f64)
}

/// Return the central F upper tail for real degrees of freedom, as in Welch ANOVA.
///
/// # Arguments
///
/// * `x` - Nonnegative F statistic, including positive infinity.
/// * `df1` - Numerator degrees of freedom in [1, 2^53].
/// * `df2` - Denominator degrees of freedom in [1, 2^53].
///
/// # Errors
///
/// Rejects invalid arguments or failure to resolve the incomplete beta tail.
pub fn f_survival_fractional(x: f64, df1: f64, df2: f64) -> Result<f64> {
    let allowed = 1.0..=MAX_EXACT_COUNT as f64;
    if x.is_nan() || x < 0.0 || !allowed.contains(&df1) || !allowed.contains(&df2) {
        return Err(Error::Validation(
            "F survival requires x >= 0 and df1, df2 in [1, 2^53]".into(),
        ));
    }
    if x == 0.0 {
        return Ok(1.0);
    }
    if x.is_infinite() {
        return Ok(0.0);
    }
    if df1.to_bits() == df2.to_bits() && x.to_bits() == 1.0_f64.to_bits() {
        return Ok(0.5);
    }
    // I_z(a,b), z = a/(a + b*x). Computing b*x or 1-z can overflow
    // or lose a small but significant coordinate before evaluating the tail.
    let a = 0.5 * df2;
    let b = 0.5 * df1;
    let log_odds = checked_log_cross_ratio(x, b, a, 1.0);
    let log_z = -softplus(log_odds);
    let log_remaining = -softplus(-log_odds);
    let log_front = if a.min(b) >= 10.0 && (0.5..=2.0).contains(&x) {
        // Cancel the large Stirling terms analytically near x = 1. The
        // ratios z / E[z] and (1-z) / E[1-z] are 1-b*t and 1+a*t.
        let t = (x - 1.0) / b.mul_add(x, a);
        let geometry = a.mul_add(
            crate::math::elementary::log1p(-b * t),
            b * crate::math::elementary::log1p(a * t),
        );
        geometry
            + 0.5 * crate::math::elementary::log(a * b / ((a + b) * TAU))
            + stirling_correction(a + b)
            - stirling_correction(a)
            - stirling_correction(b)
    } else {
        a.mul_add(log_z, b * log_remaining) - ln_beta(a, b)?
    };
    // Large, comparable dfs near the centre can take many more updates
    // than the Student-t fraction with its fixed half shape.
    Ok(crate::math::elementary::exp(log_regularized_beta_bounded(
        a,
        b,
        log_z,
        log_remaining,
        log_front,
        4096,
    )?))
}

/// Return the upper-tail probability `P(X > x)` for a central chi-squared variable.
///
/// Evaluates the regularized upper incomplete gamma function directly. The
/// final probability can round to zero or one.
///
/// # Arguments
///
/// * `x` - Nonnegative chi-squared statistic. Zero gives one and positive infinity gives zero.
/// * `df` - Positive degrees of freedom, at most [`MAX_CHI_SQUARED_DF`].
///
/// # Errors
///
/// Returns a validation error for a negative or NaN statistic or invalid degrees
/// of freedom. Returns a computation error if the bounded gamma calculation fails.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::special_functions::chi_squared_survival;
/// assert!((chi_squared_survival(2.0, 2)? - (-1.0_f64).exp()).abs() < 1e-14);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn chi_squared_survival(x: f64, df: usize) -> Result<f64> {
    if x.is_nan() || x < 0.0 || df == 0 || df as f64 > MAX_CHI_SQUARED_DF {
        return Err(Error::Validation(format!(
            "Chi-squared survival requires x >= 0 and 1 <= df <= {MAX_CHI_SQUARED_DF}, got x={x}, df={df}"
        )));
    }
    if x == 0.0 {
        return Ok(1.0);
    }
    let shape = 0.5 * df as f64;
    // Markov's inequality applied to exp(X/4) gives exp(shape*ln(2)-x/4).
    // Below exp(-746) even this upper bound rounds to zero. Avoid overflow
    // in the continued fraction for enormous statistics, including +∞.
    if 0.25 * x > shape.mul_add(LN_2, 746.0) {
        return Ok(0.0);
    }
    Ok(crate::math::elementary::exp(gamma_log_tail_direct(
        shape,
        0.5 * x,
        crate::math::elementary::log(x) - LN_2,
        false,
    )?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_f_tails_preserve_real_degrees_of_freedom() {
        // R 4.6.1: pf(x, df1, df2, lower.tail = FALSE).
        for (x, df1, df2, expected) in [
            (1.75, 4.5, 11.75, 0.202_100_887_498_080_78),
            (0.8, 2.0, 3.5, 0.517_453_429_259_552_3),
        ] {
            let actual = f_survival_fractional(x, df1, df2).unwrap();
            assert!((actual - expected).abs() < 2e-14);
        }
        for df in [f64::NAN, 0.0, -1.5, f64::INFINITY] {
            assert!(f_survival_fractional(1.0, df, 2.0).is_err());
            assert!(f_survival_fractional(1.0, 2.0, df).is_err());
        }
    }

    #[test]
    fn f_tails_match_independent_references() {
        // R 4.6.1: pf(x, df1, df2, lower.tail = FALSE). The final row uses
        // pbeta((1/5) / (1e308 + 1/5), 0.5, 2.5) to avoid overflow in R's df1*x.
        for (x, df1, df2, expected) in [
            (1e-12, 1, 25, 0.999_999_210_052_420_7),
            (0.5, 10, 25, 0.873_795_917_663_622_9),
            (3.5, 4, 20, 0.025_385_230_866_441_295),
            (7.8, 7, 89, 2.425_644_096_182_442e-7),
            (1000.0, 9, 80, 2.578_655_768_494_524_3e-78),
            (1e5, 1, 99, 1.465_232_191_365_715_6e-150),
            (1e6, 2, 100, 8.859_608_022_676_026e-216),
            (1e308, 5, 1, 7.592_133_796_450_1e-155),
        ] {
            let actual = f_survival(x, df1, df2).unwrap();
            assert!(
                (actual / expected - 1.0).abs() < 2e-12,
                "{x}, {df1}, {df2}: {actual:e}"
            );
        }
    }

    #[test]
    fn large_f_shapes_match_r_near_the_centre_and_in_the_tail() {
        // R 4.6.1: pf(x, df1, df2, lower.tail = FALSE).
        for (x, df1, df2, expected) in [
            (1.001, 1_000_000, 1_000_000, 0.308_625_549_571_08),
            (1.01, 1_000_000, 1_000_000, 3.259_790_737_270_265e-7),
            (1.12, 20_000, 10_000, 4.055_148_912_635_383e-11),
            (2.3, 3, 1_000_000, 0.075_155_019_721_198_37),
        ] {
            let actual = f_survival(x, df1, df2).unwrap();
            assert!(
                (actual / expected - 1.0).abs() < 1e-9,
                "{x}, {df1}, {df2}: {actual:e}"
            );
        }
    }

    #[test]
    fn chi_squared_tails_match_independent_references() {
        // R 4.6.1: pchisq(x, df, lower.tail = FALSE).
        for (x, df, expected) in [
            (1e-12, 1, 0.999_999_202_115_439_2),
            (3.84, 1, 0.050_043_521_248_705),
            (5.5, 3, 0.138_638_617_382_415_12),
            (17.6, 11, 0.091_338_216_245_442_54),
            (1000.0, 3, 1.799_420_876_531_447_6e-216),
            (1400.0, 3, 2.945_619_361_016_318_5e-303),
            (1e6, 1_000_000, 0.499_811_936_803_394_53),
        ] {
            let actual = chi_squared_survival(x, df).unwrap();
            assert!(
                (actual / expected - 1.0).abs() < 2e-12,
                "{x}, {df}: {actual:e}"
            );
        }
        let subnormal = chi_squared_survival(1450.0, 3).unwrap();
        assert!((subnormal / 4.163_167_523e-314 - 1.0).abs() < 2e-10);
    }

    #[test]
    fn survival_limits_and_invalid_requests() {
        for x in [0.0, -0.0, f64::from_bits(1)] {
            assert_eq!(f_survival(x, 1, 8).unwrap(), 1.0);
            assert_eq!(chi_squared_survival(x, 1).unwrap(), 1.0);
        }
        for x in [f64::MAX, f64::INFINITY] {
            assert_eq!(f_survival(x, 2, 10).unwrap(), 0.0);
            assert_eq!(chi_squared_survival(x, 1).unwrap(), 0.0);
        }
        assert_eq!(f_survival(1.0, 200_000, 200_000).unwrap(), 0.5);
        for x in [-1.0, f64::NEG_INFINITY, f64::NAN] {
            assert!(matches!(f_survival(x, 1, 2), Err(Error::Validation(_))));
            assert!(matches!(
                chi_squared_survival(x, 1),
                Err(Error::Validation(_))
            ));
        }
        assert!(f_survival(0.0, 0, 1).is_err());
        assert!(f_survival(f64::INFINITY, 1, 0).is_err());
        assert!(chi_squared_survival(f64::INFINITY, 0).is_err());
        assert!(chi_squared_survival(1.0, 100_000_001).is_err());
        // Near-unit beta coordinate beyond the continued fraction's
        // resolution guard must fail explicitly, never report a false endpoint.
        assert!(matches!(
            f_survival(8.0, 3, 1_000_000_000),
            Err(Error::Internal(_))
        ));
    }
}
