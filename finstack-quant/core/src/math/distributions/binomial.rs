//! Dense count probabilities for independent trials with a common success probability.

use crate::math::interp::exact_f64_eq;
use crate::math::summation::NeumaierAccumulator;

/// Compute the full binomial PMF `P(K = k)` for every `k` in `0..=n` in one pass.
///
/// Writes `n + 1` probabilities into `out`, where `out[k]` is the probability
/// of exactly `k` successes in `n` independent trials with common probability
/// `p`. The O(n) recurrence works outward from the upper mode and normalizes
/// once. Probabilities too small to represent in binary64 can round to zero.
///
/// The buffer is cleared and resized rather than allocated fresh, so hot loops
/// that evaluate the PMF many times — e.g. a CDS-tranche factor-quadrature
/// integrand, which calls this once per Gauss-Hermite node per payment date —
/// can reuse one scratch vector.
///
/// # Arguments
///
/// * `out` - Reusable output buffer cleared and resized to `n + 1`, then filled
///   with probabilities for zero through `n` successes.
/// * `n` - Number of independent trials, at most 1,000,000.
/// * `p` - Per-trial success probability in the closed unit interval.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_core::math::distributions::binomial_pmf_all_into;
///
/// let mut pmf = Vec::new();
/// binomial_pmf_all_into(&mut pmf, 10, 0.5)?;
/// assert_eq!(pmf.len(), 11);
/// assert!((pmf[5] - 0.24609375).abs() < 1e-12);
/// assert!((pmf.iter().sum::<f64>() - 1.0).abs() < 1e-12);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Returns an error on invalid inputs, allocation failure or unresolved
/// probability mass. Invalid arguments and reservation failures leave the
/// output buffer intact. Discard its contents if a numerical error occurs
/// during the recurrence.
///
/// # References
///
/// - Johnson, N. L., Kotz, S., & Kemp, A. W. (1993). *Univariate Discrete Distributions*
///   (2nd ed.). Wiley. Chapter 3. `docs/REFERENCES.md#press-numerical-recipes`
pub fn binomial_pmf_all_into(out: &mut Vec<f64>, n: usize, p: f64) -> crate::Result<()> {
    if !(0.0..=1.0).contains(&p) || n > 1_000_000 {
        return Err(crate::Error::Validation(
            "binomial PMF requires p in [0, 1] and at most 1,000,000 trials".into(),
        ));
    }
    let len = n + 1;
    out.try_reserve_exact(len.saturating_sub(out.len()))
        .map_err(|err| {
            crate::Error::Validation(format!("cannot reserve {len} binomial cells: {err}"))
        })?;
    out.resize(len, 0.0);
    if n == 0 || p == 0.0 || exact_f64_eq(p, 1.0) {
        out.fill(0.0);
        out[if exact_f64_eq(p, 1.0) { n } else { 0 }] = 1.0;
        return Ok(());
    }

    let mode = binomial_mode(n, p);
    out[mode] = 1.0;

    let mut lo = mode;
    if mode > 0 {
        let mut w = 1.0_f64;
        for (offset, slot) in out[..mode].iter_mut().rev().enumerate() {
            let k = mode - offset;
            let count = k as f64;
            let numerator = (-p).mul_add(count, count);
            let denominator = (n - k + 1) as f64 * p;
            w = outward_binomial_weight(w, numerator, denominator)?;
            *slot = w;
            if w == 0.0 {
                let remaining = k - 1;
                if remaining > 0 {
                    out[..remaining].fill(0.0);
                }
                break;
            }
            lo = k - 1;
        }
    }

    let mut hi = mode;
    if mode < n {
        let mut w = 1.0_f64;
        for (offset, slot) in out[mode + 1..].iter_mut().enumerate() {
            let k = mode + offset;
            let next = (k + 1) as f64;
            let numerator = (n - k) as f64 * p;
            let denominator = (-p).mul_add(next, next);
            w = outward_binomial_weight(w, numerator, denominator)?;
            *slot = w;
            if w == 0.0 {
                let tail_start = k + 2;
                if tail_start <= n {
                    out[tail_start..].fill(0.0);
                }
                break;
            }
            hi = k + 1;
        }
    }

    let active = &mut out[lo..=hi];
    let mut total = NeumaierAccumulator::new();
    for &weight in active.iter() {
        total.add(weight)?;
    }
    let total = total.get_total()?;
    if !(1.0..=len as f64).contains(&total) {
        return Err(crate::Error::Internal(
            "invalid binomial relative mass".into(),
        ));
    }
    // Verify mass as we normalize. Both Neumaier passes use ascending
    // count order, omitting only exact zero tails after underflow.
    let mut mass = NeumaierAccumulator::new();
    for value in active.iter_mut() {
        *value /= total;
        mass.add(*value)?;
    }
    let mass = mass.get_total()?;
    if (mass - 1.0).abs() > 8.0 * f64::EPSILON {
        return Err(crate::Error::Internal(
            "binomial PMF lost probability mass".into(),
        ));
    }
    Ok(())
}

