//! Joint probability utilities for correlated events.
//!
//! Provides functions for computing joint probabilities of correlated Bernoulli
//! random variables, useful for tree-based pricing and scenario generation.
//!
//! # Mathematical Framework
//!
//! Given two Bernoulli random variables X₁ ~ Bern(p₁) and X₂ ~ Bern(p₂)
//! with correlation ρ, we need joint probabilities:
//!
//! - P(X₁=1, X₂=1) = p₁₁
//! - P(X₁=1, X₂=0) = p₁₀
//! - P(X₁=0, X₂=1) = p₀₁
//! - P(X₁=0, X₂=0) = p₀₀
//!
//! The covariance constraint is:
//! ```text
//! Cov(X₁, X₂) = ρ · √(Var(X₁) · Var(X₂)) = ρ · √(p₁(1-p₁) · p₂(1-p₂))
//! ```
//!
//! # Bernoulli Coupling
//!
//! The standard approach for inducing correlation:
//! ```text
//! p₁₁ = p₁ · p₂ + Cov(X₁, X₂)
//! p₁₀ = p₁ · (1-p₂) - Cov(X₁, X₂)
//! p₀₁ = (1-p₁) · p₂ - Cov(X₁, X₂)
//! p₀₀ = (1-p₁) · (1-p₂) + Cov(X₁, X₂)
//! ```
//!
//! # References
//!
//! Erdely (2017), Example 3.1, two Bernoulli events and their Fréchet bounds.
//! See `docs/REFERENCES.md#erdely-2017-bernoulli-subcopula`.

use super::stats::exact::signed_dyadic;
use super::summation::neumaier_sum;
use crate::{Error, Result};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

/// A validated two-event law. Rounded cells alone need not reproduce its
/// conditional probabilities or the boundaries seen by a binary64 uniform.
#[derive(Clone, Debug)]
pub struct CorrelatedBernoulli {
    p1: f64,
    p2: f64,
    correlation: Option<f64>,
    joint: [f64; 4],
    p2_given_x1: Option<f64>,
    p1_given_x2: Option<f64>,
    first_cut: f64,
    last_cut: f64,
}

// Fixed scale D = 2^1075 includes the extra bit in integer_decode's
// subnormal significand. All input values are exact integer multiples of 1/D.
const SHIFT: usize = 1075;

fn units(value: f64) -> BigInt {
    let (mantissa, exponent) = signed_dyadic(value);
    BigInt::from(mantissa) << (SHIFT as i32 + exponent) as usize
}

fn probability(n: &BigInt, d: &BigInt) -> Result<f64> {
    BigRational::new_raw(n.clone(), d.clone())
        .to_f64()
        .filter(|x| (0.0..=1.0).contains(x))
        .ok_or_else(|| Error::Computation("Bernoulli probability conversion failed".into()))
}

// Smallest binary64 >= the mathematical cut. Thus u < cut is exact for a
// supplied binary64 u, including at a tiny positive cut whose nearest is zero.
fn ceiling_cut(n: &BigInt, rounded: f64) -> f64 {
    if &(units(rounded) << (2 * SHIFT + 1)) < n {
        rounded.next_up()
    } else {
        rounded
    }
}

