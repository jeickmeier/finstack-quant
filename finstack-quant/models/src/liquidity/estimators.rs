//! Spread and illiquidity estimators.
//!
//! Ordinary observations use compensated sums. Exact rational reconstruction
//! resolves ambiguous covariance signs and extreme return scales.
//! # References
//!
//! - Roll, R. (1984). "A Simple Implicit Measure of the Effective Bid-Ask
//!   Spread in an Efficient Market." *Journal of Finance*, 39(4).
//! - Amihud, Y. (2002). "Illiquidity and Stock Returns: Cross-Section and
//!   Time-Series Effects." *Journal of Financial Markets*, 5(1).

use super::impact::Scaled;
use finstack_quant_core::math::stats::exact::{rational, rational_sqrt, sum};
use finstack_quant_core::math::summation::{NeumaierAccumulator, neumaier_sum};
use finstack_quant_core::{Error, Result};

/// Estimate Roll's relative full spread using the common sample mean and
/// N−1 adjacent pairs. A valid short sample or nonnegative covariance
/// gives `None`. Malformed samples and unresolved arithmetic are errors.
///
/// # Arguments
///
/// * `returns` - Contiguous chronological simple decimal returns on positive
///   transaction prices, each finite and above −1, at one chosen cadence.
pub fn roll_effective_spread(returns: &[f64]) -> Result<Option<f64>> {
    let mut scale = 0.0_f64;
    for &r in returns {
        if !r.is_finite() || r <= -1.0 {
            return Err(super::invalid_input(
                "Roll returns must be finite and greater than -1",
            ));
        }
        scale = scale.max(r.abs());
    }
    let n = returns.len();
    if n < 2 || scale == 0.0 || returns.windows(2).all(|w| w[0].to_bits() == w[1].to_bits()) {
        return Ok(None);
    }
    // Normalize by a power of two to preserve adjacent represented prices.
    let exponent = libm::frexp(scale).1.max(-1023);
    let factor = libm::ldexp(1.0, -exponent);
    let normalized = |i: usize| returns[i] * factor;
    let mean = compensated_sum(n, normalized)? / n as f64;
    let covariance = compensated_sum(n - 1, |i| {
        (normalized(i) - mean) * (normalized(i + 1) - mean)
    })? / (n - 1) as f64;
    // Scaled observations have magnitude at most one. Resolve cancellation
    // against an exact reference instead of choosing a sign by tolerance.
    if covariance.abs() <= 64.0 * f64::EPSILON {
        return exact_roll(returns);
    }
    if covariance > 0.0 {
        return Ok(None);
    }
    let spread = libm::ldexp(2.0 * (-covariance).sqrt(), exponent);
    if !spread.is_finite() || spread == 0.0 {
        return exact_roll(returns);
    }
    Ok(Some(spread))
}

// Four compensated lanes keep the long sums vectorizable. Core handles
// the final reduction, including the remaining zero to three terms.
#[inline]
fn compensated_sum(n: usize, mut term: impl FnMut(usize) -> f64) -> Result<f64> {
    let mut totals = [0.0; 4];
    let mut corrections = [0.0; 4];
    let end = n - n % 4;
    for i in (0..end).step_by(4) {
        for lane in 0..4 {
            let y = term(i + lane) - corrections[lane];
            let next = totals[lane] + y;
            corrections[lane] = (next - totals[lane]) - y;
            totals[lane] = next;
        }
    }
    // Evaluate all remaining observations before the checked reduction can
    // stop on overflow. The caller may validate inputs while forming terms.
    let mut tail = [0.0; 3];
    for (value, i) in tail.iter_mut().zip(end..n) {
        *value = term(i);
    }
    neumaier_sum(totals.into_iter().chain(tail))
}

#[cold]
fn exact_roll(returns: &[f64]) -> Result<Option<f64>> {
    let mean = sum(returns)? / rational(returns.len() as f64)?;
    let mut prev = rational(returns[0])? - &mean;
    let mut products = rational(0.0)?;
    for &r in &returns[1..] {
        let cur = rational(r)? - &mean;
        products += &cur * prev;
        prev = cur;
    }
    if products >= rational(0.0)? {
        return Ok(None);
    }
    rational_sqrt(&(-products * rational(4.0)? / rational((returns.len() - 1) as f64)?)).map(Some)
}

/// Compute mean absolute daily return per unit of cash turnover (inverse currency).
///
/// # Arguments
///
/// * `returns` - Chronological daily simple decimal returns, each at least −1.
/// * `cash_turnover` - Aligned strictly positive daily traded values in one currency.
///
/// # Errors
///
/// Malformed observations fail validation. Unrepresentable estimates raise a
/// computation error. Empty aligned samples return `Ok(None)`.
pub fn amihud_illiquidity(
    returns: &[f64],
    cash_turnover: &[f64],
) -> finstack_quant_core::Result<Option<f64>> {
    mean_return_per_volume(returns, cash_turnover, 1.0)
}