// Compute floor((n+1)*p) for the exact bits of p. With n <= 1,000,000 the
// integer product needs at most 73 bits. Tiny probabilities shift it to zero.
fn binomial_mode(n: usize, p: f64) -> usize {
    let (significand, exponent, _) = num_traits::Float::integer_decode(p);
    let product = (n + 1) as u128 * u128::from(significand);
    product
        .checked_shr(u32::from(exponent.unsigned_abs()))
        .unwrap_or(0) as usize
}

fn outward_binomial_weight(weight: f64, numerator: f64, denominator: f64) -> crate::Result<f64> {
    // The exact positive denominator corresponds to a nonempty side of the
    // mode. Each product was rounded once, so an outward ratio cannot exceed 1.
    let ratio = numerator / denominator;
    if !(0.0..=1.0).contains(&ratio) {
        return Err(crate::Error::Internal(
            "invalid outward binomial ratio".into(),
        ));
    }
    Ok(weight * ratio)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::summation::neumaier_sum;

    /// Freshly allocated PMF for `n` trials with success probability `p`.
    fn dense_pmf(n: usize, p: f64) -> crate::Result<Vec<f64>> {
        let mut out = Vec::new();
        binomial_pmf_all_into(&mut out, n, p)?;
        Ok(out)
    }

    #[test]
    fn test_binomial_pmf_all() {
        // Test basic distribution
        let dist = dense_pmf(10, 0.5).unwrap();
        assert_eq!(dist.len(), 11);

        // Exact dyadic probabilities for all 1,024 fair-coin outcomes.
        let expected = [
            0.000_976_562_5,
            0.009_765_625,
            0.043_945_312_5,
            0.117_187_5,
            0.205_078_125,
            0.246_093_75,
            0.205_078_125,
            0.117_187_5,
            0.043_945_312_5,
            0.009_765_625,
            0.000_976_562_5,
        ];
        for (actual, target) in dist.iter().zip(expected) {
            assert!((actual - target).abs() < 1e-14);
        }
        assert!((neumaier_sum(dist.iter().copied()).unwrap() - 1.0).abs() < 1e-10);

        // Test symmetry for p=0.5
        for k in 0..=5 {
            assert!(
                (dist[k] - dist[10 - k]).abs() < 1e-10,
                "P({}) = {} should equal P({}) = {}",
                k,
                dist[k],
                10 - k,
                dist[10 - k]
            );
        }
    }

    #[test]
    fn test_binomial_distribution_edge_cases() {
        let lo = dense_pmf(5, 0.0).expect("zero should produce a degenerate PMF");
        assert_eq!(lo.as_slice(), &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);

        let hi = dense_pmf(5, 1.0).expect("one should produce a degenerate PMF");
        assert_eq!(hi.as_slice(), &[0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);

        // n = 0: single element
        let dist_n0 = dense_pmf(0, 0.5).unwrap();
        assert_eq!(dist_n0.len(), 1);
        assert!((dist_n0[0] - 1.0).abs() < 1e-10);
    }

    #[test]
    fn test_binomial_distribution_rejects_nan_p() {
        assert!(dense_pmf(10, f64::NAN).is_err());
    }

    #[test]
    fn binomial_pmf_all_matches_independent_probability_tables() {
        // Integer binomial coefficients and 65-digit Decimal powers for the
        // exact binary inputs. Includes 100 names at 5% PD and all 2,001
        // cells at each extreme probability. Keep the original absolute
        // roundoff allowance for the recurrence and total mass separately.
        let cases: Vec<(usize, f64, Vec<f64>)> = serde_json::from_str(include_str!(
            "../../../tests/math/fixtures/binomial_pmf.json"
        ))
        .expect("independent binomial tables");
        assert_eq!(cases.len(), 8);
        for (n, p, reference) in cases {
            let actual = dense_pmf(n, p).expect("valid binomial input");
            assert_eq!(actual.len(), reference.len());
            assert_eq!(actual.len(), n + 1);
            for (k, (probability, expected)) in actual.iter().zip(reference).enumerate() {
                assert!(
                    (probability - expected).abs() < 1e-10,
                    "n={n}, p={p}, k={k}"
                );
            }
            assert!((neumaier_sum(actual).unwrap() - 1.0).abs() < 1e-10);
        }
    }

    #[test]
    fn binomial_pmf_all_large_n_keeps_probability_mass() {
        let pmf = dense_pmf(2_000, 0.5).expect("valid probability should produce a PMF");
        // Integer central binomial coefficient at p=1/2.
        assert!((pmf[1_000] - 0.017_839_011_145_854_32).abs() < 1e-14);
        assert!((neumaier_sum(pmf).unwrap() - 1.0).abs() < 1e-10);
    }

    #[test]
    fn binomial_pmf_all_rejects_nan_without_mutating_scratch() {
        let error = dense_pmf(5, f64::NAN).expect_err("NaN must be rejected");
        assert!(matches!(error, crate::Error::Validation(_)));

        let mut scratch = vec![0.25, 0.75];
        let error = binomial_pmf_all_into(&mut scratch, 5, f64::NAN)
            .expect_err("in-place NaN must be rejected");
        assert!(matches!(error, crate::Error::Validation(_)));
        assert_eq!(scratch, vec![0.25, 0.75]);
    }

    #[test]
    fn binomial_recurrence_preserves_modes_and_representable_tails() {
        assert_eq!(binomial_mode(2, 0.333_333_333_333_333_3), 0);
        assert_eq!(binomial_mode(9, 0.3), 2);
        assert_eq!(binomial_mode(3, 0.5), 2);
        for (n, p, cell, bits) in [
            (1, f64::from_bits(1), 1, 1),
            (2, f64::from_bits(1), 1, 2),
            (1_000, 8.236092143148846e-84, 4, 39),
        ] {
            assert_eq!(dense_pmf(n, p).unwrap()[cell].to_bits(), bits);
        }
    }

    #[test]
    fn binomial_resolves_asymmetric_cells_at_dense_limit() -> crate::Result<()> {
        // Offline exact integer combinations times 80-digit Decimal powers,
        // n=10^6, p=2^-16. At k=345 the positive mass is 1.90538e-326.
        let pmf = dense_pmf(1_000_000, 0.0000152587890625)?;
        for (k, expected, tolerance) in [
            (0, 2.36124771459129e-7, 2e-20),
            (15, 0.10221079866655135, 1e-14),
            (50, 1.1637761973066797e-12, 1e-25),
            (150, 1.3816533429992276e-92, 2e-105),
            (250, 5.391513211120589e-204, 1e-216),
            (325, 1.3332791172450302e-299, 3e-312),
            (340, 1.09534e-319, 1e-323),
        ] {
            assert!(
                (pmf[k] - expected).abs() <= tolerance,
                "k={k}, pmf={}",
                pmf[k]
            );
        }
        assert_eq!(pmf[345], 0.0);
        let upper_tail = neumaier_sum(pmf[50..].iter().copied())?;
        assert!((upper_tail - 1.6550072994088687e-12).abs() <= 2e-25);
        Ok(())
    }

    #[test]
    fn binomial_input_and_resource_errors_preserve_scratch() {
        let mut scratch = vec![0.25, 0.75];
        for (n, p) in [
            (0, -0.5),
            (1, 1.01),
            (4, f64::NEG_INFINITY),
            (4, f64::INFINITY),
            (1_000_001, 0.0),
            (usize::MAX, 1.0),
        ] {
            assert!(binomial_pmf_all_into(&mut scratch, n, p).is_err());
            assert_eq!(scratch, [0.25, 0.75]);
        }
        binomial_pmf_all_into(&mut scratch, 1_000_000, 0.5).unwrap();
        assert_eq!(scratch.len(), 1_000_001);
        // 60-digit log-factorial expansion for the central cell.
        assert!((scratch[500_000] - 0.000_797_884_361_331_750_1).abs() < 1e-14);
        assert!(
            (crate::math::summation::neumaier_sum(scratch).unwrap() - 1.0).abs()
                <= 8.0 * f64::EPSILON
        );
    }
}
