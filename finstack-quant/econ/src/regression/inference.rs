//! Joint restrictions and temporal stability of regression coefficients.
//!
//! The joint test uses fitted covariance. Rolling estimates re-fit chronological
//! windows, the Chow test compares a prespecified split, and CUSUM uses the order of the
//! supplied residuals.

use super::report::{check_terms, correlations};
use crate::{Covariance, HacKernel, LinearDesign, LinearFit, LinearSpec, TestLaw, check_workspace};
use finstack_quant_core::math::elementary;
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::{
            CholeskyError, cholesky_pivoted, covariance_to_correlation, solve_lower_triangular,
        },
        special_functions::{chi_squared_survival, f_survival},
        summation::{NeumaierAccumulator, neumaier_sum, scaled_dot},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Linear restrictions Rβ = r, in the fitted coefficient order.
///
/// The rows must be independent. Include the constant column whenever the fit contains
/// an intercept. Setting a weight to zero excludes the corresponding term from that
/// restriction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WaldSpec {
    /// Nonempty matrix of finite weights with one row per linearly independent
    /// restriction and one column per fitted term, including any constant.
    pub restrictions: Vec<Vec<f64>>,
    /// One finite null value per row of `restrictions`, in the units of that linear
    /// combination.
    pub targets: Vec<f64>,
}

/// Joint test of linear coefficient restrictions.
///
/// Read `statistic` with `law` and both degrees-of-freedom fields. Only the classical F
/// statistic divides the quadratic form by the restriction count.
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
    // Validate the covariance before normalizing each pair once. Dividing
    // the two triangles in opposite orders can round them differently.
    let flat: Vec<_> = covariance.iter().flatten().copied().collect();
    let correlation: Vec<_> = match covariance_to_correlation(&flat, q) {
        Ok(entries) => entries.into_iter().map(Option::unwrap_or_default).collect(),
        Err(Error::Validation(_)) => return Ok(None),
        Err(err) => return Err(err),
    };
    let factor = match cholesky_pivoted(&correlation, q, 8.0 * f64::EPSILON * q as f64) {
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
    if factor.rank < q {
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
/// * `fit` - A [`crate::LinearFit`] with coefficient labels and both covariance axes in the
///   same order. The covariance must resolve every tested direction. The fitted covariance
///   method determines the reference law.
/// * `spec` - In [`crate::WaldSpec`], supply one finite, linearly independent restriction
///   row per hypothesis and one target in the units of each combination. Include one weight
///   per entry of `fit.names`. For a constant and a single market loading, use `[0, 1]` with
///   target 1 to test unit beta.
///
/// # Returns
///
/// One joint test with signed differences in the supplied restriction order. `df` counts
/// restrictions. Only a classical fit supplies a denominator degree of freedom.
///
/// # Errors
///
/// Rejects inconsistent fits, malformed restrictions, redundant rows, unavailable
/// coefficient tests or insufficient covariance rank on the restricted subspace.
///
/// # References
///
/// * Wald (1943), [Tests of Statistical Hypotheses Concerning Several Parameters When the
///   Number of Observations Is Large](https://doi.org/10.1090/S0002-9947-1943-0012401-3). The
///   chi-squared limit applies to the joint quadratic form. Classical fits use the
///   finite-sample F statistic.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{Covariance, LinearSpec, WaldSpec, linear, wald_test};
///
/// let model = LinearSpec {
///     names: vec!["market".into()], intercept: true,
///     covariance: Covariance::Classical, level: 0.95,
///     periods: None, weights: None, clusters: None, other_clusters: None,
/// };
/// let fit = linear(&[-2., -1., 0., 1., 2.], &[0., 0., 2., 3., 5.], &model)?;
/// // The second coefficient is the market loading.
/// let test = wald_test(&fit, &WaldSpec {
///     restrictions: vec![vec![0., 1.]], targets: vec![1.],
/// })?;
/// assert_eq!(test.df, 1);
/// assert_eq!(test.denominator_df, Some(3));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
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
///
/// A window counts observations. An omitted period can increase a HAC lag without
/// contributing a new observation or changing the window length.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RollingSpec {
    /// Unique nonblank predictor labels in matrix column order.
    pub names: Vec<String>,
    /// Add a leading constant when true.
    pub intercept: bool,
    /// Observations per window, strictly greater than the estimated coefficient count.
    pub window: usize,
    /// One strictly increasing integer ordinal per response. Omit to use consecutive
    /// zero-based periods. Gaps change HAC lag matching but leave the window size in
    /// observations.
    pub periods: Option<Vec<i32>>,
    /// HAC bandwidth in grid periods, below the window length. Zero uses contemporaneous
    /// scores only. Positive values set the kernel scale to `bandwidth + 1`.
    pub bandwidth: usize,
    /// Symmetric HAC kernel for the coefficient influence scores.
    pub kernel: HacKernel,
    /// Pointwise two-sided coverage probability between zero and one.
    pub level: f64,
}

/// Chronological rolling estimates, one row per right endpoint.
///
/// All four matrices have one column per entry of `names` and one row per `end_periods`
/// value. Adjacent rows usually share observations.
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
    /// Coverage fraction for each individual window and coefficient.
    pub level: f64,
}