impl CorrelatedBernoulli {
    /// Construct a two-event law without projecting infeasible correlations.
    ///
    /// # Arguments
    ///
    /// * `p1` - Finite probability of the first event in [0, 1].
    /// * `p2` - Finite probability of the second event in [0, 1].
    /// * `correlation` - Required finite Pearson coefficient in the feasible
    ///   interval for two interior marginals. Supply `None` exactly when
    ///   at least one marginal is zero or one.
    ///
    /// # Errors
    ///
    /// Invalid inputs and infeasible laws are validation errors. A failed
    /// numerical reconstruction is a computation error.
    ///
    /// # Examples
    ///
    /// ```
    /// use finstack_quant_core::math::probability::CorrelatedBernoulli;
    /// let law = CorrelatedBernoulli::new(0.25, 0.75, Some(0.0))?;
    /// assert_eq!(law.get_joint(), (0.1875, 0.0625, 0.5625, 0.1875));
    /// # Ok::<(), finstack_quant_core::Error>(())
    /// ```
    pub fn new(p1: f64, p2: f64, correlation: Option<f64>) -> Result<Self> {
        let interior = validate_marginals(p1, p2)?;
        let rho = match (interior, correlation) {
            (true, Some(r)) if (-1.0..=1.0).contains(&r) => r,
            (false, None) => 0.0,
            _ => return Err(Error::Validation(
                "Bernoulli correlation must be finite and in [-1, 1] for interior marginals and absent for deterministic marginals".into()
            )),
        };

        let d = BigInt::one() << SHIFT;
        let a = units(p1);
        let b = units(p2);
        // At scale D^3 the covariance magnitude is the square root of an
        // integer of at most 6451 bits. Preserve the floor plus one sticky
        // bit for any fractional part. This distinguishes an exact endpoint
        // from either side without computing a rounded correlation bound.
        // All comparisons are against multiples of 1/D^3: even a conditional
        // rounding midpoint multiplied by its marginal is a multiple of 1/D^2.
        let product = &a * &b;
        let square = units(rho).pow(2) * &product * (&d - &a) * (&d - &b);
        let root = square.sqrt();
        let sticky = u8::from(&root * &root != square);
        let magnitude = (root << 1_usize) + sticky;
        let covariance = if rho < 0.0 { -magnitude } else { magnitude };
        // Use the common denominator 2*D^3 for the four cells and cuts.
        let total = d << (2 * SHIFT + 1);
        let first = a << (2 * SHIFT + 1);
        let second = b << (2 * SHIFT + 1);
        let both = (product << (SHIFT + 1)) + covariance;
        let only_first = &first - &both;
        let only_second = &second - &both;
        let either = &first + &only_second;
        let neither = &total - &either;
        if [&both, &only_first, &only_second, &neither]
            .iter()
            .any(|n| n.is_negative())
        {
            return Err(Error::Validation(format!(
                "infeasible Bernoulli correlation {rho} for marginals {p1}, {p2}"
            )));
        }

        let joint = [
            probability(&both, &total)?,
            probability(&only_first, &total)?,
            probability(&only_second, &total)?,
            probability(&neither, &total)?,
        ];
        let [p11, p10, p01, _] = joint;
        let first_cut = ceiling_cut(&both, p11);
        let last_cut = ceiling_cut(&either, probability(&either, &total)?);
        const LIMIT: f64 = 8.0 * f64::EPSILON;
        if (neumaier_sum(joint)? - 1.0).abs() > LIMIT
            || (neumaier_sum([p11, p10])? - p1).abs() > LIMIT
            || (neumaier_sum([p11, p01])? - p2).abs() > LIMIT
            || !(0.0 <= first_cut && first_cut <= p1 && p1 <= last_cut && last_cut <= 1.0)
        {
            return Err(Error::Computation(
                "Bernoulli mass, marginal or sampling cut reconstruction failed".into(),
            ));
        }
        let conditional = |marginal: &BigInt| {
            (!marginal.is_zero())
                .then(|| probability(&both, marginal))
                .transpose()
        };
        Ok(Self {
            p1,
            p2,
            correlation,
            joint,
            first_cut,
            last_cut,
            p2_given_x1: conditional(&first)?,
            p1_given_x2: conditional(&second)?,
        })
    }

    /// Transform a supplied uniform into an outcome in order 11, 10, 01, 00.
    /// Equality belongs to the next nonempty interval. A finite uniform grid
    /// need not reach every mathematically positive interval.
    ///
    /// # Arguments
    ///
    /// * `u` - Finite uniform in [0, 1). Supply independent uniforms for
    ///   independent draws.
    ///
    /// # Errors
    ///
    /// Returns a validation error for a nonfinite or out-of-range draw.
    pub fn sample(&self, u: f64) -> Result<(u8, u8)> {
        if !(0.0..1.0).contains(&u) {
            return Err(Error::Validation(format!(
                "uniform sample must be finite and in [0, 1), got {u}"
            )));
        }
        Ok(if u < self.first_cut {
            (1, 1)
        } else if u < self.p1 {
            (1, 0)
        } else if u < self.last_cut {
            (0, 1)
        } else {
            (0, 0)
        })
    }

    /// First marginal probability.
    pub fn get_p1(&self) -> f64 {
        self.p1
    }

    /// Second marginal probability.
    pub fn get_p2(&self) -> f64 {
        self.p2
    }

    /// Admitted Pearson coefficient, undefined for deterministic marginals.
    pub fn get_correlation(&self) -> Option<f64> {
        self.correlation
    }

