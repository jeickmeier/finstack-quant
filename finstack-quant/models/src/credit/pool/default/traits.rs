//! Stochastic default trait definition.
//!
//! The [`StochasticDefault`] trait provides a common interface for all
//! default models that incorporate systematic risk factors and correlation.

use super::super::{MonthlyControls, MonthlyEstimate};

/// Stochastic default model interface.
///
/// Implementations provide conditional default rates given:
/// - Loan seasoning (months since origination)
/// - Systematic factor realizations
///
/// # Mathematical Framework
///
/// General form:
/// ```text
/// MDR(t, Z) = f(base_mdr, Z)
/// ```
///
/// where Z is the systematic factor realization(s).
///
/// For a positive credit loading, low systematic factors increase defaults.
/// Signed log loadings can explicitly reverse that direction.
pub trait StochasticDefault: Send + Sync + std::fmt::Debug {
    /// Conditional MDR (monthly default rate) given factor realizations.
    ///
    /// # Arguments
    ///
    /// * `seasoning` - Months since origination. Curves indexed by loan age
    ///   start at month one.
    /// * `factors` - Common period shocks with credit risk first. Copula models
    ///   require exactly `[Z]` for Gaussian, `[Z,W]` for Student-t (positive
    ///   shared scale), or `[Z,η]` for a random factor loading shock.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the underlying curve cannot supply a
    /// monthly default probability at this seasoning.
    fn conditional_mdr(&self, seasoning: u32, factors: &[f64]) -> finstack_quant_core::Result<f64>;

    /// Convert a deterministic original-balance target into a rate on eligible survivors.
    ///
    /// # Arguments
    ///
    /// * `seasoning` - Positive, one-based applied model month.
    /// * `available_fraction` - Actual eligible exposure divided by original exposure.
    ///   The nonnegative fraction can exceed one after replenishment.
    fn target_mdr(
        &self,
        seasoning: u32,
        available_fraction: f64,
    ) -> finstack_quant_core::Result<f64> {
        let _ = (seasoning, available_fraction);
        Err(finstack_quant_core::Error::Validation(
            "an original-balance target requires a deterministic target curve".into(),
        ))
    }

    /// Expected unconditional monthly default probability.
    ///
    /// # Arguments
    ///
    /// * `seasoning` - Loan age in months used to select the base default rate.
    ///
    /// * `controls` - Required for stochastic intensity integration. Closed-form laws need none.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid base rate or Gaussian variate.
    fn expected_mdr(
        &self,
        seasoning: u32,
        controls: Option<MonthlyControls>,
    ) -> finstack_quant_core::Result<MonthlyEstimate>;
}

pub(super) fn factor(factors: &[f64]) -> finstack_quant_core::Result<f64> {
    match factors {
        [z] if z.is_finite() => Ok(*z),
        _ => Err(finstack_quant_core::Error::Validation(
            "expected exactly one finite credit factor".into(),
        )),
    }
}

impl StochasticDefault for finstack_quant_cashflows::builder::DefaultModelSpec {
    fn conditional_mdr(&self, seasoning: u32, factors: &[f64]) -> finstack_quant_core::Result<f64> {
        if !factors.is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "a deterministic curve takes no factor".into(),
            ));
        }
        self.mdr(seasoning, None)
    }

    fn target_mdr(
        &self,
        seasoning: u32,
        available_fraction: f64,
    ) -> finstack_quant_core::Result<f64> {
        self.mdr(seasoning, Some(available_fraction))
    }

    fn expected_mdr(
        &self,
        seasoning: u32,
        _controls: Option<MonthlyControls>,
    ) -> finstack_quant_core::Result<MonthlyEstimate> {
        self.mdr(seasoning, None).map(MonthlyEstimate::exact)
    }
}
