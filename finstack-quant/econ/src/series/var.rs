//! Reduced-form vector autoregressions and recursively identified responses.
//!
//! Follows Lütkepohl (2005), *New Introduction to Multiple Time Series
//! Analysis*, chapters 2–3, and the [VAR reference](https://cran.r-project.org/web/packages/vars/refman/vars.html).
//! Innovation covariance uses the conditional Gaussian ML divisor.

use crate::{check_names, check_workspace};
use finstack_quant_core::math::elementary;
use finstack_quant_core::math::{
    scaled::ScaledFloat,
    special_functions::f_survival,
    stats::{DesignOptions, PreparedDesign},
    summation::{neumaier_sum, scaled_dot_pairs},
};
use finstack_quant_core::{Error, Result};
use nalgebra::{DMatrix, DVector, linalg::Schur};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

// Treat a companion root indistinguishable from one as nonstationary. Use
// the same boundary for VAR, ARDL and ARIMA (including MA invertibility).
pub(crate) const ROOT_LIMIT: f64 = 1.0 - 64.0 * f64::EPSILON;

/// Specification of an unrestricted VAR with a common lag order.
///
/// Use [`crate::select_lags()`] to compare orders up to `lags` and [`crate::var()`]
/// to fit exactly that order. Changing the series order changes the recursive
/// shock identification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarSpec {
    /// Nonempty, unique series labels in observation and Cholesky shock order.
    pub names: Vec<String>,
    /// Positive number of consecutive past periods used by every equation.
    /// For [`crate::select_lags()`] this is the inclusive maximum order.
    pub lags: usize,
    /// Include a separate unrestricted constant in each equation when true.
    pub intercept: bool,
    /// Positive number H of future periods for forecasts and variance shares.
    /// Responses include impact (period zero) and continue through H.
    pub horizon: usize,
}

/// Gaussian system information criteria on a fixed estimation window.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LagScore {
    /// Number of lags in each equation.
    pub lags: usize,
    /// Akaike criterion per observation, with smaller values preferred.
    pub aic: f64,
    /// Hannan–Quinn criterion per observation, with smaller values preferred.
    pub hq: f64,
    /// Schwarz Bayesian criterion per observation, with smaller values preferred.
    pub bic: f64,
}

/// Lag orders minimizing each criterion. Exact ties favour the lower order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LagSelection {
    /// Number of observations used by every candidate after maximum lag trimming.
    pub n_obs: usize,
    /// Number of lags minimizing the Akaike criterion on the common sample.
    pub aic: usize,
    /// Order with minimum Hannan–Quinn criterion.
    pub hq: usize,
    /// Order with minimum Schwarz Bayesian criterion.
    pub bic: usize,
    /// Scores in increasing lag order starting at one.
    pub scores: Vec<LagScore>,
}

/// Classical conditional Granger exclusion test in a single equation.
/// The null excludes all lags of the named cause given the other regressors.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrangerTest {
    /// Zero-based series index whose lags are jointly tested.
    pub cause: usize,
    /// Zero-based series index of the response equation.
    pub response: usize,
    /// Homoskedastic Wald F statistic for the joint exclusion.
    pub statistic: f64,
    /// Numerator degrees of freedom, equal to the lag order.
    pub df_num: usize,
    /// Unrestricted residual degrees of freedom in the response equation.
    pub df_den: usize,
    /// Upper-tail F reference probability. Interpret cautiously for unstable systems.
    pub p_value: f64,
}

