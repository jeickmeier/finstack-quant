//! Student-t copula for tail dependence modeling in credit portfolio pricing.
//!
//! Every name has the same positive scale `W = χ²(ν)/ν` and common normal
//! shock `Z`. With family quantile `c = t_ν⁻¹(PD)`, the default event is
//! `√ρ Z + √(1−ρ) εᵢ ≤ c √W`. Conditional probabilities integrate only the
//! independent normal residual `εᵢ`, holding both common inputs fixed.
//!
//! # Tail Dependence
//!
//! Lower tail dependence coefficient:
//! ```text
//! λ_L = 2 · t_{ν+1}(-√((ν+1)(1-ρ)/(1+ρ)))
//! ```
//!
//! - As ν → ∞, converges to Gaussian (λ_L → 0)
//! - Lower ν = higher tail dependence
//! - Typical market calibration: ν ∈ [4, 10] for CDX tranches
//!
//! # Integration Approach
//!
//! Uses the variance-gamma mixing representation with **two factor slots**
//! `[Z, W]` so the semi-analytic engine prices the true shared-W t-copula:
//! - Outer integral over W ~ Gamma(ν/2, ν/2) using Gauss-Laguerre quadrature
//! - Inner Gaussian integration over Z conditional on W
//! - [`Copula::conditional_default_prob`] dispatches a 2-length `[z, w]`
//!   realization to the (Z, W)-conditional `Φ((c·√W − √ρ·Z)/√(1−ρ))`
//!
//! Conditional independence across names holds only given **both** Z and W.
//! Conditioning on the t-variate `M = Z/√W` alone (a 1-factor quadrature)
//! understates joint-default clustering: it integrates W out before imposing
//! conditional independence, which prices a different model than the
//! per-name MC path samples.
//!
//! # References
//!
//! - Student-t copula theory: `docs/REFERENCES.md#demarta-mcneil-2005-t-copula` `docs/REFERENCES.md#mcneil-frey-embrechts-qrm`
//!
//! - Correlation-dependent credit valuation: `docs/REFERENCES.md#hull-predescu-white-2005`
//!

use super::Copula;
use finstack_quant_core::math::distributions::chi_squared_quantile;
use finstack_quant_core::math::special_functions::student_t_cdf;
#[cfg(test)]
use finstack_quant_core::math::special_functions::student_t_inv_cdf;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use nalgebra::{DMatrix, SymmetricEigen};

/// Student-t copula with configurable degrees of freedom.
///
/// Captures tail dependence - the tendency for defaults to cluster
/// during market stress more than Gaussian correlation predicts.
///
/// Implements the standard multivariate t-copula (shared mixing variable)
/// per Demarta & McNeil (2005).
///
/// # References
///
/// - `docs/REFERENCES.md#demarta-mcneil-2005-t-copula` `docs/REFERENCES.md#mcneil-frey-embrechts-qrm`
/// - `docs/REFERENCES.md#hull-predescu-white-2005`
#[derive(Clone, Debug)]
pub struct StudentTCopula {
    /// Degrees of freedom (ν > 2 required for finite variance)
    degrees_of_freedom: f64,
}

impl StudentTCopula {
    /// Create a Student-t copula with specified degrees of freedom.
    ///
    /// # Arguments
    /// * `df` - Finite degrees of freedom in `(2, 1e8]`.
    ///
    /// # Returns
    ///
    /// A Student-t copula with `df` degrees of freedom.
    ///
    /// # Errors
    /// Returns [`crate::correlation::Error::InvalidStudentTDegreesOfFreedom`] if `df` is nonfinite or outside `(2, 1e8]`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_models::correlation::{Copula, StudentTCopula};
    ///
    /// let copula = StudentTCopula::new(5.0).expect("valid df");
    /// let lambda = copula.tail_dependence(0.50).unwrap();
    ///
    /// assert!(lambda > 0.0);
    /// ```
    pub fn new(df: f64) -> crate::correlation::Result<Self> {
        super::spec::validate_student_t_degrees_of_freedom(df)?;
        Ok(Self {
            degrees_of_freedom: df,
        })
    }

