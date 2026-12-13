//! Stochastic default trait definition.
//!
//! The [`StochasticDefault`] trait provides a common interface for all
//! default models that incorporate systematic risk factors and correlation.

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
/// # Sign Convention
///
/// All implementations follow the canonical copula convention: a LOW
/// systematic factor realization (`Z < 0`) is the stress state, i.e.
/// `conditional_mdr` is non-increasing in `Z`. Recovery models share the
/// same factor, so a positive recovery `factor_correlation` makes
/// recoveries fall in stress — defaults and recoveries co-move negatively
/// in every engine.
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

    /// Asset correlation parameter.
    fn correlation(&self) -> f64;

    /// Expected unconditional monthly default probability.
    ///
    /// # Arguments
    ///
    /// * `seasoning` - Loan age in months used to select the base default rate.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid base rate or Gaussian variate.
    fn expected_mdr(&self, seasoning: u32) -> finstack_quant_core::Result<f64>;
}
