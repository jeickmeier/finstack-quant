//! Poisson distribution sampling for jump processes.
//!
//! Provides methods to sample from Poisson distribution for modeling
//! jump arrivals in jump-diffusion processes.

use crate::math::distributions::incomplete_gamma::gamma_log_tail_direct;
use crate::math::special_functions::standard_normal_inv_cdf;
use std::f64::consts::LN_2;

/// Intensity below which lower-half quantiles use sequential inversion of the
/// probability-mass recurrence; larger intensities and upper-tail draws use
/// the Stirling-stabilized log-incomplete-gamma search.
const SEQUENTIAL_INVERSION_MAX_INTENSITY: f64 = 30.0;

/// Count beyond which sequential inversion hands over to the incomplete-gamma
/// search; for `lambda < 30` this is well beyond the lower half of the
/// distribution.
const SEQUENTIAL_INVERSION_MAX_COUNT: usize = 200;

/// Largest finite intensity supported for exact interior Poisson quantiles,
/// matching [`crate::math::distributions::MAX_CHI_SQUARED_DF`].
const MAX_POISSON_LAMBDA: f64 = 1e8;

/// Return the Poisson quantile corresponding to `u`.
///
/// Finds the smallest count `k` with `P(N <= k) >= u`. Lower-half quantiles
/// at intensities below 30 accumulate the PMF recurrence from `exp(-lambda)`.
/// Other draws evaluate exact log-probabilities `ln P(N <= k) = ln Q(k + 1, λ)`
/// and `ln P(N > k) = ln P(k + 1, λ)` via the shared Stirling-stabilized
/// incomplete-gamma engine, seeded with a Cornish-Fisher normal estimate and
/// bracketed locally around the seed.
///
/// # References
///
/// - Devroye, L. (1986). *Non-Uniform Random Variate Generation*. Springer.
///   Chapter X.3, sequential search for the Poisson distribution.
///
/// # Arguments
///
/// * `lambda` - Finite, nonnegative expected number of events. Zero returns
///   zero; positive `u` requires `lambda <= 1e8`.
/// * `u` - Finite uniform probability in `[0, 1)`; zero returns the zero-count
///   quantile.
///
/// # Errors
///
/// Returns `Error::Validation` if either input is outside its domain
/// (`lambda < 0`, non-finite, `u` outside `[0, 1)`, or `lambda > 1e8` with
/// `u > 0`), or if the quantile cannot be represented by `usize`. Returns
/// `Error::Internal` if the log-incomplete-gamma evaluation fails.
pub fn poisson_inverse_cdf(lambda: f64, u: f64) -> crate::Result<usize> {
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
    if lambda > MAX_POISSON_LAMBDA {
        return Err(crate::Error::Validation(format!(
            "Poisson intensity lambda={lambda} exceeds the exact evaluation limit of 1e8"
        )));
    }

    let upper_tail = u > 0.5;
    if !upper_tail && lambda < SEQUENTIAL_INVERSION_MAX_INTENSITY {
        let mut mass = (-lambda).exp();
        let mut cdf = mass;
        let mut count = 0usize;
        while cdf < u && count < SEQUENTIAL_INVERSION_MAX_COUNT {
            count += 1;
            mass *= lambda / count as f64;
            cdf += mass;
        }
        if cdf >= u {
            return Ok(count);
        }
    }

    let log_lambda = lambda.ln();
    let log_threshold = if upper_tail { (-u).ln_1p() } else { u.ln() };

    let satisfies = |count: usize| -> crate::Result<bool> {
        if count == 0 {
            return if upper_tail {
                // Exact ln P(N > 0) = ln(1 - exp(-lambda)) without cancellation.
                let log_sf = if lambda < LN_2 {
                    (-(-lambda).exp_m1()).ln()
                } else {
                    (-(-lambda).exp()).ln_1p()
                };
                Ok(log_sf <= log_threshold)
            } else {
                // Exact ln P(N <= 0) = -lambda.
                Ok(-lambda >= log_threshold)
            };
        }
        let shape = count.checked_add(1).ok_or_else(|| {
            crate::Error::Validation(format!(
                "Poisson count {count} exceeds usize range for intensity {lambda}"
            ))
        })? as f64;
        // P(N > k) = P(k + 1, lambda) (lower gamma); P(N <= k) = Q(k + 1, lambda) (upper gamma).
        let log_prob = gamma_log_tail_direct(shape, lambda, log_lambda, upper_tail)?;
        Ok(if upper_tail {
            log_prob <= log_threshold
        } else {
            log_prob >= log_threshold
        })
    };

    if satisfies(0)? {
        return Ok(0);
    }

    // Cornish-Fisher normal seed: lambda + z*sqrt(lambda) + (z^2 - 1)/6.
    let z = standard_normal_inv_cdf(u)?;
    let raw_guess = lambda + z * lambda.sqrt() + (z * z - 1.0) / 6.0;
    let guess = if !raw_guess.is_finite() || raw_guess <= 1.0 {
        1usize
    } else {
        raw_guess.round().min((usize::MAX / 2) as f64) as usize
    };

    // Bracket locally around the Cornish-Fisher seed (`low` fails, `high` satisfies).
    let (mut low, mut high) = if satisfies(guess)? {
        let mut hi = guess;
        let mut step = 1usize;
        loop {
            let candidate = hi.saturating_sub(step);
            if candidate == 0 || !satisfies(candidate)? {
                break (candidate, hi);
            }
            hi = candidate;
            step = step.saturating_mul(2);
        }
    } else {
        let mut lo = guess;
        let mut step = 1usize;
        loop {
            let candidate = lo.checked_add(step).ok_or_else(|| {
                crate::Error::Validation(format!(
                    "Poisson quantile for intensity {lambda} and probability {u} exceeds usize"
                ))
            })?;
            if satisfies(candidate)? {
                break (lo, candidate);
            }
            lo = candidate;
            step = step.saturating_mul(2);
        }
    };

    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if satisfies(mid)? {
            high = mid;
        } else {
            low = mid;
        }
    }
    Ok(high)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Independent Poisson PMF sum for `P(N <= k)` via log-factorial `libm::lgamma`.
    fn independent_poisson_cdf(lambda: f64, k: usize) -> f64 {
        let log_lambda = lambda.ln();
        let mut sum = 0.0_f64;
        for j in 0..=k {
            let log_pmf = (j as f64) * log_lambda - lambda - libm::lgamma((j + 1) as f64);
            sum += log_pmf.exp();
        }
        sum
    }

    /// Independent Poisson survival sum `P(N > k)` for moderate `lambda` where
    /// mass above `max_j` is negligible.
    fn independent_poisson_sf(lambda: f64, k: usize, max_j: usize) -> f64 {
        let log_lambda = lambda.ln();
        let mut tail = 0.0_f64;
        for j in (k + 1)..=max_j {
            let log_pmf = (j as f64) * log_lambda - lambda - libm::lgamma((j + 1) as f64);
            tail += log_pmf.exp();
        }
        tail
    }

    #[test]
    fn probability_within_rounding_of_one_hands_over_to_the_cdf_search() {
        let u = 1.0 - f64::EPSILON / 2.0;
        let count = poisson_inverse_cdf(0.04, u).expect("near-one quantile");
        assert!(count < 40, "a 0.04 intensity cannot need {count} jumps");
        assert!(independent_poisson_sf(0.04, count, 100) <= 1.0 - u);
        assert!(independent_poisson_sf(0.04, count - 1, 100) > 1.0 - u);
    }

    #[test]
    fn near_one_quantiles_use_the_smallest_count_satisfying_the_tail() {
        let u = 1.0_f64.next_down();
        for (lambda, expected) in [(5e-16, 1), (10.0, 45), (20.0, 67)] {
            let count = poisson_inverse_cdf(lambda, u).unwrap();
            assert_eq!(count, expected);
            let survival = |k| {
                let mut mass = (-lambda).exp();
                let mut tail = 0.0;
                for j in 1..=200 {
                    mass *= lambda / j as f64;
                    if j > k {
                        tail += mass;
                    }
                }
                tail
            };
            assert!(survival(count - 1) > 1.0 - u);
            assert!(survival(count) <= 1.0 - u);
        }
    }

    #[test]
    fn zero_intensity_and_zero_probability_return_zero() {
        assert_eq!(poisson_inverse_cdf(0.0, 0.5).expect("valid inputs"), 0);
        assert_eq!(poisson_inverse_cdf(0.0, 0.9).expect("valid inputs"), 0);
        assert_eq!(poisson_inverse_cdf(1.0, 0.0).expect("valid inputs"), 0);
        assert_eq!(poisson_inverse_cdf(1e16, 0.0).expect("zero u returns 0"), 0);
    }

    #[test]
    fn quantile_brackets_cdf_on_both_sides_of_normal_approximation_threshold() {
        for lambda in [29.9, 30.0, 30.1, 100.0] {
            for probability in [0.01, 0.3, 0.5, 0.9, 0.999] {
                let count = poisson_inverse_cdf(lambda, probability).expect("valid quantile");
                if probability <= 0.5 {
                    assert!(independent_poisson_cdf(lambda, count) >= probability);
                    if count > 0 {
                        assert!(independent_poisson_cdf(lambda, count - 1) < probability);
                    }
                } else {
                    assert!(independent_poisson_sf(lambda, count, 500) <= 1.0 - probability);
                    if count > 0 {
                        assert!(independent_poisson_sf(lambda, count - 1, 500) > 1.0 - probability);
                    }
                }
            }
        }
    }

    #[test]
    fn quantile_is_monotone_and_exact_up_to_max_lambda_and_rejects_above_cap() {
        let probabilities = [
            0.0,
            1e-6,
            0.01,
            0.5,
            0.9,
            0.99,
            0.9999,
            1.0 - f64::EPSILON / 2.0,
        ];
        for lambda in [0.04, 29.9, 30.0, 30.1, 100.0, 1e4, 1e6, 1e8] {
            let counts: Vec<usize> = probabilities
                .iter()
                .map(|&u| poisson_inverse_cdf(lambda, u).expect("valid quantile"))
                .collect();
            assert!(
                counts.windows(2).all(|pair| pair[0] <= pair[1]),
                "non-monotone counts for lambda={lambda}: {counts:?}"
            );
            // Verify exact log-tail bracketing on every interior probability.
            let log_lambda = lambda.ln();
            for (&u, &k) in probabilities.iter().zip(&counts).skip(1) {
                let upper = u > 0.5;
                let log_thresh = if upper { (-u).ln_1p() } else { u.ln() };
                if k > 0 {
                    let at_k =
                        gamma_log_tail_direct((k + 1) as f64, lambda, log_lambda, upper).unwrap();
                    let at_prev = if k == 1 {
                        if upper {
                            if lambda < LN_2 {
                                (-(-lambda).exp_m1()).ln()
                            } else {
                                (-(-lambda).exp()).ln_1p()
                            }
                        } else {
                            -lambda
                        }
                    } else {
                        gamma_log_tail_direct(k as f64, lambda, log_lambda, upper).unwrap()
                    };
                    if upper {
                        assert!(at_k <= log_thresh && at_prev > log_thresh);
                    } else {
                        assert!(at_k >= log_thresh && at_prev < log_thresh);
                    }
                }
            }
        }

        // Above the 1e8 cap, fail fast with Validation rather than corrupting or hanging.
        assert!(poisson_inverse_cdf(1e8 + 1.0, 0.5).is_err());
        assert!(poisson_inverse_cdf(1e14, 0.02275).is_err());
        assert!(poisson_inverse_cdf(1e16, 0.5).is_err());
    }

    #[test]
    fn invalid_inputs_return_errors() {
        for (lambda, u) in [
            (-1.0, 0.5),
            (f64::NAN, 0.5),
            (f64::INFINITY, 0.5),
            (1.0, -0.1),
            (1.0, 1.0),
            (1.0, f64::NAN),
        ] {
            assert!(poisson_inverse_cdf(lambda, u).is_err());
        }
    }

    #[test]
    fn compensated_exponential_moment_is_accurate_across_threshold() {
        let n_samples = 100_000usize;
        let jump_mean = -0.2_f64;
        for lambda in [29.9, 30.0, 30.1] {
            let sampled_moment = (0..n_samples)
                .map(|i| {
                    let u = (i as f64 + 0.5) / n_samples as f64;
                    (jump_mean * poisson_inverse_cdf(lambda, u).expect("valid quantile") as f64)
                        .exp()
                })
                .sum::<f64>()
                / n_samples as f64;
            let compensated = (-lambda * jump_mean.exp_m1()).exp() * sampled_moment;
            assert!(
                (compensated - 1.0).abs() < 0.002,
                "lambda={lambda}, result={compensated}"
            );
        }
    }
}