/// A fitted VAR. All arrays are flat in row-major order, with the last axis
/// varying fastest. Let k be the number of series, p the lag order and H
/// the requested horizon. Response and shock axes follow the series names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarFit {
    /// Series order, lag count, deterministic term and forecast horizon.
    pub spec: VarSpec,
    /// Estimation sample size after excluding the first p observations.
    pub n_obs: usize,
    /// One row per response. Each row contains the optional intercept first,
    /// then k slopes for lag one, k for lag two, and so on through lag p.
    pub coefficients: Vec<f64>,
    /// In-sample one-step predictions, n_obs × k, starting at input row p.
    pub fitted: Vec<f64>,
    /// Observed minus fitted in original series units, n_obs × k.
    pub innovations: Vec<f64>,
    /// k × k innovation cross-products divided by n_obs, in squared or
    /// cross-series units. No residual degrees-of-freedom correction is applied.
    pub covariance: Vec<f64>,
    /// Largest absolute eigenvalue of the fitted companion matrix.
    pub spectral_radius: f64,
    /// True when the estimated spectral radius is below 1 − 64 × machine epsilon.
    pub stable: bool,
    /// Recursive conditional means in series units, H × k for steps 1 through H.
    pub forecasts: Vec<f64>,
    /// Unconditional forecast error covariance, H × k × k starting at step
    /// one. Accounts for future innovations with fitted coefficients held fixed.
    pub forecast_covariance: Vec<f64>,
    /// Orthogonalized impulse responses, (H + 1) × k × k in time, response,
    /// shock order. Impact is the lower Cholesky factor of the ML covariance.
    pub irf: Vec<f64>,
    /// Forecast error variance shares, H × k × k in step, response, shock
    /// order. Step h uses squared responses from impact through h − 1.
    pub fevd: Vec<f64>,
    /// Standardized shocks in Cholesky order, n_obs × k beginning at row p.
    pub shocks: Vec<f64>,
    /// Contributions of the first p observations to each response, n_obs × k.
    pub initial: Vec<f64>,
    /// Contributions of the equation constants, n_obs × k. Zero without intercepts.
    pub deterministic: Vec<f64>,
    /// Contributions of past and current shocks, n_obs × k × k in date, response,
    /// shock order. Sum over shocks and add initial and deterministic terms
    /// to recover each observation beginning at row p.
    pub history: Vec<f64>,
    /// Exclusion tests for distinct ordered pairs, cause first then response.
    /// Empty for a univariate model. Predictive content does not establish causality.
    pub granger: Vec<GrangerTest>,
}

/// Compare positive VAR orders on a common sample using system AIC, HQ and BIC.
///
/// Each score is the log determinant of the ML innovation covariance plus
/// d/n times 2, 2 ln ln n or ln n respectively. Here d counts slopes and
/// constants across all equations and n is the common sample size. The scores
/// omit likelihood constants and covariance penalties common to every order.
///
/// # Arguments
///
/// * `x` - Finite levels in chronological row-major order with one column per
///   series. Align all series on a complete regular grid. Every order uses the same
///   response rows after excluding the maximum lag count.
/// * `spec` - Set the positive upper lag bound in [`crate::VarSpec`]. Supply unique
///   labels in column order and one intercept policy for all orders. The largest
///   model needs at least one residual degree of freedom per series in each
///   equation. The horizon must be positive but does not affect selection.
///
/// # Returns
///
/// A [`crate::LagSelection`] with one score row per order from one through
/// `spec.lags`. The three winners may differ. To refit a chosen order, set
/// `lags` to the selected value before calling [`crate::var()`].
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{VarSpec, select_lags};
///
/// let spec = VarSpec {
///     names: vec!["growth".into()], lags: 2, intercept: true, horizon: 1,
/// };
/// let result = select_lags(&[2., 4., 3., 5., 8., 7., 4., 3., 6.], &spec)?;
/// assert_eq!(result.n_obs, 7);
/// assert_eq!(result.scores.len(), 2);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid shapes or names, insufficient common rows, a deficient
/// candidate design or singular innovations. Propagates numerical failures.
///
/// # References
///
/// - Pfaff (2008),
///   [VAR, SVAR and SVEC Models: Implementation Within R Package vars](https://www.jstatsoft.org/article/view/v027i04).
///   The common estimation window follows the `VARselect` convention.
pub fn select_lags(x: &[f64], spec: &VarSpec) -> Result<LagSelection> {
    let nobs = validate(x, spec, false)?;
    let n = nobs as f64;
    let k = spec.names.len();
    let mut scores = Vec::with_capacity(spec.lags);
    let mut candidate = spec.clone();
    for lags in 1..=spec.lags {
        candidate.lags = lags;
        let start = (spec.lags - lags) * k;
        let fit = estimate(&x[start..], &candidate, nobs, false)?;
        let log_det = 2.0 * neumaier_sum((0..k).map(|i| elementary::log(fit.impact[(i, i)])))?;
        let ratio = (k * (lags * k + usize::from(spec.intercept))) as f64 / n;
        scores.push(LagScore {
            lags,
            aic: log_det + 2.0 * ratio,
            hq: log_det + 2.0 * elementary::log(elementary::log(n)) * ratio,
            bic: log_det + elementary::log(n) * ratio,
        });
    }
    let best = |score: fn(&LagScore) -> f64| {
        scores
            .iter()
            .fold(&scores[0], |a, b| if score(b) < score(a) { b } else { a })
            .lags
    };
    Ok(LagSelection {
        n_obs: nobs,
        aic: best(|s| s.aic),
        hq: best(|s| s.hq),
        bic: best(|s| s.bic),
        scores,
    })
}