    /// Compute quadrature for W ~ Gamma(ν/2, ν/2) integration.
    ///
    /// W = χ²(ν)/ν has a Gamma(ν/2, 2/ν) distribution (shape=ν/2, scale=2/ν).
    ///
    /// The density is: f(w) = (ν/2)^{ν/2} / Γ(ν/2) · w^{ν/2-1} · exp(-νw/2)
    ///
    /// Using the substitution u = νw/2 (so w = 2u/ν, dw = 2/ν du):
    /// ∫ g(w) f(w) dw = ∫ g(2u/ν) · u^{ν/2-1} · exp(-u) / Γ(ν/2) du
    ///
    /// Generalized Laguerre polynomials absorb the full Gamma weight. Their
    /// Golub-Welsch Jacobi matrix is formed directly in `W = u / shape`
    /// coordinates, keeping its entries finite even for very large ν. Squared
    /// first components of its orthonormal eigenvectors are probability weights:
    /// no Gamma function, density reweighting, or node filtering is required.
    ///
    /// # Arguments
    ///
    /// * `nu` - Student-t degrees of freedom in `(2, 1e8]`.
    /// * `order` - Number of scale nodes from 10 through 64.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid inputs, eigensolver nonconvergence, or a rule
    /// whose nodes, weights or first two moments fail numerical checks.
    pub fn mixing_quadrature(nu: f64, order: u8) -> finstack_quant_core::Result<Vec<(f64, f64)>> {
        super::spec::validate_student_t_degrees_of_freedom(nu)?;
        let effective_n = usize::from(order);
        if !(MIN_LAGUERRE_ORDER..=MAX_LAGUERRE_ORDER).contains(&effective_n) {
            return Err(finstack_quant_core::Error::Validation(
                "Student-t mixing order must be in 10..=64".into(),
            ));
        }
        let shape = nu / 2.0;
        let mut jacobi = DMatrix::<f64>::zeros(effective_n, effective_n);
        for k in 0..effective_n {
            let k_float = k as f64;
            jacobi[(k, k)] = 1.0 + 2.0 * k_float / shape;
            if k > 0 {
                let off_diagonal = ((k_float / shape) * (1.0 + (k_float - 1.0) / shape)).sqrt();
                jacobi[(k, k - 1)] = off_diagonal;
                jacobi[(k - 1, k)] = off_diagonal;
            }
        }
        let eigen = SymmetricEigen::try_new(jacobi, f64::EPSILON, 8192).ok_or_else(|| {
            finstack_quant_core::Error::Internal(
                "Student-t mixing quadrature eigensolver did not converge".into(),
            )
        })?;
        let mut nodes_weights: Vec<_> = (0..effective_n)
            .map(|index| {
                let first_component = eigen.eigenvectors[(0, index)];
                (eigen.eigenvalues[index], first_component * first_component)
            })
            .collect();
        nodes_weights.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut mass = NeumaierAccumulator::new();
        let mut mean = NeumaierAccumulator::new();
        let mut variance = NeumaierAccumulator::new();
        let mut previous = 0.0;
        for &(node, weight) in &nodes_weights {
            if !node.is_finite() || node <= previous || !weight.is_finite() || weight <= 0.0 {
                return Err(finstack_quant_core::Error::Internal(
                    "Student-t mixing quadrature has unresolved nodes or weights".into(),
                ));
            }
            mass.add(weight)?;
            mean.add(weight * node)?;
            variance.add(weight * (node - 1.0).powi(2))?;
            previous = node;
        }
        if (mass.get_total()? - 1.0).abs() > 1e-12
            || (mean.get_total()? - 1.0).abs() > 1e-12
            || (variance.get_total()? * shape - 1.0).abs() > 1e-8
        {
            return Err(finstack_quant_core::Error::Internal(
                "Student-t mixing quadrature failed its moment checks".into(),
            ));
        }
        Ok(nodes_weights)
    }
}

