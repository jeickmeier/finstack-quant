//! Dickey–Fuller regression with optional lagged differences.
//! MacKinnon's univariate response surfaces supply the nonstandard null law.

use crate::regression::linear::negligible_residual;
use finstack_quant_core::{
    Error, Result,
    math::{special_functions::norm_cdf, stats::LeastSquares, summation::neumaier_sum},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Deterministic terms in the test regression and its matching null law.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdfRegression {
    /// No deterministic terms. The stationary alternative has mean zero.
    None,
    /// Intercept only. The stationary alternative has an unknown fixed mean.
    Constant,
    /// Intercept and linear time trend. The alternative is trend stationary.
    Trend,
}

/// Fixed specification of the augmented Dickey–Fuller regression.
///
/// Select the deterministic terms and lag order before interpreting the
/// critical values. The test fits exactly this order without lag selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AdfSpec {
    /// Number of lagged first differences. Zero gives ordinary Dickey–Fuller.
    pub lags: usize,
    /// Deterministic terms to include alongside the lagged level.
    pub regression: AdfRegression,
}

/// Left-tailed test of a unit root in one observed series.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AdfTest {
    /// Regression observations after losing one level and the requested lags.
    pub n_obs: usize,
    /// Number of lagged first differences fitted.
    pub lags: usize,
    /// Deterministic terms used in the fit and both distribution approximations.
    pub regression: AdfRegression,
    /// Lagged-level coefficient divided by its classical OLS standard error.
    pub statistic: f64,
    /// Approximate MacKinnon asymptotic left-tail probability under the unit root.
    pub p_value: f64,
    /// MacKinnon finite-sample 1% critical value. Reject below this value.
    pub critical_1pct: f64,
    /// MacKinnon finite-sample 5% critical value. Reject below this value.
    pub critical_5pct: f64,
    /// MacKinnon finite-sample 10% critical value. Reject below this value.
    pub critical_10pct: f64,
}

/// Test for a unit root against stationarity about the specified deterministic terms.
///
/// Regress first differences on the prior level, the requested lagged
/// differences and deterministic terms. Choose enough lags to account for
/// residual autocorrelation. The p-value is asymptotic. Near a threshold,
/// compare the statistic to the corresponding finite-sample critical value.
/// Below 20 usable rows the critical values extrapolate beyond the published
/// simulation grid. These distributions are for one observed series, not
/// residuals from an estimated cointegrating relationship.
///
/// # Arguments
///
/// * `y` - Original, equally spaced levels in consistent units, oldest first. Supply
///   finite observations without gaps. The regression loses one initial level and
///   one more row per lagged difference.
/// * `spec` - Use [`crate::AdfSpec`] to choose the deterministic terms under the
///   alternative and fix the lag count. Zero lags gives the unaugmented test. Leave
///   more usable rows than regression coefficients, counting the lagged level and
///   any deterministic terms.
///
/// # Returns
///
/// An [`crate::AdfTest`] on the usable rows. More negative statistics favor
/// the stationary alternative. The p-value and critical values refer to the
/// same deterministic specification but use different sample approximations.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{AdfRegression, AdfSpec, adf};
///
/// let levels = [4., 3., 7., 2., 6., 3., 1., 5., 4., 3., 6., 1.];
/// let test = adf(&levels, &AdfSpec { lags: 1, regression: AdfRegression::Constant })?;
/// assert_eq!(test.n_obs, 10);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects nonfinite or constant inputs, insufficient rows, rank loss,
/// unresolved residual variance, excess work or workspace, and numerical failure.
///
/// # References
///
/// - Dickey and Fuller (1979),
///   [Distribution of the Estimators for Autoregressive Time Series with a Unit Root](https://doi.org/10.1080/01621459.1979.10482531).
/// - MacKinnon (1994),
///   [Approximate Asymptotic Distribution Functions for Unit-Root and Cointegration Tests](https://www.jstor.org/stable/1391481).
///   Provides the asymptotic p-value approximation.
/// - MacKinnon (2010),
///   [Critical Values for Cointegration Tests](https://www.econ.queensu.ca/sites/econ.queensu.ca/files/wpaper/qed_wp_1227.pdf).
///   Provides finite-sample critical value surfaces.
pub fn adf(y: &[f64], spec: &AdfSpec) -> Result<AdfTest> {
    let (n_obs, statistic) = tau_statistic(y, spec)?;
    let [critical_1pct, critical_5pct, critical_10pct] = critical_values(spec.regression, n_obs);
    Ok(AdfTest {
        n_obs,
        lags: spec.lags,
        regression: spec.regression,
        statistic,
        p_value: probability(spec.regression, statistic)?,
        critical_1pct,
        critical_5pct,
        critical_10pct,
    })
}