/// Fit an unrestricted VAR by equation-wise least squares and identify
/// orthogonal shocks in the supplied series order.
///
/// Forecasts condition on the final p observed vectors and zero future
/// innovations. Finite-horizon outputs are also returned for unstable fits.
/// A unit shock has variance one and moves series in their original units.
/// The recursive ordering follows the [VAR convention](https://cran.r-project.org/web/packages/vars/refman/vars.html).
/// For other identifying restrictions see [`crate::identify()`].
///
/// # Arguments
///
/// * `x` - Finite, evenly spaced observations flattened by row, oldest first. Each
///   row has one value per entry of `spec.names`. Align dates and resolve gaps
///   before fitting. Supply each series in the units desired for forecasts.
/// * `spec` - Use [`crate::VarSpec`] to order the series and their recursive shocks.
///   With k series and p positive lags, leave at least k residual degrees of freedom
///   after fitting k × p slopes and any intercept per equation. The positive horizon
///   sets the forecast length and final response lag.
///
/// # Returns
///
/// A [`crate::VarFit`] with one coefficient row per response and flat
/// date-major forecast arrays. Impulses include impact at horizon zero,
/// whereas forecast means, error covariances and variance shares start at
/// step one. Inspect `stable` before interpreting persistent responses.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{VarSpec, var};
///
/// let spec = VarSpec {
///     names: vec!["level".into()], lags: 1, intercept: false, horizon: 2,
/// };
/// let fit = var(&[1., 2., 3., 6., 9.], &spec)?;
/// assert!(!fit.stable);
/// assert_eq!(fit.forecasts.len(), 2);
/// assert_eq!(fit.irf.len(), 3);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects invalid names, dimensions, nonfinite data, excessive workspace,
/// rank-deficient designs and numerically singular innovation covariance.
/// Returns a computation error if a decomposition fails to converge or
/// original-unit estimates or dynamics cannot be represented.
///
/// # References
///
/// - Lütkepohl (2005),
///   [New Introduction to Multiple Time Series Analysis](https://doi.org/10.1007/978-3-540-27752-1).
///   Chapters 2–3 cover stable VARs, estimation and impulse responses.
pub fn var(x: &[f64], spec: &VarSpec) -> Result<VarFit> {
    let (fit, spectral_radius) = reduced_form(x, spec, true)?;
    let k = spec.names.len();
    let width = spec.lags * k;
    let ReducedForm {
        nobs,
        coefficients,
        innovations,
        covariance,
        impact,
        granger,
    } = fit;
    let fitted = x[width..]
        .iter()
        .zip(&innovations)
        .map(|(&y, &e)| crate::ensure_finite_computation(y - e, FINITE_ERROR))
        .collect::<Result<_>>()?;
    let forecasts = forecast_path(
        &x[x.len() - width..],
        &coefficients,
        spec,
        spec.horizon,
        true,
        &[],
    )?;
    let irf = responses(&coefficients, &impact, spec)?;
    let fevd = shares(&irf, spec)?;
    let forecast_covariance = forecast_errors(&irf, &covariance, spec)?;
    // Each column is one date. Consume the solve buffer in its original
    // date-major layout so a second copy is unnecessary.
    let mut recovered = DMatrix::from_column_slice(k, nobs, &innovations);
    if !impact.solve_lower_triangular_mut(&mut recovered) {
        return Err(singular());
    }
    let shocks: Vec<f64> = recovered.data.into();
    let initial = forecast_path(&x[..width], &coefficients, spec, nobs, false, &[])?;
    let deterministic = if spec.intercept {
        forecast_path(&vec![0.0; width], &coefficients, spec, nobs, true, &[])?
    } else {
        vec![0.0; nobs * k]
    };
    let history = historical_shocks(&coefficients, &impact, &shocks, spec)?;
    Ok(VarFit {
        spec: spec.clone(),
        n_obs: nobs,
        coefficients,
        fitted,
        innovations,
        covariance,
        spectral_radius,
        stable: spectral_radius < ROOT_LIMIT,
        forecasts,
        forecast_covariance,
        irf,
        fevd,
        shocks,
        initial,
        deterministic,
        history,
        granger,
    })
}