/// Floor on the Student-t copula's Gauss-Laguerre outer-integration order.
///
/// At least ten nodes resolve the mixing distribution for low-degree rules;
/// callers can increase the order to check nonlinear loss-integral convergence.
const MIN_LAGUERRE_ORDER: usize = 10;

/// Upper bound on the Gauss-Laguerre order accepted by the Student-t
/// copula. The `O(n²)` Golub-Welsch eigendecomposition remains cheap below this bound;
/// above it, numerical conditioning of the Jacobi matrix starts to
/// erode reliable weight recovery for the highest-index nodes.
const MAX_LAGUERRE_ORDER: usize = 64;

impl Copula for StudentTCopula {
    fn spec(&self) -> crate::correlation::CopulaSpec {
        crate::correlation::CopulaSpec::StudentT {
            degrees_of_freedom: self.degrees_of_freedom,
        }
    }
    fn sample_mixing(&self, u01: f64) -> finstack_quant_core::Result<f64> {
        // Variance-mixture representation of the multivariate t-copula:
        // every name shares W = χ²(ν)/ν. Inverse-CDF sampling from a single
        // uniform keeps the draw deterministic and order-stable (no rejection
        // loop), which is required for bit-identical serial/parallel results.
        super::validate_mixing_uniform(u01)?;
        let nu = self.degrees_of_freedom;
        let mixing = chi_squared_quantile(u01, nu)? / nu;
        if !mixing.is_finite() || mixing <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Student-t mixing transform must produce a finite positive value, got {mixing}"
            )));
        }
        Ok(mixing)
    }

    fn model_name(&self) -> &'static str {
        "Student-t Copula"
    }

    fn tail_dependence(&self, correlation: f64) -> finstack_quant_core::Result<f64> {
        finstack_quant_core::validation::validate_f64_unit_interval(correlation, "correlation")?;
        if correlation >= 1.0 {
            return Ok(1.0);
        }
        let df = self.degrees_of_freedom + 1.0;
        let arg = -(df * (1.0 - correlation) / (1.0 + correlation)).sqrt();
        Ok(2.0 * student_t_cdf(arg, df)?)
    }
}

#[cfg(test)]
mod tests {
    use super::super::oracle;
    use super::*;
    use finstack_quant_core::math::special_functions::norm_cdf;
    use finstack_quant_core::math::special_functions::standard_normal_inv_cdf;

    #[test]
    fn mixing_orders_and_degrees_of_freedom_validate() {
        for bad_order in [0, 9, 65] {
            assert!(StudentTCopula::mixing_quadrature(4.0, bad_order).is_err());
        }
        assert!(StudentTCopula::new(1e8_f64.next_up()).is_err());
    }

    #[test]
    fn mixing_lower_tail_is_positive_and_inversion_failures_propagate() {
        let mut copula = StudentTCopula::new(2.00001).expect("valid df");
        for u in [1e-15, 1e-12, 1e-6, 0.5, 1.0 - 1e-12] {
            let mixing = copula.sample_mixing(u).expect("resolvable mixing tail");
            assert!(mixing.is_finite() && mixing > 0.0);
        }
        assert!(copula.sample_mixing(1e-15).expect("lower tail") < 1e-12);

        // Exercise the numerical-transform failure itself, separately from
        // uniform validation: this must not substitute the mean W=1.
        for unsupported in [f64::INFINITY, 1e8 + 1.0] {
            copula.degrees_of_freedom = unsupported;
            assert!(copula.sample_mixing(0.5).is_err());
        }
    }

