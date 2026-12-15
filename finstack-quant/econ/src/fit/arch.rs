use crate::{check_workspace, series::transform::scaled_levels};
use finstack_quant_core::{
    Error, Result,
    math::{
        special_functions::chi_squared_survival,
        stats::{LeastSquares, mean},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Lags and first-stage parameter adjustment for the ARCH score test.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArchLmSpec {
    /// Number of consecutive squared residual lags, at least one.
    pub lags: usize,
    /// Parameters fitted in the model that generated the residuals. Defaults to zero.
    #[serde(default)]
    pub fit_df: usize,
}

/// Engle's test of no conditional heteroskedasticity through the specified lag.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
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
/// * `residuals` - Finite, consecutive, oldest-first innovations in common units
///   from a fitted mean model. Supply standardized innovations to check a volatility fit.
/// * `spec` - Lag order and number of fitted mean parameters. Allow positive
///   residual degrees of freedom in the auxiliary regression.
///
/// # Errors
///
/// Rejects invalid orders, insufficient, nonfinite or singular samples, unresolved
/// squared variation, arithmetic failures and excessive work or storage.
pub fn arch_lm(residuals: &[f64], spec: &ArchLmSpec) -> Result<ArchLmTest> {
    let p = spec.lags;
    let n = residuals.len().saturating_sub(p);
    if p == 0
        || n <= p.saturating_add(1)
        || n <= spec.fit_df
        || residuals.iter().any(|x| !x.is_finite())
        || n.saturating_mul(p).saturating_mul(p) > 1_000_000_000
    {
        return Err(Error::Validation("ARCH LM needs finite residuals, a positive lag order and sufficient rows for the lagged regression".into()));
    }
    check_workspace(n.saturating_mul(p.saturating_add(2)).saturating_mul(12))?;
    let (mut squared, _) = scaled_levels(residuals)?;
    for v in &mut squared {
        *v *= *v;
    }
    let target = &squared[p..];
    let center = mean(target)?.unwrap_or_default();
    let total = neumaier_sum(target.iter().map(|x| (x - center).powi(2)))?;
    if total <= 0.0 {
        return Err(Error::Validation(
            "ARCH LM requires variation in squared residuals".into(),
        ));
    }
    let mut x = Vec::with_capacity(n * p);
    for row in squared.windows(p + 1) {
        x.extend(row[..p].iter().rev().copied());
    }
    let fit = LeastSquares::fit(&x, p, target, true, None)?;
    let rss = neumaier_sum(fit.residuals().iter().map(|r| r * r))?;
    let r_squared = (1.0 - rss / total).max(0.0);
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