/// Common estimated equations before any reporting or path recursions.
pub(crate) struct ReducedForm {
    /// Number of dates after lag conditioning.
    pub(crate) nobs: usize,
    /// Equation rows with the optional constant followed by ordered lag blocks.
    pub(crate) coefficients: Vec<f64>,
    /// Residuals ordered by date and then series.
    pub(crate) innovations: Vec<f64>,
    /// Row-major innovation covariance with the ML divisor.
    pub(crate) covariance: Vec<f64>,
    impact: DMatrix<f64>,
    granger: Vec<GrangerTest>,
}

/// Refit the chosen order and return the equations and raw companion radius.
///
/// # Arguments
///
/// * `x` - Full released history in chronological, row-major series order.
/// * `spec` - Selected order and series conventions as for [`var`](fn@var).
/// * `analysis` - Include Granger tests and budget for the full VAR report.
pub(crate) fn reduced_form(
    x: &[f64],
    spec: &VarSpec,
    analysis: bool,
) -> Result<(ReducedForm, f64)> {
    let nobs = validate(x, spec, analysis)?;
    let fit = estimate(x, spec, nobs, analysis)?;
    let radius = companion_radius(&fit.coefficients, &fit.covariance, spec)?;
    Ok((fit, radius))
}

/// Build lag blocks before either least squares or Bayesian regularization.
///
/// # Arguments
///
/// * `x` - Validated consecutive row-major observations, oldest first.
/// * `spec` - Ordered series and number of lags. The constant is added by each estimator.
/// * `nobs` - Number of response dates after the conditioning rows.
pub(crate) fn lag_design(x: &[f64], spec: &VarSpec, nobs: usize) -> Vec<f64> {
    let k = spec.names.len();
    let width = spec.lags * k;
    let mut design = Vec::with_capacity(nobs * width);
    for t in spec.lags..(spec.lags + nobs) {
        for row in x[(t - spec.lags) * k..t * k].chunks_exact(k).rev() {
            design.extend_from_slice(row);
        }
    }
    design
}

fn estimate(x: &[f64], spec: &VarSpec, nobs: usize, tests: bool) -> Result<ReducedForm> {
    let k = spec.names.len();
    let width = spec.lags * k;
    let terms = width + usize::from(spec.intercept);
    let design = lag_design(x, spec, nobs);
    let mut coefficients = Vec::with_capacity(k * terms);
    let mut innovations = vec![0.0; nobs * k];
    let prepared = PreparedDesign::new(
        &design,
        nobs,
        width,
        None,
        DesignOptions::core_ols(spec.intercept),
    )?;
    // The derivative of the OLS coefficient vector with respect to its
    // outcome is common to all equations with this lag design.
    let weights = if tests && k > 1 {
        prepared.coefficient_weights()?
    } else {
        Vec::new()
    };
    let outcomes = &x[width..];
    for j in 0..k {
        let y: Vec<_> = outcomes.chunks_exact(k).map(|row| row[j]).collect();
        let fit = prepared.solve(&y)?;
        coefficients.extend_from_slice(fit.coefficients());
        for (row, &error) in innovations.chunks_exact_mut(k).zip(fit.residuals()) {
            row[j] = error;
        }
    }
    drop(design);
    let covariance = innovation_covariance(outcomes, &innovations, spec)?;
    let impact = DMatrix::from_row_slice(k, k, &covariance)
        .cholesky()
        .ok_or_else(singular)?
        .l();
    for i in 0..k {
        if impact[(i, i)] <= (16.0 * f64::EPSILON * k as f64).sqrt() * covariance[i * k + i].sqrt()
        {
            return Err(singular());
        }
    }
    let granger = if weights.is_empty() {
        Vec::new()
    } else {
        exclusion_tests(&weights, &coefficients, &covariance, nobs, spec)?
    };
    Ok(ReducedForm {
        nobs,
        coefficients,
        innovations,
        covariance,
        impact,
        granger,
    })
}

fn validate(x: &[f64], spec: &VarSpec, analysis: bool) -> Result<usize> {
    let k = spec.names.len();
    if k == 0 || !x.len().is_multiple_of(k) || spec.lags == 0 || spec.horizon == 0 {
        return Err(Error::Validation(
            "VAR requires complete rows of named series, positive lags and a positive horizon"
                .into(),
        ));
    }
    let n = (x.len() / k).saturating_sub(spec.lags);
    let width = k.saturating_mul(spec.lags);
    let terms = width.saturating_add(usize::from(spec.intercept));
    if n < terms.saturating_add(k) {
        return Err(Error::Validation(format!(
            "VAR needs at least {k} residual degrees of freedom for the ordered innovation factor"
        )));
    }
    // Bound the retained design, thin decompositions, companion and forecast
    // arrays before forming any products of user-controlled dimensions.
    let fit = n.saturating_mul(terms).saturating_mul(12);
    let schur = width.saturating_mul(width).saturating_mul(4);
    let paths = if analysis {
        spec.horizon
            .saturating_add(1)
            .saturating_mul(4)
            .saturating_add(n)
            .saturating_mul(k)
            .saturating_mul(k)
    } else {
        0
    };
    check_workspace(fit.saturating_add(schur).saturating_add(paths))?;
    check_names(&spec.names, false)?;
    if x.iter().any(|v| !v.is_finite()) {
        return Err(Error::Validation("VAR observations must be finite".into()));
    }
    Ok(n)
}