    #[test]
    fn conditional_scale_matters_at_zero_correlation() {
        let model = StudentTCopula::new(5.0).unwrap();
        for w in [1e-18, 0.25, 1.0, 4.0] {
            let prob = model
                .spec()
                .prepare(0.0)
                .unwrap()
                .condition(&[0.3, w])
                .unwrap()
                .conditional_probability(-1.0)
                .unwrap();
            assert_eq!(prob, norm_cdf(-w.sqrt()).unwrap());
        }
    }

    #[test]
    fn test_student_t_creation() {
        let copula = StudentTCopula::new(5.0).expect("valid df");
        // [Z, W]: the quadrature engine must integrate over both the Gaussian
        // systematic factor and the shared mixing variable.
        assert_eq!(copula.num_factors(), 2);
        assert!((copula.degrees_of_freedom - 5.0).abs() < 1e-10);
        assert_eq!(copula.model_name(), "Student-t Copula");
    }

    #[test]
    fn test_student_t_invalid_df() {
        assert!(StudentTCopula::new(2.0).is_err());
        assert!(StudentTCopula::new(f64::NAN).is_err());
        assert!(StudentTCopula::new(f64::INFINITY).is_err());
    }

    #[test]
    fn test_tail_dependence_positive() {
        let copula = StudentTCopula::new(5.0).expect("valid df");
        let lambda = copula.tail_dependence(0.5).unwrap();

        assert!(lambda > 0.0, "Tail dependence should be positive");
        assert!(lambda < 1.0, "Tail dependence should be < 1");
    }

    #[test]
    fn test_tail_dependence_increases_with_correlation() {
        let copula = StudentTCopula::new(5.0).expect("valid df");

        let lambda_low = copula.tail_dependence(0.2).unwrap();
        let lambda_mid = copula.tail_dependence(0.5).unwrap();
        let lambda_high = copula.tail_dependence(0.8).unwrap();

        assert!(
            lambda_mid > lambda_low,
            "Tail dependence should increase with correlation"
        );
        assert!(
            lambda_high > lambda_mid,
            "Tail dependence should increase with correlation"
        );
    }

    #[test]
    fn test_tail_dependence_decreases_with_df() {
        let copula_low_df = StudentTCopula::new(4.0).expect("valid df");
        let copula_high_df = StudentTCopula::new(20.0).expect("valid df");

        let lambda_low_df = copula_low_df.tail_dependence(0.5).unwrap();
        let lambda_high_df = copula_high_df.tail_dependence(0.5).unwrap();

        assert!(
            lambda_low_df > lambda_high_df,
            "Lower df should give higher tail dependence"
        );
    }

    #[test]
    fn test_converges_to_gaussian_for_high_df() {
        let copula_high_df = StudentTCopula::new(100.0).expect("valid df");
        let lambda = copula_high_df.tail_dependence(0.5).unwrap();

        assert!(
            lambda < 0.05,
            "High df should give near-zero tail dependence"
        );
    }

    #[test]
    fn test_integration_recovers_unconditional() {
        // Critical self-consistency test: E[P(default|M)] must equal PD
        for &df in &[4.0, 5.0, 10.0, 30.0] {
            let copula = StudentTCopula::new(df).expect("valid df");
            let pd = 0.05;
            let correlation = 0.30;

            let integrated_prob = oracle::student_t(copula.degrees_of_freedom, &|z| {
                Ok(copula.conditional_default_prob(pd, z, correlation).unwrap())
            })
            .unwrap();

            assert!(
                (integrated_prob - pd).abs() < 0.005,
                "df={}: Integrated probability {} should equal unconditional {} (error={})",
                df,
                integrated_prob,
                pd,
                (integrated_prob - pd).abs()
            );
        }
    }

    #[test]
    fn test_integration_recovers_unconditional_various_pd() {
        let copula = StudentTCopula::new(5.0).expect("valid df");

        for &pd in &[0.01, 0.05, 0.10, 0.20] {
            let correlation = 0.30;

            let integrated_prob = oracle::student_t(copula.degrees_of_freedom, &|z| {
                Ok(copula.conditional_default_prob(pd, z, correlation).unwrap())
            })
            .unwrap();

            assert!(
                (integrated_prob - pd).abs() < 0.005,
                "pd={}: Integrated probability {} (error={})",
                pd,
                integrated_prob,
                (integrated_prob - pd).abs()
            );
        }
    }

