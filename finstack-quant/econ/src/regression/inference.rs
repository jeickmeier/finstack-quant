//! Joint restrictions and temporal stability of regression coefficients.

use super::report::{check_terms, correlations};
use crate::{Covariance, HacKernel, LinearDesign, LinearFit, LinearSpec, TestLaw, check_workspace};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::{CholeskyError, cholesky_pivoted, solve_lower_triangular},
        special_functions::{chi_squared_survival, f_survival},
        summation::{NeumaierAccumulator, neumaier_sum, scaled_dot},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Linear restrictions Rβ = r, in the fitted coefficient order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WaldSpec {
    /// One independent row of R per hypothesis, with one entry per fitted coefficient.
    pub restrictions: Vec<Vec<f64>>,
    /// Right-hand side r in the same order and units as the linear combinations.
    pub targets: Vec<f64>,
}

/// Joint test of linear coefficient restrictions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WaldTest {
    /// Fitted linear combinations minus the supplied targets in restriction order.
    pub differences: Vec<f64>,
    /// Classical F or asymptotic chi-squared reference.
    pub law: TestLaw,
    /// F numerator or chi-squared degrees of freedom.
    pub df: usize,
    /// Residual degrees of freedom for an F test, otherwise absent.
    pub denominator_df: Option<usize>,
    /// Wald quadratic form divided by the number of restrictions for an F test.
    pub statistic: f64,
    /// Upper-tail probability under the joint null.
    pub p_value: f64,
}

// Evaluate d'V⁻¹d by triangular solve. Standardizing before pivoting makes
// the rank decision independent of the units of each restriction.
pub(crate) fn quadratic(delta: &[f64], covariance: &[Vec<f64>]) -> Result<Option<f64>> {
    let q = delta.len();
    if q == 0 || covariance.len() != q || covariance.iter().any(|row| row.len() != q) {
        return Err(Error::Validation(
            "Wald covariance must match the restriction count".into(),
        ));
    }
    let se: Vec<_> = (0..q).map(|i| covariance[i][i].sqrt()).collect();
    if se.iter().any(|&x| x == 0. || !x.is_finite()) {
        return Ok(None);
    }
    let mut correlation = Vec::with_capacity(q * q);
    for (i, row) in covariance.iter().enumerate() {
        for (j, &value) in row.iter().enumerate() {
            correlation.push(value / se[i] / se[j]);
        }
    }
    let factor = match cholesky_pivoted(&correlation, q) {
        Ok(factor) => factor,
        Err(CholeskyError::NotPositiveDefinite { .. } | CholeskyError::Singular { .. }) => {
            return Ok(None);
        }
        Err(err) => {
            return Err(Error::Computation(format!(
                "Wald covariance factorization failed: {err}"
            )));
        }
    };
    if factor.rank < q
        || factor
            .pivots
            .iter()
            .any(|&p| p <= 8.0 * f64::EPSILON * q as f64)
    {
        return Ok(None);
    }
    let ordered: Vec<_> = factor.order.iter().map(|&i| delta[i] / se[i]).collect();
    let mut standardized = vec![0.0; q];
    solve_lower_triangular(&factor.factor, &ordered, &mut standardized)
        .map_err(|err| Error::Computation(format!("Wald system solve failed: {err}")))?;
    let wald = scaled_dot(&standardized, &standardized)
        .map_err(|_| Error::Computation("Wald statistic overflowed".into()))?;
    Ok(Some(wald))
}

