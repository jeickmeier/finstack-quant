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
        // Diagonalize the centered mixing variable W - 1. As nu grows,
        // the spread of the nodes shrinks like 1/sqrt(nu). Rounding the
        // diagonal near one before diagonalization then contaminates the
        // eigenvectors and hence the weights. A scalar shift preserves
        // the eigenvectors exactly and is restored only for the nodes.
        let mut jacobi = DMatrix::<f64>::zeros(effective_n, effective_n);
        for k in 0..effective_n {
            let k_float = k as f64;
            jacobi[(k, k)] = 2.0 * k_float / shape;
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
                (
                    1.0 + eigen.eigenvalues[index],
                    first_component * first_component,
                )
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
    use super::*;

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
        // Evaluate the complete standard Gaussian law in 50-digit
        // decimal arithmetic, including 1/sqrt(2), before rounding once.
        // The half-erfc argument alone loses precision. Keep parity with
        // the Gaussian API at the corresponding fixed normal coordinates.
        for (w, z, expected) in [
            (1e-18, -1e-9, 0.49999999960105773),
            (0.25, -0.5, 0.3085375387259869),
            (1.0, -1.0, 0.15865525393145705),
            (4.0, -2.0, 0.02275013194817921),
        ] {
            let prob = model
                .spec()
                .prepare(0.0)
                .unwrap()
                .condition(&[0.3, w])
                .unwrap()
                .conditional_probability(-1.0)
                .unwrap();
            assert_eq!(
                prob,
                finstack_quant_core::math::special_functions::norm_cdf(z).unwrap()
            );
            // One binary64 step allows final libm rounding.
            assert!(prob.to_bits().abs_diff(f64::to_bits(expected)) <= 1);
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
    fn test_tail_dependence_increases_with_correlation() {
        let copula = StudentTCopula::new(5.0).expect("valid df");

        let lambda_low = copula.tail_dependence(0.2).unwrap();
        let lambda_mid = copula.tail_dependence(0.5).unwrap();
        let lambda_high = copula.tail_dependence(0.8).unwrap();

        assert!(lambda_mid > 0.0, "Tail dependence should be positive");
        assert!(lambda_mid < 1.0, "Tail dependence should be < 1");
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
    fn conditional_default_probabilities_match_student_t_reference() {
        // Independent 96-point angular integration of the t density and
        // bisection for each quantile, followed by NormalDist at each node.
        // Allow inversion and high-df asymptotic approximation error.
        for (df, pd, threshold, expected) in [
            (
                4.0,
                0.05,
                -2.131846786326647,
                [
                    0.3851273977220272,
                    0.005416436158086561,
                    1.0307091035674792e-05,
                ],
            ),
            (
                5.0,
                0.05,
                -2.01504837333302,
                [
                    0.41206305120873127,
                    0.008010353692515487,
                    2.446216051115684e-05,
                ],
            ),
            (
                10.0,
                0.05,
                -1.8124611228116696,
                [
                    0.4597068872521891,
                    0.015143929162119034,
                    0.00010029505991693697,
                ],
            ),
            (
                30.0,
                0.05,
                -1.6972608865939418,
                [
                    0.48710568722225406,
                    0.021248771535690943,
                    0.00021290482834813458,
                ],
            ),
            (
                50.0,
                0.05,
                -1.6759050251630736,
                [
                    0.49219546734195874,
                    0.022583834290613853,
                    0.00024382486907717515,
                ],
            ),
            (
                200.0,
                0.05,
                -1.6525081009108504,
                [
                    0.4977731262789052,
                    0.02412698450925084,
                    0.0002824793081788614,
                ],
            ),
            (
                500.0,
                0.05,
                -1.6479068539294848,
                [
                    0.49887011614457494,
                    0.024440658207463647,
                    0.0002907231653745738,
                ],
            ),
            (
                1000.0,
                0.05,
                -1.6463788172854388,
                [
                    0.49923441984180794,
                    0.02454558095547019,
                    0.00029351005884729095,
                ],
            ),
            (
                10000.0,
                0.05,
                -1.6450060180692172,
                [
                    0.4995617134818344,
                    0.02464016642776104,
                    0.00029603501316482697,
                ],
            ),
            (
                5.0,
                0.01,
                -3.3649299989071952,
                [
                    0.15175163356423674,
                    2.8870113611667667e-05,
                    1.130892786280919e-10,
                ],
            ),
            (
                5.0,
                0.1,
                -1.4758840488244793,
                [
                    0.5398163599548227,
                    0.038864403719913704,
                    0.0008181619366885216,
                ],
            ),
            (
                5.0,
                0.2,
                -0.9195437802408255,
                [
                    0.6672920770381884,
                    0.13586985014196495,
                    0.013588490860371335,
                ],
            ),
        ] {
            let copula = StudentTCopula::new(df).unwrap();
            assert!((copula.spec().default_threshold(pd).unwrap() - threshold).abs() < 1e-9);
            for (factors, target) in [[-1.5, 0.25], [0.0, 1.0], [1.0, 2.0]].iter().zip(expected) {
                let actual = copula.conditional_default_prob(pd, factors, 0.30).unwrap();
                assert!(
                    (actual - target).abs() < 1e-10,
                    "df={df}, pd={pd}: got {actual}, expected {target}"
                );
            }
        }
    }

    #[test]
    fn conditional_default_curve_holds_the_other_factors_fixed() {
        // Same independent reference as above: df 5, PD 5%, rho 0.30 at
        // (Z, W) = (0, 1) gives 0.008010353692515487.
        let copula = StudentTCopula::new(5.0).unwrap();
        let curve = copula
            .conditional_default_curve(0.05, &[0.0, 0.0], &[1.0], 0.30)
            .unwrap();
        assert_eq!(curve.len(), 2);
        for value in curve {
            assert!((value - 0.008010353692515487).abs() < 1e-10, "{value}");
        }
        assert!(
            copula
                .conditional_default_curve(0.05, &[0.0], &[], 0.30)
                .is_err()
        );
    }

    #[test]
    fn test_tail_dependence_golden_values() {
        let test_cases = [
            (4.0, 0.5, 0.25316999510032223),
            (5.0, 0.5, 0.20703125),
            (10.0, 0.5, 0.08186423116569319),
        ];
        for (df, rho, expected) in test_cases {
            let copula = StudentTCopula::new(df).expect("valid df");
            let lambda = copula.tail_dependence(rho).unwrap();
            assert!((lambda - expected).abs() < 1e-12);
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
        let test_probs = [0.05, 0.1, 0.25, 0.5, 0.75, 0.9, 0.95];
        for (df, reference) in [
            (
                3.0,
                [
                    -2.353363434801821,
                    -1.6377443536962097,
                    -0.764892328404345,
                    0.0,
                    0.764892328404345,
                    1.6377443536962097,
                    2.3533634348018184,
                ],
            ),
            (
                5.0,
                [
                    -2.01504837333302,
                    -1.4758840488244793,
                    -0.7266868438004224,
                    0.0,
                    0.7266868438004221,
                    1.4758840488244793,
                    2.015048373333019,
                ],
            ),
            (
                10.0,
                [
                    -1.8124611228116696,
                    -1.372183641110333,
                    -0.6998120613124308,
                    0.0,
                    0.6998120613124303,
                    1.372183641110333,
                    1.8124611228116687,
                ],
            ),
            (
                30.0,
                [
                    -1.6972608865939418,
                    -1.3104150253913875,
                    -0.6827556933212899,
                    0.0,
                    0.6827556933212897,
                    1.3104150253913875,
                    1.6972608865939414,
                ],
            ),
        ] {
            for (p, target) in test_probs.into_iter().zip(reference) {
                let x = student_t_inv_cdf(p, df).expect("valid Student-t inputs");
                assert!((x - target).abs() < 1e-10);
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
    fn gamma_quadrature_matches_independent_nodes_and_weights() {
        // Decimal (50-digit) Laguerre recurrence. Newton-polished roots
        // and reciprocal Christoffel weights. Keep both the production
        // order and the 64-point heavy-tail check. The allowance covers
        // binary64 eigensolver error including tightly clustered roots.
        #[derive(serde::Deserialize)]
        struct Rule {
            df: f64,
            order: u8,
            points: Vec<[f64; 2]>,
        }
        let cases: Vec<Rule> = serde_json::from_str(include_str!(
            "../../../tests/fixtures/credit_student_t_mixing.json"
        ))
        .unwrap();
        assert_eq!(cases.len(), 12);
        for case in cases {
            let points = StudentTCopula::mixing_quadrature(case.df, case.order).unwrap();
            assert_eq!(points.len(), usize::from(case.order));
            assert_eq!(points.len(), case.points.len());
            for ((x, w), [node, weight]) in points.into_iter().zip(case.points) {
                assert!(x > 0.0 && w > 0.0);
                assert!(
                    (x - node).abs() < 1e-12,
                    "df={} node {x} vs {node}",
                    case.df
                );
                assert!(
                    (w - weight).abs() < 1e-12,
                    "df={} weight {w} vs {weight}",
                    case.df
                );
            }
        }
    }

    #[test]
    fn portfolio_marginal_and_joint_defaults_match_independent_student_t_paths() {
        use crate::correlation::{CreditExposure, PortfolioLossConfig, simulate_portfolio_loss};
        let pair = ["A", "B"].map(|id| CreditExposure {
            id: id.into(),
            notional: 0.5,
            default_probability: 0.05,
            lgd: 1.0,
            factor_loadings: vec![0.5477225575051661],
        });
        let oversized = PortfolioLossConfig {
            num_paths: 2_000_000,
            seed: 31337,
            confidence: 0.99,
            copula: StudentTCopula::new(5.0).unwrap().spec(),
            recovery_factor_index: None,
        };
        let err = simulate_portfolio_loss(&pair, &oversized, None).expect_err("path budget");
        assert!(
            err.to_string()
                .contains("num_paths must not exceed 1000000")
        );
        // Two independent one-million-path samples exercise the full budget.
        // Independent Random123 Philox4x32-10 paths. Integrating the chi
        // density at the event boundary avoids a simulated inverse CDF.
        // Equal 0.5 exposures leave the senior half exposed to joint default
        // alone. The final column is the population joint PD from the
        // bivariate t angular integral at rho=0.30.
        for (df, seed, num_paths, mean, joint, population, tol) in [
            (
                5.0,
                31337,
                1_000_000,
                0.0503135,
                0.011048,
                0.01097533323904402,
                3e-4,
            ),
            (
                5.0,
                31338,
                1_000_000,
                0.0503015,
                0.011007,
                0.01097533323904402,
                3e-4,
            ),
            (
                4.0,
                31337,
                262144,
                0.05048942565917969,
                0.012256622314453125,
                0.01186719748158415,
                5e-4,
            ),
            (
                10.0,
                31337,
                262144,
                0.05048179626464844,
                0.009334564208984375,
                0.009094042527427076,
                5e-4,
            ),
            (
                30.0,
                31337,
                262144,
                0.05033683776855469,
                0.0079193115234375,
                0.007791576125965511,
                5e-4,
            ),
            (
                200.0,
                31337,
                262144,
                0.05045318603515625,
                0.00733184814453125,
                0.007233206083289378,
                5e-4,
            ),
            (
                500.0,
                31337,
                262144,
                0.050495147705078125,
                0.007350921630859375,
                0.007174058122957112,
                5e-4,
            ),
            (
                1000.0,
                31337,
                262144,
                0.050518035888671875,
                0.00730133056640625,
                0.007154343132772674,
                5e-4,
            ),
            (
                10000.0,
                31337,
                262144,
                0.0505523681640625,
                0.007320404052734375,
                0.007136600207536328,
                5e-4,
            ),
        ] {
            let cfg = PortfolioLossConfig {
                num_paths,
                seed,
                confidence: 0.99,
                copula: StudentTCopula::new(df).unwrap().spec(),
                recovery_factor_index: None,
            };
            let portfolio = simulate_portfolio_loss(&pair, &cfg, None).unwrap();
            assert_eq!(portfolio.losses.len(), num_paths);
            assert!(
                (portfolio.expected_loss - mean).abs() < 1e-14,
                "df={df} mean {}",
                portfolio.expected_loss
            );
            let tranche = portfolio.tranche_loss_statistics(50.0, 100.0, 1.0).unwrap();
            assert!((tranche.prob_full_writedown - joint).abs() < 1e-14);
            assert!((tranche.prob_full_writedown - population).abs() < tol);
        }
    }

    #[test]
    fn test_latent_variable_marginal_recovers_pd() {
        use crate::correlation::{CreditExposure, PortfolioLossConfig, simulate_portfolio_loss};
        let names: Vec<_> = (0..64)
            .map(|i| CreditExposure {
                id: i.to_string(),
                notional: 0.015625,
                default_probability: 0.05,
                lgd: 1.0,
                factor_loadings: vec![0.5477225575051661],
            })
            .collect();
        let cfg = PortfolioLossConfig {
            num_paths: 8000,
            seed: 11,
            confidence: 0.99,
            copula: StudentTCopula::new(6.0).unwrap().spec(),
            recovery_factor_index: None,
        };
        let result = simulate_portfolio_loss(&names, &cfg, None).unwrap();
        assert_eq!(result.losses.len(), 8000);
        assert!((result.expected_loss - 0.05).abs() < 0.004);
    }
}
