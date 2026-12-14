//! One-factor Gaussian copula for credit portfolio correlation.
//!
//! The standard market model for credit derivative correlation modeling.
//! Assumes a single systematic factor drives all defaults.
//!
//! # Mathematical Model
//!
//! Latent variable for entity i:
//! ```text
//! Aᵢ = √ρ · Z + √(1-ρ) · εᵢ
//! ```
//!
//! where:
//! - ρ is the asset correlation
//! - Z ~ N(0,1) is the common (systematic) factor
//! - εᵢ ~ N(0,1) is the idiosyncratic factor for entity i
//!
//! Default occurs when: Aᵢ ≤ Φ⁻¹(PD)
//!
//! # Conditional Default Probability
//!
//! Given the systematic factor Z:
//! ```text
//! P(default | Z) = Φ((Φ⁻¹(PD) - √ρ · Z) / √(1-ρ))
//! ```
//!
//! # Limitations
//!
//! - Zero tail dependence below perfect correlation
//! - Correlation "smile" required via base correlation framework
//! - Static correlation doesn't capture stress dynamics
//!
//! # Numerical Dependencies
//!
//! - Standard-normal CDF Φ and inverse-CDF Φ⁻¹ are delegated to
//!   [`finstack_quant_core::math::special_functions::norm_cdf`] (`libm::erfc`)
//!   and `standard_normal_inv_cdf` (owned Acklam seed with Halley / log-`erfcx`
//!   refinement), delivering `<= 2 ULP` accuracy into the far tails.
//!
//! # References
//!
//! - Gaussian copula reference: `docs/REFERENCES.md#li-2000-gaussian-copula`
//!

use super::Copula;
/// One-factor Gaussian copula model.
///
/// The industry-standard model for credit index tranche pricing,
/// used with base correlation to capture the correlation smile.
///
/// # Numerical Stability
///
/// - Every valid correlation in `[0, 1]` is preserved exactly.
/// - The exact independence and comonotonic boundary limits are implemented.
///
/// # References
///
/// - `docs/REFERENCES.md#li-2000-gaussian-copula`
#[derive(Clone, Debug)]
pub struct GaussianCopula;

impl Default for GaussianCopula {
    fn default() -> Self {
        Self::new()
    }
}