/// Test one or more linear restrictions against the full fitted covariance.
///
/// Classical fits use an F reference. For robust, HAC and clustered fits
/// the quadratic form has an asymptotic chi-squared reference.
///
/// # Arguments
///
/// * `fit` - Fitted regression with labelled covariance in coefficient order.
/// * `spec` - Finite full-row-rank restrictions and null targets. For an
///   intercept and a single market loading, use [0, 1] and target 1 for unit beta.
///
/// # Errors
///
/// Rejects inconsistent fits, malformed restrictions, redundant rows, unavailable
/// coefficient tests or insufficient covariance rank on the restricted subspace.
pub fn wald_test(fit: &LinearFit, spec: &WaldSpec) -> Result<WaldTest> {
    check_terms(fit)?;
    let q = spec.restrictions.len();
    let k = fit.names.len();
    if q == 0
        || q > k
        || spec.targets.len() != q
        || spec.targets.iter().any(|v| !v.is_finite())
        || spec
            .restrictions
            .iter()
            .any(|row| row.len() != k || row.iter().any(|x| !x.is_finite()))
        || fit.rank < k
        || fit.residual_df == 0
        || fit.rank.checked_add(fit.residual_df) != Some(fit.n_obs)
    {
        return Err(Error::Validation("expected finite restrictions with one entry per coefficient and one target per row on a valid fit".into()));
    }
    crate::check_work(
        k.saturating_mul(k).saturating_mul(q),
        "Wald restriction matrix",
    )?;
    check_workspace(k.saturating_mul(k).saturating_mul(12))?;
    let corr = correlations(fit)?;
    let mut differences = Vec::with_capacity(q);
    let mut scaled = Vec::with_capacity(q);
    let mut standardized = Vec::with_capacity(q);
    // Include the target in the dot product so cancellation survives even
    // when the unrestricted linear combination would overflow.
    let mut beta = fit.coefficients.clone();
    beta.push(-1.);
    let mut restriction = Vec::with_capacity(k + 1);
    for (row, &target) in spec.restrictions.iter().zip(&spec.targets) {
        if row
            .iter()
            .zip(&fit.statistics)
            .any(|(&r, t)| r != 0.0 && t.is_none())
        {
            return Err(Error::Validation(
                "restriction depends on an unidentified standard error".into(),
            ));
        }
        restriction.clear();
        restriction.extend_from_slice(row);
        restriction.push(target);
        let difference = scaled_dot(&restriction, &beta)?;
        differences.push(difference);
        // Scale each restricted row and difference together. This keeps
        // variance products in range for very different exposure units.
        let mut weights: Vec<_> = row
            .iter()
            .zip(&fit.covariance)
            .enumerate()
            .map(|(j, (r, v))| r * v[j].sqrt())
            .collect();
        let scale = crate::max_abs(&weights);
        if scale == 0.0 || !scale.is_finite() || !(difference / scale).is_finite() {
            return Err(Error::Validation(
                "zero or unresolved restriction scale".into(),
            ));
        }
        for weight in &mut weights {
            *weight /= scale;
        }
        scaled.push(weights);
        standardized.push(difference / scale);
    }
    let mut covariance = vec![vec![0.; q]; q];
    for (i, left) in scaled.iter().enumerate() {
        let projected = corr
            .chunks_exact(k)
            .map(|c| scaled_dot(c, left))
            .collect::<Result<Vec<_>>>()?;
        for (j, right) in scaled[..=i].iter().enumerate() {
            let value = scaled_dot(&projected, right)?;
            if i == j && value <= 8.0 * f64::EPSILON * k as f64 {
                return Err(Error::Validation(
                    "restriction covariance is numerically unresolved".into(),
                ));
            }
            covariance[i][j] = value;
            covariance[j][i] = value;
        }
    }
    let wald = quadratic(&standardized, &covariance)?.ok_or_else(|| {
        Error::Validation("singular joint restrictions or restricted covariance".into())
    })?;
    let (law, statistic, denominator_df, p_value) = if fit.method == Covariance::Classical {
        let f = wald / q as f64;
        (
            TestLaw::F,
            f,
            Some(fit.residual_df),
            f_survival(f, q, fit.residual_df)?,
        )
    } else {
        (
            TestLaw::ChiSquared,
            wald,
            None,
            chi_squared_survival(wald, q)?,
        )
    };
    Ok(WaldTest {
        differences,
        law,
        df: q,
        denominator_df,
        statistic,
        p_value,
    })
}

/// Window and inference choices for chronological OLS exposure estimates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RollingSpec {
    /// Unique nonblank predictor labels in matrix column order.
    pub names: Vec<String>,
    /// Add a leading constant when true.
    pub intercept: bool,
    /// Observations per window, strictly greater than the estimated coefficient count.
    pub window: usize,
    /// Strictly increasing ordinals, or consecutive zero-based dates if omitted.
    pub periods: Option<Vec<i32>>,
    /// HAC bandwidth below the window length. Positive b sets scale b + 1.
    pub bandwidth: usize,
    /// Symmetric HAC kernel for the coefficient influence scores.
    pub kernel: HacKernel,
    /// Pointwise two-sided coverage probability between zero and one.
    pub level: f64,
}

