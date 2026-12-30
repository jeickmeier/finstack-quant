//! Checked inverse Poisson probabilities for jump counts.

use crate::math::distributions::incomplete_gamma::gamma_log_tail_direct;
use crate::{Error, Result};
use std::f64::consts::LN_2;

// Every shape k+1, including the final one, must convert exactly to binary64.
const MAX_COUNT: u64 = (1 << 53) - 1;

/// Find the smallest nonnegative count `k` with `P(N <= k) >= u`.
///
/// For positive probabilities, bracket by doubling and bisect with at most
/// 107 probes. Each probe uses the shared bounded log-gamma kernel for
/// `P(N <= k) = Q(k + 1, lambda)` or `P(N > k) = P(k + 1, lambda)`.
/// The returned count fits exactly in binary64. Consumers allocating storage
/// for events must still check the count against their own size and work limits.
///
/// # Arguments
///
/// * `lambda` - Finite nonnegative expected count over the entire interval.
///   Zero intensity returns zero for every valid probability.
/// * `u` - Finite probability in `[0, 1)`. Zero selects count zero.
///
/// # Errors
///
/// Invalid inputs return a validation error. Failure to resolve a tail,
/// a nonmonotone bracket or a count above `2^53 - 1` is a computation error.
pub fn poisson_quantile(lambda: f64, u: f64) -> Result<u64> {
    if !lambda.is_finite() || lambda < 0.0 {
        return Err(crate::Error::Validation(format!(
            "Poisson intensity must be finite and nonnegative, got {lambda}"
        )));
    }
    if !u.is_finite() || !(0.0..1.0).contains(&u) {
        return Err(crate::Error::Validation(format!(
            "Poisson quantile probability must be finite and in [0, 1), got {u}"
        )));
    }
    if lambda == 0.0 || u == 0.0 {
        return Ok(0);
    }

    // Orient both comparisons so their scores increase with count.
    let upper = u > 0.5;
    let threshold = if upper { -(-u).ln_1p() } else { u.ln() };
    let log_lambda = lambda.ln();
    let score = |count: u64| -> Result<f64> {
        let value = if count != 0 {
            let shape = (count + 1) as f64;
            let tail = gamma_log_tail_direct(shape, lambda, log_lambda, upper)?;
            if upper { -tail } else { tail }
        } else if !upper {
            -lambda
        } else if lambda < LN_2 {
            -(-(-lambda).exp_m1()).ln()
        } else {
            -(-(-lambda).exp()).ln_1p()
        };
        // A rounded tie in log space cannot decide on which side of the
        // discrete jump the supplied probability lies.
        if !value.is_finite() || value.partial_cmp(&threshold) == Some(std::cmp::Ordering::Equal) {
            return Err(Error::Internal(format!(
                "Unresolved Poisson tail at count {count}, intensity {lambda}, probability {u}"
            )));
        }
        Ok(value)
    };

    let mut low = 0;
    let mut low_score = score(low)?;
    if low_score >= threshold {
        return Ok(0);
    }
    let mut high = 1;
    let mut high_score = loop {
        let candidate = score(high)?;
        if candidate < low_score {
            return Err(Error::Internal("Nonmonotone Poisson tail".into()));
        }
        if candidate >= threshold {
            break candidate;
        }
        if high == MAX_COUNT {
            return Err(Error::Internal(format!(
                "Poisson quantile exceeds {MAX_COUNT} for intensity {lambda}, probability {u}"
            )));
        }
        low = high;
        low_score = candidate;
        // Doubling a value below 2^53 cannot overflow u64.
        high = (2 * high).min(MAX_COUNT);
    };

    // Keep the failing and satisfying probes cached through adjacency.
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        let candidate = score(mid)?;
        if !(low_score..=high_score).contains(&candidate) {
            return Err(Error::Internal("Nonmonotone Poisson tail".into()));
        }
        if candidate >= threshold {
            high = mid;
            high_score = candidate;
        } else {
            low = mid;
            low_score = candidate;
        }
    }
    Ok(high)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Offline 60-digit Decimal Poisson probabilities, normalized around
    // the mode over a window wider than 20 standard deviations. Each count
    // is the first whose cumulative mass reaches the binary64 probability.
    #[test]
    fn upper_tail_resolves_rare_jumps() {
        assert_eq!(poisson_quantile(0.04, 1.0_f64.next_down()).unwrap(), 8);
    }

    #[test]
    fn near_one_quantiles_use_the_smallest_count_satisfying_the_tail() {
        for (lambda, expected) in [(5e-16, 1), (10.0, 45), (20.0, 67)] {
            assert_eq!(
                poisson_quantile(lambda, 1.0_f64.next_down()).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn zero_intensity_and_zero_probability_return_zero() {
        assert_eq!(poisson_quantile(0.0, 0.5).expect("valid inputs"), 0);
        assert_eq!(poisson_quantile(0.0, 0.9).expect("valid inputs"), 0);
        assert_eq!(poisson_quantile(1.0, 0.0).expect("valid inputs"), 0);
        assert_eq!(poisson_quantile(1e16, 0.0).expect("zero u returns 0"), 0);
    }

    #[test]
    fn quantiles_for_central_and_upper_probabilities() {
        let probabilities = [0.01, 0.3, 0.5, 0.9, 0.999];
        for (lambda, counts) in [
            (29.9, [18, 27, 30, 37, 48]),
            (30.0, [18, 27, 30, 37, 48]),
            (30.1, [18, 27, 30, 37, 48]),
            (100.0, [77, 95, 100, 113, 132]),
        ] {
            for (u, expected) in probabilities.into_iter().zip(counts) {
                assert_eq!(
                    poisson_quantile(lambda, u).unwrap(),
                    expected,
                    "lambda={lambda}, p={u}"
                );
            }
        }
    }

    #[test]
    fn quantile_matches_independent_counts_across_intensities() {
        let probabilities = [0.0, 1e-6, 0.01, 0.5, 0.9, 0.99, 0.9999, 1.0_f64.next_down()];
        for (lambda, expected) in [
            (0.04, [0, 0, 0, 0, 0, 1, 2, 8]),
            (29.9, [0, 8, 18, 30, 37, 43, 52, 85]),
            (30.0, [0, 8, 18, 30, 37, 43, 52, 85]),
            (30.1, [0, 8, 18, 30, 37, 44, 53, 85]),
            (100.0, [0, 56, 77, 100, 113, 124, 139, 193]),
            (1e4, [0, 9528, 9768, 10000, 10128, 10233, 10374, 10832]),
            (
                1e6,
                [
                    0, 995250, 997674, 1000000, 1001282, 1002327, 1003721, 1008221,
                ],
            ),
            (
                1e8,
                [
                    0, 99952469, 99976737, 100000000, 100012816, 100023264, 100037192, 100082106,
                ],
            ),
        ] {
            let counts =
                probabilities.map(|u| poisson_quantile(lambda, u).expect("valid quantile"));
            assert_eq!(counts, expected, "lambda={lambda}");
            assert!(counts.windows(2).all(|pair| pair[0] <= pair[1]));
        }
    }

    #[test]
    fn tail_and_count_limits_are_independent_of_target_word_size() {
        // ln(F(0)) = -740 > ln(2^-1074). Direct probabilities can underflow.
        assert_eq!(poisson_quantile(740.0, f64::from_bits(1)).unwrap(), 0);
        // The Poisson median of a positive integer intensity equals that
        // intensity (Choi's bounds lambda-ln(2) <= median < lambda+1/3).
        let count: u64 = poisson_quantile(100_000_001.0, 0.5).unwrap();
        assert_eq!(count, 100_000_001);
        // Above the 32-bit allocation limit. Offline NumPy PMF recurrence
        // normalized over the mode +/- 1,500,000 gives adjacent CDFs of
        // 9.99954602436e-31 and 1.00011795845e-30.
        assert_eq!(poisson_quantile(5e9, 1e-30).unwrap(), 4_999_189_393);
        // Median beyond the exact count domain, and an unresolved log tie
        // at the nearest binary64 approximation to exp(-1).
        for (lambda, u) in [(1e16, 0.5), (1.0, 0.36787944117144233)] {
            assert_eq!(
                poisson_quantile(lambda, u).unwrap_err().kind(),
                crate::ErrorKind::Computation
            );
        }
    }

    #[test]
    fn invalid_inputs_return_errors() {
        for (lambda, u) in [
            (0.0, 1.0),
            (-1.0, 0.0),
            (-1.0, 0.5),
            (f64::NAN, 0.5),
            (f64::INFINITY, 0.5),
            (1.0, -0.1),
            (1.0, 1.0),
            (1.0, f64::NAN),
        ] {
            assert!(poisson_quantile(lambda, u).is_err());
        }
    }

    #[test]
    fn stratified_jump_counts_are_exact_across_threshold() {
        // Odd grid points are the original 100,000 stratum midpoints.
        // The Decimal worksheet stores every quantile as (count, run length)
        // and independently verifies the compensated -0.2 jump moments.
        type Runs = Vec<(u64, usize)>;
        let cases: Vec<(f64, Runs)> = serde_json::from_str(include_str!(
            "../../../tests/math/fixtures/poisson_midpoint_counts.json"
        ))
        .expect("stratified count references");
        assert_eq!(cases.len(), 3);
        let grid = crate::math::time_grid::TimeGrid::uniform(1.0, 200_000).unwrap();
        for (lambda, runs) in cases {
            let mut inputs = grid.get_times().iter().skip(1).step_by(2);
            assert_eq!(inputs.len(), 100_000);
            for (expected, repeats) in runs {
                for _ in 0..repeats {
                    let u = *inputs.next().expect("one reference per midpoint");
                    assert_eq!(
                        poisson_quantile(lambda, u).unwrap(),
                        expected,
                        "lambda={lambda}, p={u}"
                    );
                }
            }
            assert_eq!(inputs.next(), None);
        }
    }
}