const FINITE_ERROR: &str = "VAR result is outside the finite numeric range";

fn singular() -> Error {
    Error::Validation("VAR requires positive definite innovation covariance in series order".into())
}

// Include deterministic and shock terms in the same scaled sum as the
// slopes. Only the final value must be representable in series units.
fn dynamics_sum(pairs: impl Iterator<Item = (f64, f64)> + Clone) -> Result<f64> {
    scaled_dot_pairs(pairs)
        .map_err(|error| Error::Computation(format!("VAR recursion failed: {error}")))
}

pub(crate) fn scaled_innovation_covariance(
    u: &[f64],
    k: usize,
    scales: &[f64],
) -> Result<Vec<f64>> {
    let n = u.len() / k;
    let mut covariance = vec![0.0; k * k];
    for i in 0..k {
        let scale_i = ScaledFloat::new(scales[i]);
        for j in 0..=i {
            let scale_j = ScaledFloat::new(scales[j]);
            // Average in scaled units so summation does not overflow before
            // the ML divisor is applied.
            let cross = neumaier_sum(
                u.chunks_exact(k)
                    .map(|row| (row[i] / scales[i]) * (row[j] / scales[j])),
            )? / n as f64;
            let value = ScaledFloat::new(cross)
                .mul_scaled(scale_i)
                .mul_scaled(scale_j)
                .to_f64()?;
            if i == j && value == 0.0 {
                return Err(Error::Computation(
                    "VAR innovation variance underflowed".into(),
                ));
            }
            covariance[i * k + j] = value;
            covariance[j * k + i] = value;
        }
    }
    Ok(covariance)
}

fn innovation_covariance(y: &[f64], u: &[f64], spec: &VarSpec) -> Result<Vec<f64>> {
    let k = spec.names.len();
    let mut scales = vec![0.0_f64; k];
    for (j, scale) in scales.iter_mut().enumerate() {
        let origin = if spec.intercept { y[j] } else { 0.0 };
        let spread = y
            .chunks_exact(k)
            .map(|row| (row[j] - origin).abs())
            .fold(0.0, f64::max);
        *scale = u
            .chunks_exact(k)
            .map(|row| row[j].abs())
            .fold(0.0, f64::max);
        // Exact recursions can have a residual consisting only of SVD rounding.
        if *scale <= 32.0 * f64::EPSILON * (spec.lags * k + 1) as f64 * spread {
            return Err(singular());
        }
    }
    scaled_innovation_covariance(u, k, &scales)
}

/// Largest modulus of the eigenvalues of a fitted VAR companion.
///
/// # Arguments
///
/// * `beta` - Coefficients in equation order, then intercept if used, then lag blocks.
/// * `covariance` - Positive definite innovation covariance in row-major series order.
/// * `spec` - Series, lag and deterministic term conventions of this system.
pub(crate) fn companion_radius(beta: &[f64], covariance: &[f64], spec: &VarSpec) -> Result<f64> {
    let roots = companion_roots(beta, covariance, spec)?;
    root_radius(&roots)
}

/// Companion eigenvalues in real and imaginary pairs, using the same
/// similarity transformation and Schur solver as the stability test.
///
/// # Arguments
/// * `beta` - Equation-major coefficients with the intercept first if included.
/// * `covariance` - Positive definite row-major innovation covariance.
/// * `spec` - Validated lag order, labels and deterministic terms.
pub(crate) fn companion_roots(
    beta: &[f64],
    covariance: &[f64],
    spec: &VarSpec,
) -> Result<DVector<nalgebra::Complex<f64>>> {
    let k = spec.names.len();
    let width = k * spec.lags;
    let first = usize::from(spec.intercept);
    check_workspace(width.saturating_mul(width).saturating_mul(4))?;
    let mut companion = DMatrix::zeros(width, width);
    // A diagonal similarity in innovation standard deviations reduces
    // sensitivity to differences in the series' measurement units.
    let sd = |j: usize| covariance[j * k + j].sqrt();
    for (i, equation) in beta.chunks_exact(width + first).enumerate() {
        for (j, &slope) in equation[first..].iter().enumerate() {
            let entry = if k == 1 {
                slope
            } else {
                slope * sd(j % k) / sd(i)
            };
            companion[(i, j)] = crate::ensure_finite_computation(entry, FINITE_ERROR)?;
        }
    }
    spectrum(companion, k)
}