/// Chronological rolling estimates, one row per right endpoint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RollingFit {
    /// Coefficient labels in matrix column order, intercept first when fitted.
    pub names: Vec<String>,
    /// Last observed period of each window, inclusive.
    pub end_periods: Vec<i32>,
    /// Estimated intercept and slopes in original units, by window.
    pub coefficients: Vec<Vec<f64>>,
    /// HAC standard errors by window and coefficient.
    pub std_errors: Vec<Vec<f64>>,
    /// Lower pointwise confidence limits, null for unresolved variance.
    pub lower: Vec<Vec<Option<f64>>>,
    /// Upper pointwise confidence limits, null for unresolved variance.
    pub upper: Vec<Vec<Option<f64>>>,
    /// Pointwise two-sided coverage probability.
    pub level: f64,
}

/// Fit each complete trailing OLS window with exact-period HAC uncertainty.
///
/// This fits one series without gaps. `features::rolling_regression` fits a
/// panel of series with missing data, and has no standard errors.
///
/// # Arguments
///
/// * `x` - Chronological row-major predictors, one column per slope name.
/// * `y` - Responses observed on the same dates and in the same row order.
/// * `spec` - Window in observations, optional period ordinals and HAC settings.
///   A gap counts in lag distances and creates no additional window rows.
///
/// # Errors
///
/// Rejects misaligned data, invalid settings, excessive work and any
/// rank-deficient window. Every window must have positive residual degrees of freedom.
pub fn rolling_linear(x: &[f64], y: &[f64], spec: &RollingSpec) -> Result<RollingFit> {
    let n = y.len();
    let width = spec.names.len();
    let k = width + usize::from(spec.intercept);
    if spec.window > n
        || spec.window <= k
        || k == 0
        || n > i32::MAX as usize
        || n.checked_mul(width) != Some(x.len())
        || spec
            .periods
            .as_ref()
            .is_some_and(|p| p.len() != n || p.windows(2).any(|w| w[0] >= w[1]))
    {
        return Err(Error::Validation("rolling regression requires aligned chronological data and positive window residual degrees of freedom".into()));
    }
    let count = n - spec.window + 1;
    let visits = count
        .saturating_mul(spec.window)
        .saturating_mul(k)
        .saturating_mul(k)
        .saturating_mul(
            spec.kernel
                .support(spec.bandwidth, spec.window)
                .saturating_add(1),
        );
    crate::check_work(visits, "rolling regression")?;
    check_workspace(
        count
            .saturating_mul(k.saturating_mul(6).saturating_add(14))
            .saturating_add(
                spec.window
                    .saturating_mul(k.saturating_mul(12).saturating_add(24)),
            ),
    )?;
    let mut window = LinearSpec {
        names: spec.names.clone(),
        intercept: spec.intercept,
        level: spec.level,
        covariance: Covariance::Hac {
            bandwidth: spec.bandwidth,
            kernel: spec.kernel,
        },
        periods: None,
        weights: None,
        clusters: None,
        other_clusters: None,
    };
    let mut result = RollingFit {
        names: Vec::new(),
        level: spec.level,
        end_periods: Vec::with_capacity(count),
        coefficients: Vec::with_capacity(count),
        std_errors: Vec::with_capacity(count),
        lower: Vec::with_capacity(count),
        upper: Vec::with_capacity(count),
    };
    for start in 0..count {
        let end = start + spec.window;
        window.periods = spec.periods.as_ref().map(|p| p[start..end].to_vec());
        let fit = super::linear::fit_without_diagnostics(
            &x[start * width..end * width],
            &y[start..end],
            &window,
        )?;
        if start == 0 {
            result.names = fit.names;
        }
        result.end_periods.push(
            spec.periods
                .as_ref()
                .map_or((end - 1) as i32, |p| p[end - 1]),
        );
        result.coefficients.push(fit.coefficients);
        result.std_errors.push(fit.std_errors);
        result.lower.push(fit.lower);
        result.upper.push(fit.upper);
    }
    Ok(result)
}