    /// Probability of both events.
    pub fn get_p11(&self) -> f64 {
        self.joint[0]
    }

    /// Probability of only the first event.
    pub fn get_p10(&self) -> f64 {
        self.joint[1]
    }

    /// Probability of only the second event.
    pub fn get_p01(&self) -> f64 {
        self.joint[2]
    }

    /// Probability of neither event.
    pub fn get_p00(&self) -> f64 {
        self.joint[3]
    }

    /// Four individually rounded probabilities in order 11, 10, 01, 00.
    pub fn get_joint(&self) -> (f64, f64, f64, f64) {
        self.joint.into()
    }

    /// Second event given the first, undefined exactly when p1 is zero.
    /// The conditional is checked before construction succeeds.
    pub fn get_p2_given_x1(&self) -> Result<Option<f64>> {
        Ok(self.p2_given_x1)
    }

    /// First event given the second, undefined exactly when p2 is zero.
    /// The conditional is checked before construction succeeds.
    pub fn get_p1_given_x2(&self) -> Result<Option<f64>> {
        Ok(self.p1_given_x2)
    }
}

fn validate_marginals(p1: f64, p2: f64) -> Result<bool> {
    for (name, p) in [("p1", p1), ("p2", p2)] {
        if !(0.0..=1.0).contains(&p) {
            return Err(Error::Validation(format!(
                "Bernoulli marginal {name} must be finite and in [0, 1], got {p}"
            )));
        }
    }
    Ok(p1.min(p2) > 0.0 && p1.max(p2) < 1.0)
}

/// Rounded Fréchet bounds for a pair of Bernoulli events. A rounded endpoint
/// may be outside the exact feasible interval. Construction checks it separately.
/// Returns `None` if either marginal is deterministic.
///
/// # Arguments
///
/// * `p1` - Finite marginal probability of event one in [0, 1].
/// * `p2` - Finite marginal probability of event two in [0, 1].
///
/// # Errors
///
/// Invalid marginals are validation errors. Out-of-range numerical bounds
/// are computation errors.
pub fn correlation_bounds(p1: f64, p2: f64) -> Result<Option<(f64, f64)>> {
    if !validate_marginals(p1, p2)? {
        return Ok(None);
    }
    let m = p1.min(p2);
    let big = p1.max(p2);
    let upper = (m / big).sqrt() * ((1.0 - big) / (1.0 - m)).sqrt();
    // When big >= 1/2 its complement is exact by Sterbenz's lemma.
    let lower = if big < 0.5 || m <= 1.0 - big {
        -(m / (1.0 - big)).sqrt() * (big / (1.0 - m)).sqrt()
    } else {
        -((1.0 - big) / m).sqrt() * ((1.0 - m) / big).sqrt()
    };
    if !(-1.0 <= lower && lower <= upper && upper <= 1.0) {
        return Err(Error::Computation(
            "Bernoulli correlation bounds out of range".into(),
        ));
    }
    Ok(Some((lower, upper)))
}

/// Convert a dimensionless cumulative hazard `H >= 0` into cumulative or
/// conditional default probability `1 - exp(-H)` without cancellation near zero.
///
/// # Arguments
///
/// * `integrated_hazard` - Dimensionless non-negative integrated hazard (`0 <= H <= ∞`).
///
/// # Returns
///
/// Default probability in `[0, 1]`, preserving small probabilities cleanly via
/// `-expm1(-H)` and mapping `+∞` to `1.0`.
///
/// # Errors
///
/// Returns `Error::Validation` if `integrated_hazard` is negative or NaN.
#[inline]
pub fn hazard_to_pd(integrated_hazard: f64) -> crate::Result<f64> {
    if integrated_hazard.is_nan() || integrated_hazard < 0.0 {
        return Err(crate::Error::Validation(format!(
            "integrated hazard must be non-negative and non-NaN, got {integrated_hazard}"
        )));
    }
    if integrated_hazard == 0.0 {
        return Ok(0.0);
    }
    if integrated_hazard.is_infinite() {
        return Ok(1.0);
    }
    Ok((-super::elementary::expm1(-integrated_hazard)).clamp(0.0, 1.0))
}