/// Companion radius for a scalar autoregression, or zero for an empty model.
///
/// # Arguments
///
/// * `slopes` - Finite autoregressive coefficients in lag order without an
///   intercept. For an MA polynomial with positive signs, negate its slopes.
pub(crate) fn ar_radius(slopes: &[f64]) -> Result<f64> {
    if slopes.is_empty() {
        return Ok(0.0);
    }
    let p = slopes.len();
    check_workspace(p.saturating_mul(p).saturating_mul(4))?;
    let mut companion = DMatrix::zeros(p, p);
    for (j, &slope) in slopes.iter().enumerate() {
        companion[(0, j)] = crate::ensure_finite_computation(slope, FINITE_ERROR)?;
    }
    companion_eigenvalues(companion, 1)
}

/// Compute a system's spectral radius after adding the companion shift rows.
///
/// # Arguments
///
/// * `companion` - Nonempty square matrix of fitted dynamic coefficients.
/// * `k` - Number of top equations. Pass the full dimension for an already complete matrix.
pub(crate) fn companion_eigenvalues(companion: DMatrix<f64>, k: usize) -> Result<f64> {
    root_radius(&spectrum(companion, k)?)
}

fn spectrum(mut companion: DMatrix<f64>, k: usize) -> Result<DVector<nalgebra::Complex<f64>>> {
    let width = companion.nrows();
    for j in k..width {
        companion[(j, j - k)] = 1.0;
    }
    let schur = Schur::try_new(companion, f64::EPSILON, 1000 * width)
        .ok_or_else(|| Error::Computation("VAR companion Schur decomposition failed".into()))?;
    Ok(schur.complex_eigenvalues())
}

fn root_radius(roots: &DVector<nalgebra::Complex<f64>>) -> Result<f64> {
    let mut radius = 0.0_f64;
    for root in roots.iter() {
        radius = radius.max(crate::ensure_finite_computation(
            elementary::hypot(root.re, root.im),
            FINITE_ERROR,
        )?);
    }
    Ok(radius)
}

/// Recur over an initial state with either a specified shock path or zero shocks.
///
/// # Arguments
///
/// * `last` - The last p observed vectors in chronological order.
/// * `beta` - One coefficient row per equation in VAR design order.
/// * `spec` - Validated model specifying the lag count, series and intercept.
/// * `steps` - Number of future observations per series.
/// * `constant` - Include any fitted intercept in each recursion.
/// * `shocks` - Empty or one innovation per future date and series, in that order.
pub(crate) fn forecast_path(
    last: &[f64],
    beta: &[f64],
    spec: &VarSpec,
    steps: usize,
    constant: bool,
    shocks: &[f64],
) -> Result<Vec<f64>> {
    let k = spec.names.len();
    if !shocks.is_empty() && shocks.len() != k * steps {
        return Err(Error::Internal(
            "VAR innovation path has the wrong length".into(),
        ));
    }
    let first = usize::from(spec.intercept);
    let offset = usize::from(spec.intercept && constant);
    if last.len() != spec.lags * k || beta.len() != k * (last.len() + first) {
        return Err(Error::Internal(
            "VAR lag history and coefficient dimensions disagree".into(),
        ));
    }
    let mut path = Vec::with_capacity(last.len() + k * steps);
    path.extend_from_slice(last);
    for step in 0..steps {
        let end = step * k + last.len();
        for equation in beta.chunks_exact(last.len() + first) {
            let state = path[step * k..end].chunks_exact(k).rev().flatten();
            let terms = state.copied().zip(equation[first..].iter().copied());
            let intercept = equation[..offset].iter().map(|&v| (v, 1.0));
            let shock = shocks.get(path.len() - last.len()).map(|&v| (v, 1.0));
            let prediction = dynamics_sum(intercept.chain(terms).chain(shock))?;
            path.push(prediction);
        }
    }
    path.drain(..last.len());
    Ok(path)
}

