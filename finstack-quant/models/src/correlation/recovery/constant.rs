//! Constant recovery rate model.
//!
//! The simplest recovery model with a fixed rate regardless of market conditions.
//! This is the traditional assumption used in standard CDS and CDO pricing.
//!
//! # Typical Values
//!
//! - Senior unsecured debt: 40% (ISDA standard)
//! - Senior secured debt: 50-60%
//! - Subordinated debt: 20-30%
//! - High yield: 30-35%
//!
//! # References
//!
//! - Recovery-rate empirical context: `docs/REFERENCES.md#altman-et-al-2005-recovery`
//!

use super::{Result, validate_finite_recovery_input, validate_recovery_input};

/// Scale an exact zero or a representable LGD without losing a positive payment.
pub(in crate::correlation) fn fixed_loss_amount(
    notional: f64,
    lgd: f64,
) -> finstack_quant_core::Result<f64> {
    let amount = notional * lgd;
    if amount == 0.0 && notional > 0.0 && lgd > 0.0 {
        return Err(crate::invalid_input(
            "positive fixed loss cannot be represented",
        ));
    }
    Ok(amount)
}

/// Constant recovery rate model.
///
/// Recovery is fixed and does not vary with market conditions.
/// This is the baseline model compatible with standard Gaussian copula.
///
/// # References
///
/// - `docs/REFERENCES.md#altman-et-al-2005-recovery`
#[derive(Debug, Clone, Copy)]
pub struct ConstantRecovery {
    /// Fixed recovery rate ∈ [0, 1]
    rate: f64,
}

impl ConstantRecovery {
    /// Create a constant recovery model.
    ///
    /// # Arguments
    /// * `rate` - Recovery rate, finite and in [0, 1]
    ///
    /// # Returns
    ///
    /// A constant recovery model with the bounded recovery rate.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `rate` is non-finite or outside `[0, 1]`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use finstack_quant_models::correlation::ConstantRecovery;
    ///
    /// let model = ConstantRecovery::new(0.40).expect("valid model inputs");
    /// assert_eq!(model.expected_recovery(), 0.40);
    /// assert_eq!(model.conditional_recovery(-3.0).expect("finite factor"), 0.40);
    /// ```
    pub fn new(rate: f64) -> Result<Self> {
        validate_recovery_input("rate", rate, 0.0, 1.0)?;
        Ok(Self { rate })
    }

    /// Expected (unconditional) recovery rate in decimal form.
    pub fn expected_recovery(&self) -> f64 {
        self.rate
    }

    /// Recovery rate conditional on the systematic market factor.
    ///
    /// For constant models this always equals [`Self::expected_recovery`].
    ///
    /// # Arguments
    ///
    /// * `market_factor` - Finite latent-factor realization supplied by the caller.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `market_factor` is non-finite.
    pub fn conditional_recovery(&self, market_factor: f64) -> Result<f64> {
        validate_finite_recovery_input("market_factor", market_factor)?;
        Ok(self.rate)
    }

    /// Sample recovery for one obligor.
    ///
    /// # Arguments
    ///
    /// * `market_factor` - Finite systematic standard-normal realization.
    /// * `idiosyncratic_normal` - Finite independent obligor standard-normal
    ///   realization (ignored by constant recovery).
    ///
    /// # Errors
    ///
    /// Returns a validation error if either factor is non-finite.
    pub fn sample_recovery(&self, market_factor: f64, idiosyncratic_normal: f64) -> Result<f64> {
        validate_finite_recovery_input("market_factor", market_factor)?;
        validate_finite_recovery_input("idiosyncratic_normal", idiosyncratic_normal)?;
        Ok(self.rate)
    }

    /// Whether sampling needs an independent obligor recovery draw (`false` for constant models).
    pub fn has_idiosyncratic_dispersion(&self) -> bool {
        false
    }

    /// Unconditional loss given default (`1 - expected_recovery`).
    pub fn lgd(&self) -> f64 {
        1.0 - self.expected_recovery()
    }

    /// Conditional LGD given market factor.
    ///
    /// # Arguments
    ///
    /// * `market_factor` - Finite latent-factor realization supplied by the caller.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `market_factor` is non-finite.
    pub fn conditional_lgd(&self, market_factor: f64) -> Result<f64> {
        Ok(1.0 - self.conditional_recovery(market_factor)?)
    }

    /// Recovery-rate volatility scale (`0.0` for constant models).
    pub fn recovery_volatility(&self) -> f64 {
        0.0
    }

    /// Model name for diagnostics.
    pub fn model_name(&self) -> &'static str {
        "Constant Recovery"
    }

    /// Whether the recovery distribution is nonconstant (`false` for constant models).
    pub fn is_stochastic(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_constant_recovery_creation() {
        let model = ConstantRecovery::new(0.40).expect("valid model inputs");
        assert!((model.rate - 0.40).abs() < 1e-10);
        assert_eq!(model.model_name(), "Constant Recovery");
    }

    #[test]
    fn invalid_constant_recovery_is_rejected() {
        for rate in [-0.1, 1.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(ConstantRecovery::new(rate).is_err());
        }
    }

    #[test]
    fn test_conditional_equals_unconditional() {
        let model = ConstantRecovery::new(0.40).expect("valid model inputs");

        for z in [-3.0, -1.0, 0.0, 1.0, 3.0] {
            assert!(
                (model.conditional_recovery(z).expect("finite factor") - model.expected_recovery())
                    .abs()
                    < 1e-10
            );
        }
    }

    #[test]
    fn test_lgd_calculation() {
        let model = ConstantRecovery::new(0.40).expect("valid model inputs");
        assert!((model.lgd() - 0.60).abs() < 1e-10);
    }

    #[test]
    fn test_is_not_stochastic() {
        let model = ConstantRecovery::new(0.40).expect("valid model inputs");
        assert!(!model.is_stochastic());
        assert!((model.recovery_volatility()).abs() < 1e-10);
    }
}