    #[test]
    fn test_tail_dependence_golden_values() {
        let test_cases = [(4.0, 0.5), (5.0, 0.5), (10.0, 0.5)];

        for (df, rho) in test_cases {
            let copula = StudentTCopula::new(df).expect("valid df");
            let lambda = copula.tail_dependence(rho).unwrap();

            assert!(
                (0.0..=1.0).contains(&lambda),
                "Tail dependence for df={}, ρ={}: got {}, expected in [0,1]",
                df,
                rho,
                lambda
            );

            assert!(
                lambda < 0.5,
                "Tail dependence {} seems too high for df={}, ρ={}",
                lambda,
                df,
                rho
            );
        }

        let copula_4 = StudentTCopula::new(4.0).expect("valid df");
        let copula_10 = StudentTCopula::new(10.0).expect("valid df");
        assert!(
            copula_4.tail_dependence(0.5).unwrap() > copula_10.tail_dependence(0.5).unwrap(),
            "Lower df should give higher tail dependence"
        );
    }

    #[test]
    fn test_student_t_cdf_accuracy() {
        let cdf = student_t_cdf(-2.0, 5.0).expect("valid Student-t inputs");
        assert!(
            (cdf - 0.051).abs() < 0.002,
            "CDF(-2.0, df=5) = {}, expected ~0.051",
            cdf
        );

        let cdf_10 = student_t_cdf(-1.812, 10.0).expect("valid Student-t inputs");
        assert!(
            (cdf_10 - 0.05).abs() < 0.005,
            "CDF(-1.812, df=10) = {}, expected ~0.05",
            cdf_10
        );
    }

    #[test]
    fn test_student_t_inv_cdf_roundtrip() {
        let test_dfs = [3.0, 5.0, 10.0, 30.0];
        let test_probs = [0.05, 0.1, 0.25, 0.5, 0.75, 0.9, 0.95];

        for &df in &test_dfs {
            for &p in &test_probs {
                let x = student_t_inv_cdf(p, df).expect("valid Student-t inputs");
                let p_back = student_t_cdf(x, df).expect("valid Student-t inputs");
                assert!(
                    (p - p_back).abs() < 1e-6,
                    "Round-trip failed for df={}, p={}: got x={}, p_back={}",
                    df,
                    p,
                    x,
                    p_back
                );
            }
        }
    }

    #[test]
    fn test_gamma_quadrature_properties() {
        for df in [2.01, 4.0, 5.0, 10.0, 20.0, 200.0, 500.0, 1000.0, 1e8] {
            let copula = StudentTCopula::new(df).expect("valid df");
            let points = StudentTCopula::mixing_quadrature(copula.degrees_of_freedom, 20)
                .expect("checked scale rule");

            for &(x, w) in &points {
                assert!(x > 0.0, "Quadrature node must be positive, got {}", x);
                assert!(
                    w >= 0.0,
                    "Quadrature weight must be non-negative, got {}",
                    w
                );
            }

            let weight_sum: f64 = points.iter().map(|&(_, w)| w).sum();
            assert!(
                (weight_sum - 1.0).abs() < 1e-12,
                "Gamma({}/2) weights sum to {}, expected ~1.0",
                df,
                weight_sum
            );

            assert!(
                points.len() >= 3,
                "Expected at least 3 quadrature points, got {}",
                points.len()
            );

            let mean: f64 = points.iter().map(|&(w, weight)| w * weight).sum();
            let second_moment: f64 = points.iter().map(|&(w, weight)| w * w * weight).sum();
            assert!((mean - 1.0).abs() < 1e-12, "df={df}: E[W]={mean}");
            assert!(
                (second_moment - (1.0 + 2.0 / df)).abs() < 1e-12,
                "df={df}: E[W²]={second_moment}"
            );
        }
    }