/// Propagate the supplied contemporaneous impact through horizon H inclusive.
///
/// # Arguments
///
/// * `beta` - Equation rows with an optional intercept then lag-major slope blocks.
/// * `impact` - Square response-by-shock matrix in series units at horizon zero.
/// * `spec` - Validated series order, lag count, intercept convention and horizon.
pub(crate) fn responses(beta: &[f64], impact: &DMatrix<f64>, spec: &VarSpec) -> Result<Vec<f64>> {
    let k = spec.names.len();
    let mut irf = Vec::with_capacity((spec.horizon + 1) * k * k);
    for i in 0..k {
        irf.extend(impact.row(i).iter().copied());
    }
    // R(0) = L and R(h) = sum_l A(l) R(h-l). Every time slice is
    // response-major, with the shock index varying fastest.
    for _ in 1..=spec.horizon {
        propagate(&mut irf, beta, spec, |_, _| (0.0, 1.0))?;
    }
    Ok(irf)
}

// Propagate one k × k block of shock contributions. The historical path
// adds contemporaneous shocks, while a single impulse adds nothing after impact.
fn propagate(
    path: &mut Vec<f64>,
    beta: &[f64],
    spec: &VarSpec,
    direct: impl Fn(usize, usize) -> (f64, f64),
) -> Result<()> {
    let k = spec.names.len();
    let h = path.len() / (k * k);
    let first = usize::from(spec.intercept);
    let active = spec.lags.min(h) * k;
    for (i, equation) in beta.chunks_exact(spec.lags * k + first).enumerate() {
        for shock in 0..k {
            let effects = equation[first..first + active]
                .iter()
                .enumerate()
                .map(|(j, &a)| {
                    let t = h - 1 - j / k;
                    (a, path[(t * k + j % k) * k + shock])
                });
            let value = dynamics_sum(std::iter::once(direct(i, shock)).chain(effects))?;
            path.push(value);
        }
    }
    Ok(())
}

/// Accumulate each shock's contribution to every series at every observation date.
///
/// # Arguments
///
/// * `beta` - Equation rows with an optional intercept then lag-major slope blocks.
/// * `impact` - Square response-by-shock matrix at one standard deviation.
/// * `shocks` - Complete chronological structural innovation rows in standard deviations.
/// * `spec` - Validated system dimensions and intercept convention. The horizon is unused.
pub(crate) fn historical_shocks(
    beta: &[f64],
    impact: &DMatrix<f64>,
    shocks: &[f64],
    spec: &VarSpec,
) -> Result<Vec<f64>> {
    let k = spec.names.len();
    let mut path = Vec::with_capacity(shocks.len() * k);
    for row in shocks.chunks_exact(k) {
        propagate(&mut path, beta, spec, |i, j| (impact[(i, j)], row[j]))?;
    }
    Ok(path)
}

fn forecast_errors(irf: &[f64], covariance: &[f64], spec: &VarSpec) -> Result<Vec<f64>> {
    let k = spec.names.len();
    let mut result = Vec::with_capacity(spec.horizon * k * k);
    result.extend_from_slice(covariance);
    for h in 1..spec.horizon {
        let start = (h - 1) * k * k;
        let block = &irf[h * k * k..(h + 1) * k * k];
        for i in 0..k {
            for j in 0..k {
                let previous = result[start + i * k + j];
                let terms = (0..k).map(|s| (block[i * k + s], block[j * k + s]));
                result.push(dynamics_sum(std::iter::once((previous, 1.0)).chain(terms))?);
            }
        }
    }
    Ok(result)
}