/// Accumulate positive daily ratios at a shared binary scale. Individual ratios
/// can lie outside binary64 even when the final price-scaled mean is representable.
pub(super) fn mean_return_per_volume(
    returns: &[f64],
    volumes: &[f64],
    scale: f64,
) -> finstack_quant_core::Result<Option<f64>> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(super::invalid_input(
            "reference price must be finite and positive",
        ));
    }
    if returns.len() != volumes.len() {
        return Err(super::invalid_input(
            "returns and volumes must have equal lengths",
        ));
    }
    if returns.is_empty() {
        return Ok(None);
    }

    // Check both slices while reducing. Bitwise conjunction keeps the
    // independent lanes vectorizable, including days with zero returns.
    let mut valid = true;
    let mut resolved = true;
    let total = compensated_sum(returns.len(), |i| {
        let (r, v) = (returns[i], volumes[i]);
        valid &= r.is_finite() & (r >= -1.0) & v.is_finite() & (v > 0.0);
        let ratio = r.abs() / v;
        resolved &= (r == 0.0) | (ratio >= f64::MIN_POSITIVE);
        ratio
    });
    if !valid {
        return Err(super::invalid_input(
            "each simple return must be finite and at least -1, and each volume finite and positive",
        ));
    }
    if resolved && let Ok(total) = total {
        let mean = total / returns.len() as f64;
        let estimate = mean * scale;
        if total == 0.0 || (mean.is_normal() && estimate.is_normal()) {
            return Ok(Some(estimate));
        }
    }

    // A ratio or sum outside the normal range can still have a finite
    // scaled mean. Retain the binary exponent through the final division.
    let mut exponent = i32::MIN;
    let mut scaled_sum = NeumaierAccumulator::new();
    for (&r, &v) in returns.iter().zip(volumes) {
        if r == 0.0 {
            continue;
        }
        let Scaled { m, e } = Scaled::product(&[r.abs(), scale], v);
        if e > exponent {
            if exponent != i32::MIN {
                let prior = libm::ldexp(scaled_sum.get_total()?, exponent - e);
                scaled_sum = NeumaierAccumulator::new();
                scaled_sum.add(prior)?;
            }
            exponent = e;
        }
        scaled_sum.add(libm::ldexp(m, e - exponent))?;
    }
    if exponent == i32::MIN {
        return Ok(Some(0.0));
    }
    let mean = libm::ldexp(scaled_sum.get_total()? / returns.len() as f64, exponent);
    if !mean.is_finite() || mean == 0.0 {
        return Err(Error::Internal(
            "scaled mean return per volume is outside the representable range".into(),
        ));
    }
    Ok(Some(mean))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_proxies_retain_small_daily_terms_in_either_order() -> Result<()> {
        // Each small term is below half an ulp of 1. The exact sum and
        // both means are representable because the sample size is dyadic.
        let mut observations = [0.0; 64];
        let small = 5.551115123125783e-17;
        for row in observations.as_chunks_mut::<4>().0 {
            row[0] = small;
        }
        observations[0] = 1.0;
        let volumes = [1.0; 64];
        let expected = 0.015625000000000014;
        for _ in 0..2 {
            assert_eq!(amihud_illiquidity(&observations, &volumes)?, Some(expected));
            assert_eq!(
                super::super::kyle_volume_proxy(&observations, &volumes, 128.0)?,
                Some(2.0000000000000018)
            );
            observations.reverse();
        }
        Ok(())
    }

    #[test]
    fn roll_with_negative_serial_covariance() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        // Synthetic series with bid-ask bounce: alternating +/- deviations
        // which produce negative serial covariance
        let returns = vec![0.01, -0.01, 0.01, -0.01, 0.01, -0.01, 0.01, -0.01];
        let s = roll_effective_spread(&returns)?
            .ok_or_else(|| std::io::Error::other("expected negative serial covariance"))?;
        assert!(s > 0.0, "Roll spread should be positive");
        Ok(())
    }

    #[test]
    fn roll_positive_serial_covariance_returns_none() {
        // Trending returns => positive serial covariance
        let returns = vec![0.01, 0.02, 0.03, 0.04, 0.05];
        assert!(roll_effective_spread(&returns).unwrap().is_none());
    }

    #[test]
    fn roll_too_short_returns_none() {
        assert!(roll_effective_spread(&[]).unwrap().is_none());
        assert!(roll_effective_spread(&[0.01]).unwrap().is_none());
    }

    #[test]
    fn roll_known_value() -> std::result::Result<(), Box<dyn std::error::Error>> {
        // With a known bid-ask bounce of c, returns alternate as +c and -c.
        // Serial covariance = -c^2, so Roll spread = 2*c.
        let c = 0.005;
        let n = 1000;
        let mut returns = Vec::with_capacity(n);
        for i in 0..n {
            if i % 2 == 0 {
                returns.push(c);
            } else {
                returns.push(-c);
            }
        }
        let spread = roll_effective_spread(&returns)?
            .ok_or_else(|| std::io::Error::other("expected Roll spread estimate"))?;
        // The formula gives 2 * sqrt(-cov). For large n, cov -> -c^2
        // so spread -> 2*c = 0.01
        assert!(
            (spread - 0.01).abs() < 0.001,
            "expected ~{}, got {}",
            0.01,
            spread
        );
        Ok(())
    }

    #[test]
    fn amihud_basic() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let returns = vec![0.01, -0.02, 0.005];
        let volumes = vec![1_000_000.0, 2_000_000.0, 500_000.0];
        let expected = 1e-8;
        let r = amihud_illiquidity(&returns, &volumes)?
            .ok_or_else(|| std::io::Error::other("expected Amihud illiquidity estimate"))?;
        assert!((r - expected).abs() < 1e-15, "expected {expected}, got {r}");
        Ok(())
    }

    #[test]
    fn amihud_mismatched_lengths() {
        assert!(amihud_illiquidity(&[0.01], &[100.0, 200.0]).is_err());
    }

    #[test]
    fn amihud_empty_input() {
        assert_eq!(amihud_illiquidity(&[], &[]).unwrap(), None);
    }

    #[test]
    fn volume_validation_includes_zero_returns_and_reduction_remainders() {
        // The first two ratios overflow before the invalid last volume.
        let volumes = [0.25, 0.25, 1.0, 1.0, -1.0];
        assert!(amihud_illiquidity(&[f64::MAX, f64::MAX, 0.0, 0.0, 0.0], &volumes).is_err());
        for index in 0..7 {
            for bad in [0.0, -1.0, f64::INFINITY, f64::NAN] {
                let mut volumes = [1.0; 7];
                volumes[index] = bad;
                assert!(amihud_illiquidity(&[0.0; 7], &volumes).is_err());
            }
            let mut returns = [0.01; 7];
            returns[index] = f64::INFINITY;
            assert!(amihud_illiquidity(&returns, &[1.0; 7]).is_err());
        }
    }

    #[test]
    fn amihud_zero_volume() {
        assert!(amihud_illiquidity(&[0.01, 0.02], &[100.0, 0.0]).is_err());
    }

    #[test]
    fn amihud_nan_volume() {
        assert!(amihud_illiquidity(&[0.01], &[f64::NAN]).is_err());
    }

    #[test]
    fn amihud_nan_return() {
        assert!(amihud_illiquidity(&[f64::NAN], &[100.0]).is_err());
    }

    #[test]
    fn amihud_mixed_zero_subnormal_and_normal()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let tiny = f64::from_bits(1);
        let returns = [0.0, tiny, 0.01, 0.0, tiny, -0.02];
        let volumes = [100.0, 4.0, 2.0, 50.0, 4.0, 5.0];
        let got = mean_return_per_volume(&returns, &volumes, 4.0)?
            .ok_or_else(|| std::io::Error::other("expected Amihud estimate"))?;
        // Offline exact rational sum of binary64 inputs, rounded to
        // 0.036000000000000004 before division by six (also Python fsum).
        let expected = 0.006000000000000001;
        assert!((got - expected).abs() <= 1e-16 * expected);

        let small = f64::from_bits(8);
        let scaled_subnormal =
            mean_return_per_volume(&[0.0, small, 0.0, 0.0], &[4.0, 4.0, 4.0, 4.0], 4.0)?
                .ok_or_else(|| std::io::Error::other("expected subnormal estimate"))?;
        assert_eq!(scaled_subnormal, f64::from_bits(2));
        Ok(())
    }

    #[test]
    fn amihud_boundary_minus_one_and_negative_zero()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let got = amihud_illiquidity(&[-1.0, -0.0, 0.5, -0.5], &[10.0, 20.0, 10.0, 10.0])?
            .ok_or_else(|| std::io::Error::other("expected boundary estimate"))?;
        let expected = 0.05;
        assert!((got - expected).abs() < 1e-15);
        assert!(amihud_illiquidity(&[-1.0001], &[10.0]).is_err());
        Ok(())
    }
}
