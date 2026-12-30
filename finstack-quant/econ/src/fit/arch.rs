//! Engle's ARCH LM auxiliary regression uses the lag-complete suffix.
//! Rescaling before squaring protects the regression without changing its
//! R². Only the multiplier accounts for fitted first-stage parameters.

use crate::{check_workspace, scale::scaled_levels};
use finstack_quant_core::{
    Error, Result,
    math::{special_functions::chi_squared_survival, stats::LeastSquares},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Lags and first-stage parameter adjustment for the ARCH score test.
///
/// After dropping the first `lags` observations, the row count must exceed
/// both `lags + 1` and `fit_df`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArchLmSpec {
    /// Number of consecutive squared residual lags, at least one.
    pub lags: usize,
    /// Parameters fitted in the model that generated the residuals. Defaults to zero.
    #[serde(default)]
    pub fit_df: usize,
}

/// Engle's test of no conditional heteroskedasticity through the specified lag.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArchLmTest {
    /// Auxiliary regression rows after removing the lagged prefix.
    pub n_obs: usize,
    /// Lag count and chi-squared reference degrees of freedom.
    pub lags: usize,
    /// First-stage parameter count subtracted from the LM multiplier.
    pub fit_df: usize,
    /// Fraction of variation in squared residuals explained by their lags.
    pub r_squared: f64,
    /// Auxiliary R² times the adjusted observation count.
    pub statistic: f64,
    /// Upper-tail chi-squared probability under no ARCH effects.
    pub p_value: f64,
}

/// Test for autoregressive conditional heteroskedasticity in residuals.
///
/// Fit squared residuals on a constant and their own lags. The LM multiplier
/// uses the [statsmodels adjustment](https://www.statsmodels.org/stable/generated/statsmodels.stats.diagnostic.het_arch.html).
///
/// # Arguments
///
/// * `residuals` - Finite innovations from a fitted mean model, one per consecutive
///   period in chronological order and common units. Use standardized
///   residuals to test for remaining ARCH after a volatility fit. Squared
///   innovations must vary over the regression sample.
/// * `spec` - [`crate::ArchLmSpec`] selects a positive number of squared lags
///   and the first-stage parameter count to subtract from the LM multiplier.
///   After dropping those lags, keep more rows than both `lags + 1` and
///   `fit_df`. The latter defaults to zero when omitted in serialized input.
///
/// # Returns
///
/// The auxiliary sample size and R², the statistic `(n_obs - fit_df) * R²`,
/// and its upper-tail probability. The reference degrees of freedom equal
/// the number of lags, independently of the first-stage adjustment.
///
/// # Errors
///
/// Rejects invalid orders, insufficient, nonfinite or singular samples, unresolved
/// squared variation, arithmetic failures and excessive work or storage.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{ArchLmSpec, arch_lm};
///
/// let residuals = [0.4, -0.5, 1.2, -0.3, 0.8, -0.2, 0.5, 0.1];
/// let test = arch_lm(&residuals, &ArchLmSpec { lags: 2, fit_df: 1 })?;
/// assert_eq!(test.n_obs, 6);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Engle (1982), [Autoregressive Conditional Heteroscedasticity with Estimates of the Variance of United Kingdom Inflation](https://doi.org/10.2307/1912773).
///   The optional first-stage adjustment changes the LM multiplier.
pub fn arch_lm(residuals: &[f64], spec: &ArchLmSpec) -> Result<ArchLmTest> {
    let p = spec.lags;
    let n = residuals.len().saturating_sub(p);
    if p == 0
        || n <= p.saturating_add(1)
        || n <= spec.fit_df
        || residuals.iter().any(|x| !x.is_finite())
        || n.saturating_mul(p).saturating_mul(p) > crate::MAX_WORK
    {
        return Err(Error::Validation("ARCH LM needs finite residuals, a positive lag order and sufficient rows for the lagged regression".into()));
    }
    check_workspace(n.saturating_mul(p.saturating_add(2)).saturating_mul(12))?;
    let (mut squared, _) = scaled_levels(residuals)?;
    for v in &mut squared {
        *v *= *v;
    }
    let target = &squared[p..];
    let mut x = Vec::with_capacity(n * p);
    for row in squared.windows(p + 1) {
        x.extend(row[..p].iter().rev().copied());
    }
    let fit = LeastSquares::fit(&x, p, target, true, None)?;
    let r_squared = fit.r_squared().ok_or_else(|| {
        Error::Validation("ARCH LM requires variation in squared residuals".into())
    })?;
    let statistic = (n - spec.fit_df) as f64 * r_squared;
    Ok(ArchLmTest {
        n_obs: n,
        lags: p,
        fit_df: spec.fit_df,
        r_squared,
        statistic,
        p_value: chi_squared_survival(statistic, p)?,
    })
}