fn exclusion_tests(
    weights: &[f64],
    beta: &[f64],
    covariance: &[f64],
    n: usize,
    spec: &VarSpec,
) -> Result<Vec<GrangerTest>> {
    let k = spec.names.len();
    let p = spec.lags;
    let first = usize::from(spec.intercept);
    let terms = k * p + first;
    let df = n - terms;
    let mut tests = Vec::with_capacity(k * (k - 1));
    for cause in 0..k {
        // For the p restrictions, W maps the outcome to its restricted
        // coefficients. Covariance under the null is sigma² W Wᵀ. Scale
        // each row before constructing the small Wald system.
        let index = |lag: usize| first + lag * k + cause;
        let mut rows = DMatrix::from_fn(p, n, |lag, t| weights[index(lag) * n + t]);
        let scales: Vec<_> = rows.row_iter().map(|row| row.amax()).collect();
        for (mut row, &scale) in rows.row_iter_mut().zip(&scales) {
            if scale == 0.0 {
                return Err(Error::Computation(
                    "Granger restriction has zero coefficient weight".into(),
                ));
            }
            row.unscale_mut(scale);
        }
        let factor = (&rows * rows.transpose())
            .cholesky()
            .ok_or_else(|| Error::Computation("Granger restriction covariance lost rank".into()))?
            .l();
        for (response, equation) in beta.chunks_exact(terms).enumerate() {
            if response == cause {
                continue;
            }
            let sigma = covariance[response * k + response].sqrt() * (n as f64 / df as f64).sqrt();
            let rhs = DVector::from_fn(p, |lag, _| equation[index(lag)] / scales[lag] / sigma);
            let standardized = factor
                .solve_lower_triangular(&rhs)
                .ok_or_else(|| Error::Computation("Granger triangular solve failed".into()))?;
            let statistic = crate::ensure_finite_computation(
                standardized.norm_squared() / p as f64,
                FINITE_ERROR,
            )?;
            tests.push(GrangerTest {
                cause,
                response,
                statistic,
                df_num: p,
                df_den: df,
                p_value: f_survival(statistic, p, df)?,
            });
        }
    }
    Ok(tests)
}

/// Return row-normalized forecast error variance shares for horizons one through H.
///
/// # Arguments
///
/// * `irf` - Raw impulse responses from impact through at least H−1, in order of
///   horizon, response and shock. Exclude cumulation and custom impact scaling.
/// * `spec` - Validated series order and forecast horizon in observation periods.
pub(crate) fn shares(irf: &[f64], spec: &VarSpec) -> Result<Vec<f64>> {
    let k = spec.names.len();
    let mut lengths = vec![0.0_f64; k * k];
    let mut fevd = Vec::with_capacity(spec.horizon * k * k);
    for response in irf.chunks_exact(k * k).take(spec.horizon) {
        // Norms retain small responses and avoid squaring large ones.
        for (norm, &value) in lengths.iter_mut().zip(response) {
            *norm =
                crate::ensure_finite_computation(elementary::hypot(*norm, value), FINITE_ERROR)?;
        }
        for row in lengths.chunks_exact(k) {
            let norm = crate::ensure_finite_computation(
                row.iter().copied().fold(0.0, elementary::hypot),
                FINITE_ERROR,
            )?;
            if norm == 0.0 {
                return Err(singular());
            }
            fevd.extend(row.iter().map(|v| elementary::powi(v / norm, 2)));
        }
    }
    Ok(fevd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forecast_preserves_the_intercept_and_innovation_after_lag_cancellation() -> Result<()> {
        let spec = VarSpec {
            names: vec!["x".into()],
            lags: 2,
            intercept: true,
            horizon: 1,
        };
        let last = [f64::MAX, f64::MAX];
        // The opposing lag products cancel exactly, leaving -7 plus 12.
        let beta = [-7., 2., -2.];
        assert_eq!(forecast_path(&last, &beta, &spec, 1, true, &[12.])?, [5.]);
        assert_eq!(forecast_path(&last, &beta, &spec, 1, false, &[12.])?, [12.]);
        assert!(forecast_path(&last, &beta[..2], &spec, 1, true, &[]).is_err());
        Ok(())
    }

    #[test]
    fn historical_shock_cancels_an_oversized_lag_contribution() -> Result<()> {
        let spec = VarSpec {
            names: vec!["x".into()],
            lags: 1,
            intercept: false,
            horizon: 1,
        };
        // The first shock is exactly half MAX. Both the second shock's
        // impact and the propagated first impact have magnitude twice MAX.
        let shocks = [8.988465674311579e307, -f64::MAX];
        let impact = DMatrix::from_element(1, 1, 2.);
        assert_eq!(
            historical_shocks(&[2.], &impact, &shocks, &spec)?,
            [f64::MAX, 0.]
        );
        Ok(())
    }

    #[test]
    fn reduced_form_validates_the_design_without_reserving_reports() {
        let x = [1., 6., 2., 0., 3., 17., 3., 17., 5., 5., 6., 22., 7., 16.];
        let spec = VarSpec {
            names: vec!["growth".into(), "rate".into()],
            lags: 1,
            intercept: true,
            horizon: usize::MAX,
        };
        // The full report cannot fit. No forecast arrays enter this solve.
        assert!(var(&x, &spec).is_err());
        let (fit, _) = reduced_form(&x, &spec, false).unwrap();
        assert!(fit.granger.is_empty());
        assert!(reduced_form(&[1.; 14], &spec, false).is_err());
    }
}