impl GaussianCopula {
    /// Create a one-factor Gaussian copula.
    ///
    /// # Returns
    ///
    /// The one-factor Gaussian copula.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_models::correlation::{Copula, GaussianCopula};
    ///
    /// let copula = GaussianCopula::new();
    /// let cond_pd = copula.conditional_default_prob(0.05, &[-1.0], 0.30).unwrap();
    ///
    /// assert!(cond_pd > 0.0 && cond_pd < 1.0);
    /// ```
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl Copula for GaussianCopula {
    fn spec(&self) -> crate::correlation::CopulaSpec {
        crate::correlation::CopulaSpec::Gaussian
    }
    fn model_name(&self) -> &'static str {
        "One-Factor Gaussian Copula"
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::math::special_functions::standard_normal_inv_cdf;

    #[test]
    fn test_gaussian_copula_creation() {
        let copula = GaussianCopula::new();
        assert_eq!(copula.num_factors(), 1);
        assert_eq!(copula.model_name(), "One-Factor Gaussian Copula");
    }

    #[test]
    fn test_conditional_default_prob_at_zero_factor() {
        let copula = GaussianCopula::new();
        let pd = 0.05; // 5% default probability
        let correlation = 0.30;

        // At Z=0, the conditional probability is Φ(Φ⁻¹(PD) / √(1-ρ))
        let cond_prob = copula
            .conditional_default_prob(0.05, &[0.0], correlation)
            .unwrap();

        assert!(cond_prob > 0.0 && cond_prob < 1.0);
        // At Z=0 with positive correlation, conditional should differ from unconditional
        assert!(
            cond_prob < pd,
            "At Z=0 with correlation, conditional should differ from unconditional"
        );
    }

    #[test]
    fn test_conditional_default_prob_increases_with_negative_z() {
        let copula = GaussianCopula::new();
        let correlation = 0.30;

        let prob_z_neg = copula
            .conditional_default_prob(0.05, &[-2.0], correlation)
            .unwrap();
        let prob_z_zero = copula
            .conditional_default_prob(0.05, &[0.0], correlation)
            .unwrap();
        let prob_z_pos = copula
            .conditional_default_prob(0.05, &[2.0], correlation)
            .unwrap();

        // Negative Z (bad market) should increase default probability
        assert!(prob_z_neg > prob_z_zero);
        // Positive Z (good market) should decrease default probability
        assert!(prob_z_pos < prob_z_zero);
    }

    #[test]
    fn test_integration_recovers_unconditional() {
        let copula = GaussianCopula::new();
        let pd = 0.05;
        let correlation = 0.30;

        // E[P(default|Z)] should equal P(default)
        let integrated_prob = super::super::oracle::normals(1, 20, &|z| {
            Ok(copula
                .conditional_default_prob(0.05, z, correlation)
                .unwrap())
        })
        .unwrap();

        assert!(
            (integrated_prob - pd).abs() < 0.001,
            "Integrated probability {} should equal unconditional {}",
            integrated_prob,
            pd
        );
    }

    #[test]
    fn test_zero_tail_dependence() {
        let copula = GaussianCopula::new();
        assert_eq!(copula.tail_dependence(0.5).unwrap(), 0.0);
    }

    #[test]
    fn test_extreme_correlation_handling() {
        let copula = GaussianCopula::new();

        // Very low correlation should give near-unconditional probability
        let prob_low = copula
            .conditional_default_prob(0.05, &[0.0], 0.001)
            .unwrap();
        assert!((prob_low - 0.05).abs() < 0.001);

        // Near-perfect correlation should saturate toward the indicator
        // 1{z ≥ -c} (i.e. Aᵢ ≈ Z so default iff Z ≤ c = -1.645).
        let prob_high_neg_z = copula
            .conditional_default_prob(0.05, &[-2.0], 0.99)
            .unwrap();
        let prob_high_pos_z = copula.conditional_default_prob(0.05, &[2.0], 0.99).unwrap();
        assert!(
            prob_high_neg_z > 0.99,
            "ρ=0.99, z=-2 should be near 1 (default virtually certain), got {prob_high_neg_z}"
        );
        assert!(
            prob_high_pos_z < 1e-6,
            "ρ=0.99, z=+2 should be effectively zero, got {prob_high_pos_z}"
        );
    }

    #[test]
    fn perfect_correlation_uses_exact_indicator_limit() {
        let threshold = standard_normal_inv_cdf(0.05).expect("valid marginal");
        let copula = GaussianCopula::new();
        assert_eq!(
            copula.conditional_default_prob(0.05, &[-2.0], 1.0).unwrap(),
            1.0
        );
        assert_eq!(
            copula.conditional_default_prob(0.05, &[2.0], 1.0).unwrap(),
            0.0
        );
        assert_eq!(
            copula
                .conditional_default_prob(0.05, &[threshold], 1.0)
                .unwrap(),
            1.0
        );
    }

    #[test]
    fn test_latent_variable_marginal_recovers_pd() {
        // Per-name latent draw Aᵢ = √ρ·Z + √(1−ρ)·εᵢ must be marginally
        // N(0,1): the fraction of draws below Φ⁻¹(PD) must equal PD. This is
        // the correctness anchor for finite-pool simulation — without it the
        // realized default count would be biased.
        use crate::monte_carlo::rng::philox::PhiloxRng;
        use crate::monte_carlo::traits::RandomStream;

        let copula = GaussianCopula::new();
        let pd = 0.05;
        let threshold = standard_normal_inv_cdf(pd).expect("valid marginal");
        let rho = 0.30;

        let mut rng = PhiloxRng::new(7);
        let trials = 400_000usize;
        let mut defaults = 0usize;
        for _ in 0..trials {
            let z = rng.next_std_normal().expect("normal draw");
            let eps = rng.next_std_normal().expect("normal draw");
            if copula
                .spec()
                .prepare(rho)
                .unwrap()
                .condition(&[z])
                .unwrap()
                .event(threshold, eps)
                .unwrap()
            {
                defaults += 1;
            }
        }
        let realized = defaults as f64 / trials as f64;
        // 3-sigma binomial MC error at p=0.05, n=4e5 is ≈ 0.001.
        assert!(
            (realized - pd).abs() < 0.0015,
            "latent-variable marginal {realized} should recover PD {pd}"
        );
    }

    #[test]
    fn zero_correlation_preserves_independence_exactly() {
        let copula = GaussianCopula::new();
        let pd = 0.05;

        for z in [-2.0, 0.0, 2.0] {
            let conditional = copula.conditional_default_prob(0.05, &[z], 0.0).unwrap();
            assert_eq!(conditional, pd);
        }
    }
}