/// Fit each complete trailing OLS window with exact-period HAC uncertainty.
///
/// This fits one series of complete rows. `features::rolling_regression` fits a
/// panel of series with missing data, and has no standard errors.
///
/// # Arguments
///
/// * `x` - Finite chronological predictor rows flattened by observation, one column per
///   entry of `spec.names`. Exclude the constant. Each trailing window must identify every
///   coefficient. An intercept-only fit takes an empty slice.
/// * `y` - One finite outcome in response units per predictor row, oldest first. Align with
///   the optional period ordinals and provide at least one full window.
/// * `spec` - Use [`crate::RollingSpec`] to set slope names, intercept, window length in
///   observations, HAC kernel, bandwidth and pointwise coverage. The window must exceed the
///   coefficient count and the bandwidth. Optional strictly increasing periods preserve gaps
///   in lag distances without inserting observations.
///
/// # Returns
///
/// A [`crate::RollingFit`] with `n - window + 1` rows in increasing endpoint order.
/// Unsupported individual limits remain absent. The windows overlap and the bounds apply
/// separately to each estimate.
///
/// # Errors
///
/// Rejects misaligned data, invalid settings, excessive work and any
/// rank-deficient window. Every window must have positive residual degrees of freedom.
///
/// # References
///
/// * Newey and West (1987), [A Simple, Positive Semi-Definite, Heteroskedasticity and
///   Autocorrelation Consistent Covariance Matrix](https://doi.org/10.2307/1913610). The
///   Bartlett option applies lag weighting to each window’s influence rows. Supplied ordinals
///   determine exact calendar lags.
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
///
/// The pre-break sample ends immediately before `split`. A small p-value is evidence
/// against equality at that single split under a common error variance.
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
    /// Upper-tail probability under equality of all coefficients at the prespecified
    /// break.
    pub p_value: f64,
}

/// Test coefficient equality at a prespecified break under independent
/// Gaussian errors of common variance. Searching for the smallest p-value
/// across possible splits invalidates this fixed-date reference law.
///
/// # Arguments
///
/// * `x` - Finite predictors flattened by observation, oldest first, with one column per
///   slope in `spec.names`. Omit the constant or supply an empty slice for an intercept-only
///   model. Both segments must have full column rank with the same design terms.
/// * `y` - One finite response per predictor row, measured in the same units and in
///   chronological order across both segments.
/// * `split` - Zero-based index of the first observation in the second segment, chosen
///   before examining outcomes. Each side must contain more observations than coefficients,
///   including any constant.
/// * `spec` - Choose classical covariance in [`crate::LinearSpec`] and omit weights, periods
///   and both cluster arrays. Use the same names and intercept choice for the pooled model
///   and both segment fits.
///
/// # Returns
///
/// A [`crate::ChowTest`] recording the split, the F statistic, both degrees of freedom
/// and the upper-tail probability for equality of all fitted coefficients.
///
/// # Errors
///
/// Rejects nonclassical settings, any segment without a full-rank design
/// and positive residual degrees of freedom, and unresolved residual scale.
///
/// # References
///
/// * Chow (1960), [Tests of Equality Between Sets of Coefficients in Two Linear
///   Regressions](https://doi.org/10.2307/1910133). The break point must be chosen in advance.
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
///
/// The test summarizes a full residual path and provides no estimated break date. Use
/// [`crate::chow_test()`] for a prespecified date.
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
/// * `residuals` - Chronological unweighted OLS residuals with a fitted constant.
/// * `residual_df` - Observations less fitted design rank.
///
/// # Errors
///
/// Rejects invalid residual degrees of freedom, fewer than three finite rows,
/// zero residual scale or residuals inconsistent with a fitted constant.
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
    // of each residual to 12 significant digits in input data.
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
/// A fitted intercept anchors the cumulative residual path at zero at the end
/// of the sample. The Brownian-bridge approximation assumes independent errors
/// of common variance and a stable regressor distribution.
///
/// # Arguments
///
/// * `fit` - An unweighted [`crate::LinearFit`] with a fitted constant and at least three
///   chronological observations. Retain the complete zero-based row sequence and original
///   residuals. The fit needs positive residual degrees of freedom and nonnegligible
///   residual variation. The covariance method can vary.
///
/// # Returns
///
/// The largest absolute standardized cumulative residual and its two-sided asymptotic
/// p-value. The scale uses the fitted residual degrees of freedom even if coefficient
/// inference used robust covariance.
///
/// # Errors
///
/// Rejects unsupported designs, inconsistent residuals, exact fits and
/// malformed sample or coefficient counts.
///
/// # References
///
/// * Ploberger and Krämer (1992), [The CUSUM Test with OLS
///   Residuals](https://doi.org/10.2307/2951597). The path uses full-sample OLS residuals.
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

#[cfg(test)]
mod tests {
    #[test]
    fn wald_normalizes_unequal_scales_symmetrically() {
        // The inverse sends (3, 7) to (1, 1), giving a joint statistic
        // of 10. Sequential divisions by √2 and √6 differ by one ulp
        // when their order is reversed.
        let covariance = [vec![2., 1.], vec![1., 6.]];
        let value = super::quadratic(&[3., 7.], &covariance).unwrap().unwrap();
        assert!((value - 10.0).abs() < 1e-13);
    }
}