// The residual-based Engle–Granger test shares the regression but has
// different reference distributions and a different critical-value sample.
pub(crate) fn tau_statistic(y: &[f64], spec: &AdfSpec) -> Result<(usize, f64)> {
    let intercept = spec.regression != AdfRegression::None;
    let trend = spec.regression == AdfRegression::Trend;
    let n = y.len().saturating_sub(1).saturating_sub(spec.lags);
    let width = spec.lags.saturating_add(1 + usize::from(trend));
    let k = width.saturating_add(usize::from(intercept));
    if n <= k || y.iter().any(|v| !v.is_finite()) {
        return Err(Error::Validation(
            "ADF requires finite levels and positive residual degrees of freedom after lagging"
                .into(),
        ));
    }
    crate::check_work(n.saturating_mul(k).saturating_mul(k), "ADF lag order")?;
    crate::check_workspace(n.saturating_mul(k.saturating_mul(12).saturating_add(24)))?;

    let (levels, _) = crate::scale::scaled_levels(y)?;
    let changes: Vec<_> = levels.windows(2).map(|w| w[1] - w[0]).collect();
    let mut design = Vec::with_capacity(n * width);
    for (row, window) in changes.windows(spec.lags + 1).enumerate() {
        design.push(levels[row + spec.lags]);
        design.extend(window[..spec.lags].iter().rev());
        if trend {
            design.push((row + 1) as f64);
        }
    }
    let response = &changes[spec.lags..];
    let fit = LeastSquares::fit(&design, width, response, intercept, None)?;
    if negligible_residual(fit.residuals(), response, intercept) {
        return Err(Error::Validation(
            "ADF needs positive residual variance".into(),
        ));
    }
    // The squared norm of this row of the pseudoinverse is the lagged
    // level's diagonal in (X'X)^-1. Only this term needs a standard error.
    let j = usize::from(intercept);
    let weights = fit.coefficient_weights()?;
    let variance = neumaier_sum(fit.residuals().iter().map(|e| e * e))? / (n - k) as f64;
    let diagonal = neumaier_sum(weights[j * n..(j + 1) * n].iter().map(|w| w * w))?;
    let statistic = fit.coefficients()[j] / (variance * diagonal).sqrt();
    if !statistic.is_finite() {
        return Err(Error::Computation(
            "ADF statistic is unrepresentable".into(),
        ));
    }
    Ok((n, statistic))
}

// MacKinnon (1994), univariate tau approximations. Use the quadratic
// for small probabilities and the cubic elsewhere, saturating outside
// their monotone ranges before applying the standard normal CDF.
fn probability(regression: AdfRegression, t: f64) -> Result<f64> {
    let (min, split, max, left, right) = match regression {
        AdfRegression::None => (
            -19.04,
            -1.04,
            f64::INFINITY,
            [0.6344, 1.2378, 0.032496],
            [0.4797, 0.93557, -0.06999, 0.033066],
        ),
        AdfRegression::Constant => (
            -18.83,
            -1.61,
            2.74,
            [2.1659, 1.4412, 0.038269],
            [1.7339, 0.93202, -0.12745, -0.010368],
        ),
        AdfRegression::Trend => (
            -16.18,
            -2.89,
            0.70,
            [3.2512, 1.6047, 0.049588],
            [2.5261, 0.61654, -0.37956, -0.060285],
        ),
    };
    tau_probability(t, min, split, max, left, right)
}

pub(crate) fn tau_probability(
    t: f64,
    min: f64,
    split: f64,
    max: f64,
    left: [f64; 3],
    right: [f64; 4],
) -> Result<f64> {
    if t < min {
        return Ok(0.0);
    }
    if t > max {
        return Ok(1.0);
    }
    let [a, b, c, d] = if t <= split {
        [left[0], left[1], left[2], 0.0]
    } else {
        right
    };
    norm_cdf(a + t * (b + t * (c + t * d)))
}

// MacKinnon (2010), Tables 2 and 3, N=1. Rows are the 1%, 5% and
// 10% left-tail quantiles in powers of the inverse regression sample size.
fn critical_values(regression: AdfRegression, n: usize) -> [f64; 3] {
    let rows = match regression {
        AdfRegression::None => [
            [-2.56574, -2.2358, -3.627, 0.0],
            [-1.94100, -0.2686, -3.365, 31.223],
            [-1.61682, 0.2656, -2.714, 25.364],
        ],
        AdfRegression::Constant => [
            [-3.43035, -6.5393, -16.786, -79.433],
            [-2.86154, -2.8903, -4.234, -40.040],
            [-2.56677, -1.5384, -2.809, 0.0],
        ],
        AdfRegression::Trend => [
            [-3.95877, -9.0531, -28.428, -134.155],
            [-3.41049, -4.3904, -9.036, -45.374],
            [-3.12705, -2.5856, -3.925, -22.380],
        ],
    };
    tau_critical_values(n, rows)
}

pub(crate) fn tau_critical_values(n: usize, rows: [[f64; 4]; 3]) -> [f64; 3] {
    let x = 1.0 / n as f64;
    rows.map(|[a, b, c, d]| a + x * (b + x * (c + x * d)))
}