    #[test]
    fn high_df_quadrature_converges_to_gaussian_default_and_joint_probabilities() {
        use crate::correlation::GaussianCopula;

        let gaussian = GaussianCopula::new();
        let rho = 0.30;
        let pd = 0.05;
        let gaussian_joint = oracle::normals(1, 20, &|factors| {
            Ok(gaussian
                .conditional_default_prob(pd, factors, rho)
                .unwrap()
                .powi(2))
        })
        .unwrap();
        for df in [200.0, 500.0, 1000.0, 10_000.0] {
            let copula = StudentTCopula::new(df).expect("valid df");
            let marginal = oracle::student_t(df, &|factors| {
                Ok(copula.conditional_default_prob(pd, factors, rho).unwrap())
            })
            .unwrap();
            let joint = oracle::student_t(df, &|factors| {
                Ok(copula
                    .conditional_default_prob(pd, factors, rho)
                    .unwrap()
                    .powi(2))
            })
            .unwrap();
            assert!((marginal - pd).abs() < 1e-6, "df={df}: PD={marginal}");
            assert!(
                (joint - gaussian_joint).abs() < 5e-4,
                "df={df}: joint={joint}, Gaussian={gaussian_joint}"
            );
            let pair = oracle::student_t_pair(df, 20, &|factors| Ok((1.0, factors[1])))
                .expect("finite Gamma moments");
            assert!((pair.0 - 1.0).abs() < 1e-12);
            assert!((pair.1 - 1.0).abs() < 1e-12);
        }
    }

    /// Compare joint probability from two-coordinate quadrature with simulated paired events.
    #[test]
    #[ignore = "slow: covered by mise run rust-test --slow"]
    fn quadrature_matches_per_name_mc_joint_default_prob() {
        use crate::monte_carlo::rng::philox::PhiloxRng;
        use crate::monte_carlo::traits::RandomStream;

        let nu = 5.0;
        let copula = StudentTCopula::new(nu).expect("valid df");
        let pd = 0.05;
        let threshold = student_t_inv_cdf(pd, nu).expect("valid Student-t inputs");
        let rho = 0.30;

        let quad_joint = oracle::student_t(nu, &|factors| {
            let p = copula.conditional_default_prob(pd, factors, rho).unwrap();
            Ok(p * p)
        })
        .unwrap();

        let mut rng = PhiloxRng::new(31337);
        let trials = 2_000_000usize;
        let mut joint = 0usize;
        for _ in 0..trials {
            let w = copula
                .sample_mixing(rng.next_u01())
                .expect("valid mixing draw");
            let z = rng.next_std_normal().expect("normal draw");
            let law = copula
                .spec()
                .prepare(rho)
                .unwrap()
                .condition(&[z, w])
                .unwrap();
            let a1 = law
                .event(threshold, rng.next_std_normal().unwrap())
                .unwrap();
            let a2 = law
                .event(threshold, rng.next_std_normal().unwrap())
                .unwrap();
            if a1 && a2 {
                joint += 1;
            }
        }
        let mc_joint = joint as f64 / trials as f64;

        // p_joint ≈ 0.008; 3σ MC error at n=2e6 ≈ 1.9e-4.
        assert!(
            (quad_joint - mc_joint).abs() < 3e-4,
            "shared-W t-copula joint default prob: quadrature {quad_joint} must \
             match per-name MC {mc_joint} — a mismatch means the quadrature \
             engine prices a different model than the MC engine samples"
        );
    }

