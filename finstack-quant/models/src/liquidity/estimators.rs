//! Spread and illiquidity estimators.
//!
//! Pure functions operating on return/volume slices. No state, no allocations
//! beyond the stack.
//!
//! # References
//!
//! - Roll, R. (1984). "A Simple Implicit Measure of the Effective Bid-Ask
//!   Spread in an Efficient Market." *Journal of Finance*, 39(4).
//! - Amihud, Y. (2002). "Illiquidity and Stock Returns: Cross-Section and
//!   Time-Series Effects." *Journal of Financial Markets*, 5(1).

/// Estimate the effective bid-ask spread from return serial covariance.
///
/// The Roll model assumes that observed returns are the sum of an
/// efficient-price innovation and a bid-ask bounce component. Under
/// this model:
///
/// ```text
/// effective_spread = 2 * sqrt(-Cov(r_t, r_{t-1}))
/// ```
///
/// When the serial covariance is positive (which violates the model
/// assumption), returns `None` rather than producing a complex number.
///
/// # Arguments
///
/// * `returns` - Slice of log or arithmetic returns, length >= 2.
///
/// # Returns
///
/// `Some(spread)` if the serial covariance is negative, `None` otherwise.
/// The spread is in the same units as the returns (relative to price).
///
/// # References
///
/// - Roll, R. (1984). `docs/REFERENCES.md#roll-1984`
pub fn roll_effective_spread(returns: &[f64]) -> Option<f64> {
    let n = returns.len();
    if n < 2 {
        return None;
    }

    let mut s0 = 0.0_f64;
    let mut s1 = 0.0_f64;
    let mut s2 = 0.0_f64;
    let mut s3 = 0.0_f64;
    let chunks = returns.chunks_exact(4);
    let rem = chunks.remainder();
    for c in chunks {
        s0 += c[0];
        s1 += c[1];
        s2 += c[2];
        s3 += c[3];
    }
    for &r in rem {
        s0 += r;
    }
    let sum = (s0 + s1) + (s2 + s3);
    if !sum.is_finite() {
        return None;
    }
    let mean = sum / n as f64;

    // Serial covariance: Cov(r_t, r_{t-1})
    // = (1/(n-1)) * sum_{t=1}^{n-1} (r_t - mean)(r_{t-1} - mean)
    let pairs = n - 1;
    let cur = &returns[1..];
    let prev = &returns[..pairs];
    let n4 = (pairs / 4) * 4;
    let mut c0 = 0.0_f64;
    let mut c1 = 0.0_f64;
    let mut c2 = 0.0_f64;
    let mut c3 = 0.0_f64;
    for idx in (0..n4).step_by(4) {
        c0 += (cur[idx] - mean) * (prev[idx] - mean);
        c1 += (cur[idx + 1] - mean) * (prev[idx + 1] - mean);
        c2 += (cur[idx + 2] - mean) * (prev[idx + 2] - mean);
        c3 += (cur[idx + 3] - mean) * (prev[idx + 3] - mean);
    }
    for idx in n4..pairs {
        c0 += (cur[idx] - mean) * (prev[idx] - mean);
    }
    let cov_sum = (c0 + c1) + (c2 + c3);
    let serial_cov = cov_sum / pairs as f64;

    if !serial_cov.is_finite() || serial_cov >= 0.0 {
        // Positive serial covariance violates Roll model assumption
        return None;
    }

    Some(2.0 * (-serial_cov).sqrt())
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
/// Returns a validation error for malformed observations or a result outside the
/// representable range. Empty aligned samples return `Ok(None)`.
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

    if (1e-100..=1e100).contains(&scale) {
        let mut fast_ok = true;
        let mut s0 = 0.0_f64;
        let mut s1 = 0.0_f64;
        let mut s2 = 0.0_f64;
        let mut s3 = 0.0_f64;
        let r_chunks = returns.chunks_exact(4);
        let v_chunks = volumes.chunks_exact(4);
        let r_rem = r_chunks.remainder();
        let v_rem = v_chunks.remainder();
        for (rc, vc) in r_chunks.zip(v_chunks) {
            let (a0, a1, a2, a3) = (rc[0].abs(), rc[1].abs(), rc[2].abs(), rc[3].abs());
            let valid = rc[0] >= -1.0
                && a0 <= 1e100
                && (a0 == 0.0 || a0 >= 1e-100)
                && rc[1] >= -1.0
                && a1 <= 1e100
                && (a1 == 0.0 || a1 >= 1e-100)
                && rc[2] >= -1.0
                && a2 <= 1e100
                && (a2 == 0.0 || a2 >= 1e-100)
                && rc[3] >= -1.0
                && a3 <= 1e100
                && (a3 == 0.0 || a3 >= 1e-100)
                && vc[0] >= 1e-100
                && vc[0] <= 1e100
                && vc[1] >= 1e-100
                && vc[1] <= 1e100
                && vc[2] >= 1e-100
                && vc[2] <= 1e100
                && vc[3] >= 1e-100
                && vc[3] <= 1e100;
            if !valid {
                fast_ok = false;
                break;
            }
            s0 += a0 / vc[0];
            s1 += a1 / vc[1];
            s2 += a2 / vc[2];
            s3 += a3 / vc[3];
        }
        if fast_ok {
            for (&r, &v) in r_rem.iter().zip(v_rem) {
                let a = r.abs();
                if !(r >= -1.0
                    && a <= 1e100
                    && (a == 0.0 || a >= 1e-100)
                    && (1e-100..=1e100).contains(&v))
                {
                    fast_ok = false;
                    break;
                }
                s0 += a / v;
            }
        }
        if fast_ok {
            let sum = (s0 + s1) + (s2 + s3);
            if sum == 0.0 {
                return Ok(Some(0.0));
            }
            let mean = (sum / returns.len() as f64) * scale;
            if mean.is_normal() {
                return Ok(Some(mean));
            }
        }
    }

    let mut exponent = i32::MIN;
    let mut scaled_sum = 0.0;
    for (&r, &v) in returns.iter().zip(volumes) {
        if !r.is_finite() || r < -1.0 || !v.is_finite() || v <= 0.0 {
            return Err(super::invalid_input(
                "each simple return must be finite and at least -1, and each volume finite and positive",
            ));
        }
        if r == 0.0 {
            continue;
        }
        let (ret, er) = libm::frexp(r.abs());
        let (vol, ev) = libm::frexp(v);
        let e = er - ev;
        if e > exponent {
            if scaled_sum != 0.0 {
                scaled_sum = libm::ldexp(scaled_sum, exponent - e);
            }
            exponent = e;
        }
        scaled_sum += libm::ldexp(ret / vol, e - exponent);
    }
    if scaled_sum == 0.0 {
        return Ok(Some(0.0));
    }
    let (scale_m, scale_e) = libm::frexp(scale);
    let mean = libm::ldexp(
        (scaled_sum / returns.len() as f64) * scale_m,
        exponent + scale_e,
    );
    if !mean.is_finite() || mean == 0.0 {
        return Err(super::invalid_input(
            "scaled mean return per volume is outside the representable range",
        ));
    }
    Ok(Some(mean))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roll_with_negative_serial_covariance() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        // Synthetic series with bid-ask bounce: alternating +/- deviations
        // which produce negative serial covariance
        let returns = vec![0.01, -0.01, 0.01, -0.01, 0.01, -0.01, 0.01, -0.01];
        let s = roll_effective_spread(&returns)
            .ok_or_else(|| std::io::Error::other("expected negative serial covariance"))?;
        assert!(s > 0.0, "Roll spread should be positive");
        Ok(())
    }

    #[test]
    fn roll_positive_serial_covariance_returns_none() {
        // Trending returns => positive serial covariance
        let returns = vec![0.01, 0.02, 0.03, 0.04, 0.05];
        assert!(roll_effective_spread(&returns).is_none());
    }

    #[test]
    fn roll_too_short_returns_none() {
        assert!(roll_effective_spread(&[]).is_none());
        assert!(roll_effective_spread(&[0.01]).is_none());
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
        let spread = roll_effective_spread(&returns)
            .ok_or_else(|| std::io::Error::other("expected Roll spread estimate"))?;
        // The formula gives 2 * sqrt(-cov). For large n, cov -> -c^2
        // so spread -> 2*c = 0.01
        assert!(
            (spread - 2.0 * c).abs() < 0.001,
            "expected ~{}, got {}",
            2.0 * c,
            spread
        );
        Ok(())
    }

    #[test]
    fn amihud_basic() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let returns = vec![0.01, -0.02, 0.005];
        let volumes = vec![1_000_000.0, 2_000_000.0, 500_000.0];
        let expected = (0.01 / 1_000_000.0 + 0.02 / 2_000_000.0 + 0.005 / 500_000.0) / 3.0;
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
        let expected = ((0.01 / 2.0 + 0.02 / 5.0) / 6.0) * 4.0 + (2.0 * tiny) / 6.0;
        assert!((got - expected).abs() <= 1e-16 * expected);

        let small = tiny * 8.0;
        let scaled_subnormal =
            mean_return_per_volume(&[0.0, small, 0.0, 0.0], &[4.0, 4.0, 4.0, 4.0], 4.0)?
                .ok_or_else(|| std::io::Error::other("expected subnormal estimate"))?;
        assert_eq!(scaled_subnormal, small / 4.0);
        Ok(())
    }

    #[test]
    fn amihud_boundary_minus_one_and_negative_zero()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let got = amihud_illiquidity(&[-1.0, -0.0, 0.5, -0.5], &[10.0, 20.0, 10.0, 10.0])?
            .ok_or_else(|| std::io::Error::other("expected boundary estimate"))?;
        let expected = (1.0 / 10.0 + 0.0 + 0.5 / 10.0 + 0.5 / 10.0) / 4.0;
        assert!((got - expected).abs() < 1e-15);
        assert!(amihud_illiquidity(&[-1.0001], &[10.0]).is_err());
        Ok(())
    }
}
