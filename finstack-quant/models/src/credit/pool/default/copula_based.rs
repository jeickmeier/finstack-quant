//! Copula-based default model.
//!
//! Implements default correlation using the Li (2000) copula framework,
//! leveraging the shared copula infrastructure.
//!
//! # Mathematical Model
//!
//! For each obligor i:
//! ```text
//! Aᵢ = √ρ · Z + √(1-ρ) · εᵢ
//! Default: Aᵢ ≤ Φ⁻¹(PD)
//! ```
//!
//! The conditional default probability given Z:
//! ```text
//! P(default | Z) = Φ((Φ⁻¹(PD) - √ρ · Z) / √(1-ρ))
//! ```
//!
//! # References
//!
//! - Li, D. X. (2000). "On Default Correlation: A Copula Function Approach." `docs/REFERENCES.md#li-2000-gaussian-copula`

use super::traits::StochasticDefault;
use crate::correlation::{CopulaSpec, PreparedCopula, PreparedMarginal};
use finstack_quant_cashflows::builder::annual_to_monthly;

/// Copula-based stochastic default model.
///
/// Uses the shared copula infrastructure for default correlation modeling.
///
/// Dispatches threshold computation based on copula type:
/// - Gaussian/RFL: Φ⁻¹(PD)
/// - Student-t: t_ν⁻¹(PD)
#[derive(Debug)]
pub(crate) struct CopulaBasedDefault {
    correlation: f64,
    marginal: PreparedMarginal,
    copula: PreparedCopula,
}

impl CopulaBasedDefault {
    /// Create a copula-based default model.
    ///
    /// # Arguments
    /// * `base_cdr` - Base annual CDR (unconditional)
    /// * `copula_spec` - Copula model specification
    /// * `correlation` - Asset correlation
    ///
    /// # Errors
    ///
    /// Returns an error if the copula spec is invalid.
    pub(crate) fn new(
        base_cdr: f64,
        copula_spec: CopulaSpec,
        correlation: f64,
    ) -> finstack_quant_core::Result<Self> {
        if copula_spec.is_two_factor_gaussian() {
            return Err(finstack_quant_core::Error::Validation(
                "pool defaults require a single systematic factor".into(),
            ));
        }
        Ok(Self {
            correlation,
            copula: copula_spec.prepare(correlation)?,
            marginal: copula_spec.prepare_marginal(annual_to_monthly(base_cdr)?)?,
        })
    }
}

impl StochasticDefault for CopulaBasedDefault {
    fn conditional_mdr(
        &self,
        _seasoning: u32,
        factors: &[f64],
    ) -> finstack_quant_core::Result<f64> {
        self.copula.condition(factors)?.probability(self.marginal)
    }

    fn correlation(&self) -> f64 {
        self.correlation
    }

    fn expected_mdr(&self, _seasoning: u32) -> finstack_quant_core::Result<f64> {
        Ok(self.marginal.get_probability())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copula_endpoints_survive_extreme_shocks() {
        for pd in [0.0, 1.0] {
            let model = CopulaBasedDefault::new(pd, CopulaSpec::Gaussian, 0.99).unwrap();
            for z in [-8.0, 8.0] {
                assert_eq!(model.conditional_mdr(12, &[z]).unwrap(), pd);
            }
        }
        assert!(CopulaBasedDefault::new(-0.1, CopulaSpec::Gaussian, 0.3).is_err());
        assert!(CopulaBasedDefault::new(0.1, CopulaSpec::Gaussian, 1.1).is_err());
    }

    #[test]
    fn monthly_model_reuses_its_law_but_checks_every_factor_realization() {
        for spec in [
            CopulaSpec::student_t(5.0).unwrap(),
            CopulaSpec::random_factor_loading(0.2).unwrap(),
        ] {
            let model = CopulaBasedDefault::new(0.08, spec.clone(), 0.4).unwrap();
            let scalar = spec.build().unwrap();
            let pd = annual_to_monthly(0.08).unwrap();
            for factors in [[-1.0, 0.3], [0.4, 1.2], [-1.0, 0.3]] {
                assert_eq!(
                    model.conditional_mdr(6, &factors).unwrap(),
                    scalar.conditional_default_prob(pd, &factors, 0.4).unwrap()
                );
            }
            assert!(model.conditional_mdr(6, &[1.0]).is_err());
            assert!(model.conditional_mdr(6, &[1.0, f64::NAN]).is_err());
        }
    }

    #[test]
    fn test_copula_based_creation() {
        let model = CopulaBasedDefault::new(0.02, CopulaSpec::Gaussian, 0.20)
            .expect("valid Gaussian copula");

        assert_eq!(
            model.expected_mdr(12).unwrap(),
            annual_to_monthly(0.02).unwrap()
        );
        assert!((model.correlation() - 0.20).abs() < 1e-10);
    }

    #[test]
    fn test_conditional_mdr_at_zero_factor() {
        let model = CopulaBasedDefault::new(0.02, CopulaSpec::Gaussian, 0.20)
            .expect("valid Gaussian copula");
        let mdr = model.conditional_mdr(12, &[0.0]).unwrap();
        let expected = model.expected_mdr(12).unwrap();

        // At Z=0 with correlation, conditional differs from unconditional
        // The relationship depends on how correlation affects the copula formula
        assert!(mdr > 0.0 && mdr < 1.0, "MDR {} should be in (0, 1)", mdr);
        // Both should be small values (around 0.17% monthly for 2% annual)
        assert!(
            expected > 0.0 && expected < 0.01,
            "Expected MDR {} should be small",
            expected
        );
    }

    #[test]
    fn test_negative_factor_increases_mdr() {
        let model = CopulaBasedDefault::new(0.02, CopulaSpec::Gaussian, 0.30)
            .expect("valid Gaussian copula");
        let mdr_neg = model.conditional_mdr(12, &[-2.0]).unwrap();
        let mdr_zero = model.conditional_mdr(12, &[0.0]).unwrap();
        let mdr_pos = model.conditional_mdr(12, &[2.0]).unwrap();

        // Negative factor (stress) should increase defaults
        assert!(mdr_neg > mdr_zero, "Negative factor should increase MDR");
        assert!(mdr_pos < mdr_zero, "Positive factor should decrease MDR");
    }
}