/// Classical equality test for two regression segments.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChowTest {
    /// Number of observations in the pooled fit.
    pub n_obs: usize,
    /// First zero-based row in the second segment.
    pub split: usize,
    /// Number of tested coefficients, including the intercept if fitted.
    pub df: usize,
    /// Residual degrees of freedom across both separate fits.
    pub denominator_df: usize,
    /// Classical F statistic comparing the pooled and separate regressions.
    pub statistic: f64,
    /// Upper-tail probability under coefficient stability.
    pub p_value: f64,
}

/// Test coefficient equality at a prespecified break under independent
/// Gaussian errors of common variance. Searching for the smallest p-value
/// across possible splits invalidates this fixed-date reference law.
///
/// # Arguments
///
/// * `x` - Chronological row-major predictors in slope label order.
/// * `y` - Finite outcomes aligned with the predictor rows.
/// * `split` - First zero-based observation in the second segment.
/// * `spec` - Classical, unweighted regression with the same design in both segments.
///
/// # Errors
///
/// Rejects nonclassical settings, any segment without a full-rank design
/// and positive residual degrees of freedom, and unresolved residual scale.
pub fn chow_test(x: &[f64], y: &[f64], split: usize, spec: &LinearSpec) -> Result<ChowTest> {
    let width = spec.names.len();
    let df = width + usize::from(spec.intercept);
    let n = y.len();
    if spec.weights.is_some()
        || spec.covariance != Covariance::Classical
        || split <= df
        || n.saturating_sub(split) <= df
    {
        return Err(Error::Validation("Chow test requires classical OLS and positive residual degrees of freedom on each side".into()));
    }
    let pooled = super::linear::fit_without_diagnostics(x, y, spec)?;
    let before = super::linear::fit_without_diagnostics(&x[..split * width], &y[..split], spec)?;
    let after = super::linear::fit_without_diagnostics(&x[split * width..], &y[split..], spec)?;
    if pooled.negligible_residuals || (before.negligible_residuals && after.negligible_residuals) {
        return Err(Error::Validation(
            "Chow test needs variation in the unrestricted residuals".into(),
        ));
    }
    // Scale the break gain and unrestricted residuals independently so large break
    // differences cannot underflow small unrestricted residuals to zero.
    let rss_scale = crate::max_abs(&before.residuals).max(crate::max_abs(&after.residuals));
    if rss_scale == 0.0 || !rss_scale.is_finite() {
        return Err(Error::Validation(
            "Chow test needs variation in the unrestricted residuals".into(),
        ));
    }
    let gain_scale = before
        .residuals
        .iter()
        .chain(&after.residuals)
        .zip(&pooled.residuals)
        .map(|(u, r)| (u - r).abs())
        .fold(0.0_f64, f64::max);
    let gain = if gain_scale == 0.0 {
        0.0
    } else {
        neumaier_sum(
            before
                .residuals
                .iter()
                .chain(&after.residuals)
                .zip(&pooled.residuals)
                .map(|(u, r)| elementary::powi((u - r) / gain_scale, 2)),
        )?
    };
    let rss = neumaier_sum(
        before
            .residuals
            .iter()
            .chain(&after.residuals)
            .map(|u| elementary::powi(u / rss_scale, 2)),
    )?;
    let denominator_df = n - 2 * df;
    let ratio = gain_scale / rss_scale;
    let statistic = ((gain / df as f64) * ratio * ratio) / (rss / denominator_df as f64);
    if !statistic.is_finite() {
        return Err(Error::Computation(
            "Chow statistic exceeded finite representable range".into(),
        ));
    }
    Ok(ChowTest {
        n_obs: n,
        split,
        df,
        denominator_df,
        statistic,
        p_value: f_survival(statistic, df, denominator_df)?,
    })
}

/// OLS residual CUSUM test of parameter stability.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CusumTest {
    /// Number of observations in the fitted regression.
    pub n_obs: usize,
    /// Maximum absolute cumulative residual divided by the residual
    /// standard error times the square root of the sample size.
    pub statistic: f64,
    /// Asymptotic upper-tail probability for a two-sided Brownian bridge.
    pub p_value: f64,
}