/// Convert a default probability `p` in `[0, 1]` into its dimensionless
/// integrated hazard `-ln(1 - p)` without precision loss near zero.
///
/// # Arguments
///
/// * `pd` - Finite default probability in `[0, 1]`.
///
/// # Returns
///
/// Non-negative integrated hazard, returning `0.0` at `p = 0` and `+∞` at
/// `p = 1`.
///
/// # Errors
///
/// Returns `Error::Validation` if `pd` is NaN or outside `[0, 1]`.
#[inline]
pub fn pd_to_hazard(pd: f64) -> crate::Result<f64> {
    if pd.is_nan() || !(0.0..=1.0).contains(&pd) {
        return Err(crate::Error::Validation(format!(
            "default probability must be finite and in [0, 1], got {pd}"
        )));
    }
    if pd == 0.0 {
        return Ok(0.0);
    }
    if pd.to_bits() == 1.0_f64.to_bits() {
        return Ok(f64::INFINITY);
    }
    Ok(-super::elementary::log1p(-pd))
}

/// Compose two sequential conditional default probabilities `p1` and `p2`
/// across contiguous adjacent intervals via `p1 + (1 - p1) * p2` without
/// subtraction cancellation for small probabilities.
///
/// # Arguments
///
/// * `first_pd` - Conditional default probability over the first sub-interval in `[0, 1]`.
/// * `second_conditional_pd` - Conditional default probability over the second sub-interval
///   given survival to the boundary, in `[0, 1]`.
///
/// # Returns
///
/// Composite conditional default probability in `[0, 1]`.
///
/// # Errors
///
/// Returns `Error::Validation` if either probability is NaN or outside `[0, 1]`.
#[inline]
pub fn compose_conditional_pds(first_pd: f64, second_conditional_pd: f64) -> crate::Result<f64> {
    if first_pd.is_nan()
        || second_conditional_pd.is_nan()
        || !(0.0..=1.0).contains(&first_pd)
        || !(0.0..=1.0).contains(&second_conditional_pd)
    {
        return Err(crate::Error::Validation(
            "conditional default probabilities must be finite and in [0, 1]".into(),
        ));
    }
    Ok((1.0 - first_pd)
        .mul_add(second_conditional_pd, first_pd)
        .clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Independent decimal covariance tables, ordered as (11, 10, 01, 00).
    // One epsilon of absolute error allows binary64 cell rounding.
    fn assert_joint_cells(dist: &CorrelatedBernoulli, expected: [f64; 4]) {
        let (p11, p10, p01, p00) = dist.get_joint();
        for (actual, target) in [p11, p10, p01, p00].into_iter().zip(expected) {
            assert!((0.0..=1.0).contains(&actual));
            assert!(
                (actual - target).abs() <= f64::EPSILON,
                "{actual} vs {target}"
            );
        }
    }

    #[test]
    fn test_joint_probabilities_and_marginals() {
        for (p1, p2, rho, expected) in [
            (0.5, 0.5, 0.0, [0.25, 0.25, 0.25, 0.25]),
            (0.6, 0.4, 0.3, [0.312, 0.288, 0.088, 0.312]),
            (0.3, 0.7, -0.2, [0.168, 0.132, 0.532, 0.168]),
            (0.1, 0.9, 0.0, [0.09, 0.01, 0.81, 0.09]),
            (0.5, 0.5, 0.5, [0.375, 0.125, 0.125, 0.375]),
            (0.5, 0.5, 0.8, [0.45, 0.05, 0.05, 0.45]),
            (0.1, 0.9, -0.2, [0.072, 0.028, 0.828, 0.072]),
            (0.3, 0.7, 0.4, [0.294, 0.006, 0.406, 0.294]),
            (0.8, 0.2, -0.5, [0.08, 0.72, 0.12, 0.08]),
        ] {
            let dist = CorrelatedBernoulli::new(p1, p2, Some(rho)).expect("valid probabilities");
            assert_eq!(dist.get_p1(), p1);
            assert_eq!(dist.get_p2(), p2);
            assert_joint_cells(&dist, expected);
        }
    }

    #[test]
    fn test_joint_probabilities_extreme_correlations() {
        assert!(CorrelatedBernoulli::new(0.5, 0.5, Some(2.0)).is_err());
        assert!(CorrelatedBernoulli::new(0.5, 0.5, Some(-2.0)).is_err());
        let upper = CorrelatedBernoulli::new(0.5, 0.5, Some(1.0)).unwrap();
        let lower = CorrelatedBernoulli::new(0.5, 0.5, Some(-1.0)).unwrap();
        assert_eq!(upper.get_joint(), (0.5, 0.0, 0.0, 0.5));
        assert_eq!(lower.get_joint(), (0.0, 0.5, 0.5, 0.0));
    }

    #[test]
    fn test_joint_probabilities_independent() {
        let dist = CorrelatedBernoulli::new(0.4, 0.6, Some(0.0)).unwrap();
        assert_joint_cells(&dist, [0.24, 0.16, 0.36, 0.24]);
    }

    #[test]
    fn test_positive_correlation_increases_joint() {
        for (rho, expected) in [(-0.5, 0.125), (0.0, 0.25), (0.5, 0.375)] {
            let dist = CorrelatedBernoulli::new(0.5, 0.5, Some(rho)).unwrap();
            assert_eq!(dist.get_p11(), expected);
        }
    }

    #[test]
    fn test_correlated_bernoulli_creation() {
        let dist = CorrelatedBernoulli::new(0.5, 0.5, Some(0.5)).expect("valid distribution");
        assert!((dist.get_p1() - 0.5).abs() < 1e-10);
        assert!((dist.get_p2() - 0.5).abs() < 1e-10);
        assert!((dist.get_correlation().unwrap() - 0.5).abs() < 1e-10);
    }

    #[test]
    fn rare_marginals_preserve_feasible_dependence() {
        // Exact binary probabilities at powers -35 and -40, with
        // independent joint probabilities at powers -70 and -80.
        for (p, independent) in [
            (2.9103830456733704e-11, 8.470329472543003e-22),
            (9.094947017729282e-13, 8.271806125530277e-25),
        ] {
            let perfect = CorrelatedBernoulli::new(p, p, Some(1.0)).expect("equal marginals");
            assert_eq!(perfect.get_p11(), p);
            assert_eq!(perfect.get_p2_given_x1().unwrap().unwrap(), 1.0);
            assert_eq!(
                CorrelatedBernoulli::new(p, p, Some(0.0)).unwrap().get_p11(),
                independent
            );
            assert!(CorrelatedBernoulli::new(p, p, Some(-1.0)).is_err());
        }
        assert!(CorrelatedBernoulli::new(0.05, 0.95, Some(0.9)).is_err());
    }

    #[test]
    fn test_sample() {
        let dist = CorrelatedBernoulli::new(0.5, 0.5, Some(0.0)).expect("valid distribution");

        // At u=0, should get (1, 1)
        let (x1, x2) = dist.sample(0.0).expect("valid uniform");
        assert_eq!((x1, x2), (1, 1));

        // At u=0.99, should get (0, 0)
        let (x1, x2) = dist.sample(0.99).expect("valid uniform");
        assert_eq!((x1, x2), (0, 0));
    }

    #[test]
    fn test_sample_covers_all_joint_buckets() {
        let dist = CorrelatedBernoulli::new(0.5, 0.5, Some(0.0)).expect("valid distribution");

        assert_eq!(dist.get_joint(), (0.25, 0.25, 0.25, 0.25));
        assert_eq!(dist.sample(0.125).expect("sample"), (1, 1));
        assert_eq!(dist.sample(0.375).expect("sample"), (1, 0));
        assert_eq!(dist.sample(0.625).expect("sample"), (0, 1));
        assert_eq!(dist.sample(0.875).expect("sample"), (0, 0));
    }

    #[test]
    fn correlated_bernoulli_rejects_invalid_inputs() {
        for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(CorrelatedBernoulli::new(invalid, 0.5, Some(0.0)).is_err());
            assert!(CorrelatedBernoulli::new(0.5, invalid, Some(0.0)).is_err());
            assert!(CorrelatedBernoulli::new(0.5, 0.5, Some(invalid)).is_err());
        }
        assert!(CorrelatedBernoulli::new(-0.1, 0.5, Some(0.0)).is_err());
        assert!(CorrelatedBernoulli::new(0.5, 1.1, Some(0.0)).is_err());
        assert!(CorrelatedBernoulli::new(0.5, 0.5, Some(1.1)).is_err());

        let dist = CorrelatedBernoulli::new(0.5, 0.5, Some(0.0)).expect("valid distribution");
        for invalid in [-0.1, 1.0, 1.1, f64::NAN, f64::INFINITY] {
            assert!(dist.sample(invalid).is_err());
        }
    }

    #[test]
    fn test_correlation_bounds() {
        let (rho_min, rho_max) = correlation_bounds(0.5, 0.5)
            .expect("valid marginals")
            .unwrap();

        assert_eq!((rho_min, rho_max), (-1.0, 1.0));
    }

    #[test]
    fn test_conditional_probabilities() {
        let dist = CorrelatedBernoulli::new(0.6, 0.4, Some(0.5)).expect("valid distribution");

        assert!((dist.get_p2_given_x1().unwrap().unwrap() - 0.6).abs() <= f64::EPSILON);
        assert!((dist.get_p1_given_x2().unwrap().unwrap() - 0.9).abs() <= f64::EPSILON);
    }

    #[test]
    fn test_joint_probabilities_accessor() {
        let dist = CorrelatedBernoulli::new(0.6, 0.4, Some(0.3)).expect("valid distribution");
        let (p11, p10, p01, p00) = dist.get_joint();

        assert_joint_cells(&dist, [0.312, 0.288, 0.088, 0.312]);
        assert_eq!(p11, dist.get_p11());
        assert_eq!(p10, dist.get_p10());
        assert_eq!(p01, dist.get_p01());
        assert_eq!(p00, dist.get_p00());
    }

    #[test]
    fn deterministic_laws_require_absent_correlation() {
        for (a, b) in [(0.0, 0.75), (1.0, 0.5), (0.5, 0.0), (0.5, 1.0)] {
            assert_eq!(correlation_bounds(a, b).unwrap(), None);
            assert!(CorrelatedBernoulli::new(a, b, Some(0.0)).is_err());
        }
        assert!(CorrelatedBernoulli::new(0.5, 0.5, None).is_err());
        let d = CorrelatedBernoulli::new(0.0, 0.75, None).unwrap();
        assert_eq!(d.get_joint(), (0.0, 0.0, 0.75, 0.25));
        assert_eq!(d.get_correlation(), None);
        assert_eq!(d.get_p2_given_x1().unwrap(), None);
        assert_eq!(d.get_p1_given_x2().unwrap(), Some(0.0));
        assert_eq!(d.sample(0.0).unwrap(), (0, 1));
        assert_eq!(d.sample(0.75).unwrap(), (0, 0));
        let d = CorrelatedBernoulli::new(1.0, 0.0, None).unwrap();
        assert_eq!(d.get_p2_given_x1().unwrap(), Some(0.0));
        assert_eq!(d.get_p1_given_x2().unwrap(), None);
        assert_eq!(d.sample(0.999_999_999_999_999_9).unwrap(), (1, 0));
    }

    #[test]
    fn feasibility_uses_exact_inputs_not_display_bounds() {
        // Independent 130-digit decimal calculations from the represented
        // marginals and coefficient. At 1/3 the smaller discordant cell is
        // zero, at the neighboring binary64 values it is 2^-58 or -2^-57.
        let (lo, hi) = correlation_bounds(0.25, 0.75).unwrap().unwrap();
        assert_eq!(lo, -1.0);
        assert!((hi - 0.333_333_333_333_333_3).abs() <= f64::EPSILON);
        let d = CorrelatedBernoulli::new(0.25, 0.75, Some(0.333_333_333_333_333_3)).unwrap();
        assert_eq!(d.get_p10(), 3.469446951953614e-18);
        for (a, b, r) in [
            (0.25, 0.75, 0.333_333_333_333_333_37),
            (0.25, 0.75, 0.5),
            (0.5, 0.500_000_000_000_000_1, -1.0),
            (0.5, 0.500_000_000_000_000_1, 1.0),
            (0.2, 0.6, 0.408_248_290_463_863_1),
        ] {
            assert!(matches!(
                CorrelatedBernoulli::new(a, b, Some(r)),
                Err(Error::Validation(_))
            ));
        }
        let d =
            CorrelatedBernoulli::new(0.5, 0.500_000_000_000_000_1, Some(-0.999_999_999_999_999_8))
                .unwrap();
        assert_eq!(d.get_p11(), 1.1102230246251565e-16);
        assert_eq!(d.get_p00(), 6.1629758220391534e-33);
        assert_eq!(d.sample(1.1102230246251565e-16).unwrap(), (1, 1));
        let d = CorrelatedBernoulli::new(0.2, 0.6, Some(-0.612_372_435_695_794_5)).unwrap();
        assert_eq!(d.get_p11(), 9.236229053466698e-18);
    }

    #[test]
    fn subnormal_cells_retain_their_law() {
        // CORE-NUMERICS-16 exact dyadic cases. For equal marginals eta and
        // rho=1/2, P11=(eta+eta²)/2 lies above the halfway rounding tie.
        let d = CorrelatedBernoulli::new(5e-324, 5e-324, Some(0.5)).unwrap();
        assert_eq!(d.get_joint(), (5e-324, 0.0, 0.0, 1.0));
        assert_eq!(d.get_p2_given_x1().unwrap(), Some(0.5));
        assert_eq!(d.get_p1_given_x2().unwrap(), Some(0.5));
        assert_eq!(d.sample(5e-324).unwrap(), (0, 1));
        let d = CorrelatedBernoulli::new(5e-324, 0.5, Some(0.0)).unwrap();
        assert_eq!(d.get_p11(), 0.0);
        assert_eq!(d.get_p2_given_x1().unwrap(), Some(0.5));
        assert_eq!(d.sample(0.0).unwrap(), (1, 1));
        let d = CorrelatedBernoulli::new(0.5, 1e-323, Some(0.0)).unwrap();
        assert_eq!(d.sample(0.5).unwrap(), (0, 1));
        let d = CorrelatedBernoulli::new(2.409919865102884e-181, 2.409919865102884e-181, Some(0.5))
            .unwrap();
        assert_eq!(d.get_p11(), 1.204959932551442e-181);
    }

    #[test]
    fn half_open_cuts_skip_structural_zeros() {
        let d = CorrelatedBernoulli::new(0.25, 0.75, Some(0.0)).unwrap();
        assert_eq!(d.get_joint(), (0.1875, 0.0625, 0.5625, 0.1875));
        assert_eq!(d.sample(0.1875).unwrap(), (1, 0));
        assert_eq!(d.sample(0.25).unwrap(), (0, 1));
        assert_eq!(d.sample(0.8125).unwrap(), (0, 0));
        let d = CorrelatedBernoulli::new(0.5, 0.5, Some(-1.0)).unwrap();
        assert_eq!(d.sample(0.0).unwrap(), (1, 0));
        assert_eq!(d.sample(0.5).unwrap(), (0, 1));
        assert!(d.sample(1.0).is_err());
        let d = CorrelatedBernoulli::new(0.5, 0.5, Some(1.0)).unwrap();
        assert_eq!(d.sample(0.5).unwrap(), (0, 0));
    }

    #[test]
    fn hazard_and_pd_conversions_preserve_tiny_and_boundary_probabilities() {
        assert_eq!(hazard_to_pd(0.0).expect("zero hazard"), 0.0);
        assert_eq!(hazard_to_pd(f64::INFINITY).expect("inf hazard"), 1.0);
        assert_eq!(hazard_to_pd(1e-18).expect("tiny hazard"), 1e-18);
        assert_eq!(hazard_to_pd(1e-300).expect("ultra-tiny hazard"), 1e-300);

        assert_eq!(pd_to_hazard(0.0).expect("zero pd"), 0.0);
        assert_eq!(pd_to_hazard(1.0).expect("unit pd"), f64::INFINITY);
        assert_eq!(pd_to_hazard(1e-18).expect("tiny pd"), 1e-18);
        assert_eq!(pd_to_hazard(1e-300).expect("ultra-tiny pd"), 1e-300);

        let p = 1.0 - 1e-15;
        let h = pd_to_hazard(p).expect("near-one pd");
        let back = hazard_to_pd(h).expect("round-trip near-one");
        assert!((back - p).abs() < 1e-14);

        let comp = compose_conditional_pds(1e-18, 2e-18).expect("tiny compose");
        assert!((comp - 3e-18).abs() <= 1e-33);
        assert_eq!(compose_conditional_pds(1.0, 0.25).expect("abs first"), 1.0);
        assert_eq!(compose_conditional_pds(0.25, 1.0).expect("abs second"), 1.0);

        assert!(hazard_to_pd(-1e-18).is_err());
        assert!(hazard_to_pd(f64::NAN).is_err());
        assert!(pd_to_hazard(-1e-18).is_err());
        assert!(pd_to_hazard(1.1).is_err());
        assert!(pd_to_hazard(f64::NAN).is_err());
        assert!(compose_conditional_pds(-0.1, 0.5).is_err());
        assert!(compose_conditional_pds(0.5, 1.1).is_err());
    }
}