    #[test]
    fn test_latent_variable_marginal_recovers_pd() {
        // The per-name Student-t latent Aᵢ = (√ρ·Z + √(1−ρ)·εᵢ)/√W with
        // W = χ²(ν)/ν must be marginally t(ν): the fraction of draws below
        // t_ν⁻¹(PD) must equal PD. Each period draws one shared mixing W and
        // per-name idiosyncratic εᵢ.
        use crate::monte_carlo::rng::philox::PhiloxRng;
        use crate::monte_carlo::traits::RandomStream;

        let nu = 6.0;
        let copula = StudentTCopula::new(nu).expect("valid df");
        let pd = 0.05;
        let threshold = student_t_inv_cdf(pd, nu).expect("valid Student-t inputs");
        let rho = 0.30;

        let mut rng = PhiloxRng::new(11);
        // Outer loop = periods (one shared W each); inner = names.
        let periods = 8_000usize;
        let names = 64usize;
        let mut defaults = 0usize;
        for _ in 0..periods {
            let w = copula
                .sample_mixing(rng.next_u01())
                .expect("valid mixing draw");
            let z = rng.next_std_normal().expect("normal draw");
            for _ in 0..names {
                let eps = rng.next_std_normal().expect("normal draw");
                if copula
                    .spec()
                    .prepare(rho)
                    .unwrap()
                    .condition(&[z, w])
                    .unwrap()
                    .event(threshold, eps)
                    .unwrap()
                {
                    defaults += 1;
                }
            }
        }
        let realized = defaults as f64 / (periods * names) as f64;
        // Heavier-tailed and correlated draws → wider MC error; 0.004 covers
        // the ~512k correlated sample at p=0.05.
        assert!(
            (realized - pd).abs() < 0.004,
            "Student-t latent marginal {realized} should recover PD {pd}"
        );
    }

    #[test]
    fn test_high_df_converges_to_gaussian() {
        let df = 50.0;
        let copula = StudentTCopula::new(df).expect("valid df");
        let pd = 0.05;
        let correlation = 0.30;

        let t_prob = copula
            .conditional_default_prob(pd, &[0.0, 1.0], correlation)
            .unwrap();

        let gauss_threshold = standard_normal_inv_cdf(pd).expect("valid probability");
        let sqrt_rho = correlation.sqrt();
        let sqrt_1mr = (1.0 - correlation).sqrt();
        let gauss_prob = norm_cdf((gauss_threshold - sqrt_rho * 0.0) / sqrt_1mr)
            .expect("valid Gaussian variate");

        assert!(
            (t_prob - gauss_prob).abs() < 0.02,
            "High-df t ({}) should be close to Gaussian ({})",
            t_prob,
            gauss_prob
        );
    }

    /// Compare default and high-order Gamma integration in a heavy-tail case.
    #[test]
    fn gamma_quadrature_bias_within_5bp_at_nu_4() {
        let nu = 4.0;
        let pd = 0.05; // senior-tranche regime: 5% unconditional PD
        let correlation = 0.30;

        let copula = StudentTCopula::new(nu).expect("valid df");
        // Default order (20 generalized Laguerre nodes) against the 64-node
        // reference rule (MAX_LAGUERRE_ORDER).
        let integrate = |mixing_order: u8| {
            oracle::student_t_pair(nu, mixing_order, &|z| {
                Ok((
                    copula.conditional_default_prob(pd, z, correlation).unwrap(),
                    0.0,
                ))
            })
            .unwrap()
            .0
        };

        let result_default = integrate(20);
        let result_ref = integrate(64);

        assert!(
            (result_ref - pd).abs() < 0.005,
            "64-node reference: integrated PD {result_ref:.6} should equal {pd} (bias={:.6})",
            (result_ref - pd).abs()
        );
        assert!(
            (result_default - pd).abs() < 0.005,
            "default-order: integrated PD {result_default:.6} should equal {pd} (bias={:.6})",
            (result_default - pd).abs()
        );

        let bias = (result_default - result_ref).abs();
        assert!(
            bias < 0.0005,
            "ν={nu}: gamma-quadrature bias between 20-node and 64-node rules = {bias:.6} ({:.2} bp); \
             expected < 5 bp",
            bias * 10_000.0
        );
    }
}