/// Test stability using the cumulative sum of chronological OLS residuals.
///
/// The Brownian-bridge approximation assumes independent errors of common
/// variance and a stable regressor distribution. The standard error uses
/// the fitted residual degrees of freedom, irrespective of the covariance
/// estimator selected for the coefficient tests.
///
/// # Arguments
///
/// * `fit` - Unweighted OLS regression with an intercept, estimated in time
///   order on the original consecutive observations.
///
/// # Errors
///
/// Rejects unsupported designs, inconsistent residuals, exact fits and
/// malformed sample or coefficient counts.
pub(crate) fn cusum_from_residuals(residuals: &[f64], residual_df: usize) -> Result<CusumTest> {
    let n = residuals.len();
    if n < 3 || residual_df == 0 || residual_df >= n || residuals.iter().any(|u| !u.is_finite()) {
        return Err(Error::Validation(
            "CUSUM requires finite chronological OLS residuals and positive residual degrees of freedom".into(),
        ));
    }
    let scale = crate::max_abs(residuals);
    if scale == 0. {
        return Err(Error::Validation(
            "constant residuals do not identify CUSUM".into(),
        ));
    }
    let mut sum = NeumaierAccumulator::new();
    let mut peak = 0.0_f64;
    for residual in residuals {
        sum.add(residual / scale)?;
        peak = peak.max(sum.get_total()?.abs());
    }
    let rss = neumaier_sum(residuals.iter().map(|u| elementary::powi(u / scale, 2)))?;
    let denominator = (rss * (n as f64 / residual_df as f64)).sqrt();
    // The fitted intercept pins the bridge endpoint to zero. Check in
    // statistic units, allowing for solve noise and independent rounding
    // of each residual to 12 significant digits in published fit examples.
    let tolerance = f64::EPSILON.sqrt() + 5e-12 * (n as f64).sqrt();
    if sum.get_total()?.abs() > tolerance * denominator {
        return Err(Error::Validation(
            "CUSUM requires residuals orthogonal to the fitted intercept".into(),
        ));
    }
    let statistic = peak / denominator;
    Ok(CusumTest {
        n_obs: n,
        statistic,
        p_value: bridge_survival(statistic),
    })
}

/// Test whether OLS residuals accumulate too far from zero across time.
///
/// The sum of residuals crosses zero only if the regression includes an
/// intercept. Rejects fits with weighted or reordered rows, collinearity,
/// constant residuals or too few residual degrees of freedom.
///
/// # Arguments
///
/// * `fit` - Unweighted [`LinearFit`] containing chronological residuals and
///   a fitted intercept.
///
/// # Errors
///
/// Rejects unsupported designs, inconsistent residuals, exact fits and
/// malformed sample or coefficient counts.
pub fn cusum_test(fit: &LinearFit) -> Result<CusumTest> {
    check_terms(fit)?;
    let n = fit.n_obs;
    if fit.design != LinearDesign::WithIntercept
        || fit.names[0] != "intercept"
        || fit.weighted
        || fit.negligible_residuals
        || fit.residuals.len() != n
        || fit.rows.iter().copied().ne(0..n)
        || fit.rank != fit.names.len()
        || fit.residual_df == 0
        || fit.residual_df.checked_add(fit.rank) != Some(n)
        || fit.residuals.iter().any(|u| !u.is_finite())
    {
        return Err(Error::Validation("CUSUM requires chronological unweighted OLS residuals with an intercept and positive residual variation".into()));
    }
    cusum_from_residuals(&fit.residuals, fit.residual_df)
}

// The two equivalent Kolmogorov expansions converge in complementary
// ranges. At the switch the first omitted term is below 1e−40.
pub(crate) fn bridge_survival(x: f64) -> f64 {
    use std::f64::consts::PI;
    if x <= 0.0 {
        return 1.0;
    }
    let value = if x < 0.82 {
        let q = -elementary::powi(PI, 2) / (8. * x * x);
        let sum = (0..6)
            .map(|j| elementary::exp(q * elementary::powi(f64::from(2 * j + 1), 2)))
            .sum::<f64>();
        1. - (2. * PI).sqrt() * sum / x
    } else {
        2. * (1..=10)
            .map(|j| {
                let term = elementary::exp(-2. * elementary::powi(x * f64::from(j), 2));
                if j % 2 == 0 { -term } else { term }
            })
            .sum::<f64>()
    };
    value.clamp(0.0, 1.0)
}
