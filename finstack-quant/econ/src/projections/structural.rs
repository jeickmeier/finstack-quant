//! Multi-shock local projections, scenario paths, historical contributions and LP-FEVD.
use super::common::{finite, interval, invalid};
use crate::{HacKernel, ProjectionBand, VarSpec, series::correlogram::long_run_sum};
use finstack_quant_core::{
    Result,
    math::{
        stats::{DesignOptions, LeastSquares, PreparedDesign},
        summation::{neumaier_sum, scaled_dot},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A complete chronological series system for [`crate::structural_projection()`].
///
/// With T observations, K series and p lags, supply T by K data and
/// optionally (T − p) by K identified shocks. After lag trimming the
/// observation count must exceed both `bandwidth` and K(p + 1) + 1.
/// Later horizons lose one origin per step and may lack support even
/// when the input passes validation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StructuralProjectionSpec {
    /// Finite observations by series, equally spaced and oldest first.
    pub data: Vec<Vec<f64>>,
    /// One nonblank label per column, unique after trimming. The label
    /// `intercept` is reserved. With recursive identification, changing
    /// the series order can change which shocks drive each response.
    pub names: Vec<String>,
    /// Positive order for the auxiliary VAR and the LP lag controls.
    pub lags: usize,
    /// Last response horizon in periods, including impact at zero.
    pub max_horizon: usize,
    /// Common maximum Bartlett HAC lag in periods. A horizon with no
    /// more usable origins than this lag is unavailable.
    pub bandwidth: usize,
    /// Fractional two-sided coverage strictly between zero and one.
    pub level: f64,
    /// Optional finite historical shock matrix in `names` order. The
    /// first row aligns with `data[lags]`. Supplied shocks enter in their
    /// original units. Omit to derive standardized recursive shocks from
    /// the auxiliary VAR.
    pub shocks: Option<Vec<Vec<f64>>>,
    /// Future shocks in historical shock units, one row per future step
    /// from 1 through `max_horizon + 1`, in `names` order. Omit to retain
    /// direct forecasts. Supplying even an all-zero path requests convolution
    /// and requires every impulse through the step to be available.
    pub scenario: Option<Vec<Vec<f64>>>,
}

/// A single horizon in a multi-shock projection.
///
/// Each matrix has one row per response and one column per shock. If
/// the regression fails, `rows` still identifies potential origins and
/// `unavailable` explains the empty matrices. Variance share failures are
/// recorded separately by cell and can affect just the corrected share.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectionImpulse {
    /// Response lag, starting with zero for immediate impact.
    pub horizon: usize,
    /// Original zero-based data rows after lag and horizon trimming, earliest first.
    pub rows: Vec<usize>,
    /// Responses in outcome units per unit shock, by series then shock.
    pub response: Vec<Vec<f64>>,
    /// Conditional HAC errors in response by shock order.
    pub std_errors: Vec<Vec<f64>>,
    /// Pointwise normal intervals conditional on the supplied or estimated shocks.
    pub pointwise: Vec<Vec<ProjectionBand>>,
    /// Unadjusted R-squared of direct forecast errors on shock paths, by response and shock.
    pub fevd: Vec<Vec<Option<f64>>>,
    /// Delete-one bias-corrected variance shares, unconstrained and not normalized across shocks.
    pub corrected_fevd: Vec<Vec<Option<f64>>>,
    /// Reason for each unavailable variance share, including unsupported deletions.
    pub fevd_unavailable: Vec<Vec<Option<String>>>,
    /// Reason for an unsupported regression. Matrices are then empty.
    pub unavailable: Option<String>,
}

/// Structural response system including direct forecasts and a finite response history.
///
/// Index h identifies the response h periods after impact and the direct
/// forecast for step h + 1. Historical contributions begin at the first
/// retained date and use only supported impulses with observed shocks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StructuralProjectionFit {
    /// Input labels in response and shock order.
    pub names: Vec<String>,
    /// True when the fit identifies the innovations by recursive VAR decomposition.
    pub recursive: bool,
    /// Shock observations after the first lag block, by date then shock.
    pub shocks: Vec<Vec<f64>>,
    /// Ordered horizons starting at zero, with contribution and inference matrices.
    pub impulses: Vec<ProjectionImpulse>,
    /// Zero-shock direct forecasts in data units, by future step then series.
    /// Impact regression forecasts step one. Unsupported steps are absent.
    pub forecasts: Vec<Option<Vec<f64>>>,
    /// Direct forecasts unchanged when `scenario` is absent. With a supplied
    /// path, element h adds the responses at lags 0 through h to shocks
    /// at path indices h back to 0. It is `None` if the direct forecast or
    /// any required impulse is missing, even for zero future shocks.
    pub scenario_forecasts: Vec<Option<Vec<f64>>>,
    /// Finite distributed-lag contributions by retained date, series and shock.
    pub history: Vec<Vec<Vec<f64>>>,
    /// Actual observations less the identified contributions, by retained date and series.
    /// Includes presample history, omitted horizons, controls and unexplained variation.
    pub remainder: Vec<Vec<f64>>,
}

fn matrix(rows: &[Vec<f64>], n: usize, k: usize) -> Result<()> {
    if rows.len() != n || rows.iter().any(|row| row.len() != k) {
        return Err(invalid(
            "structural projection requires aligned rectangular data and shock paths",
        ));
    }
    crate::check_finite(rows.iter().flatten())
}

fn validate(spec: &StructuralProjectionSpec) -> Result<usize> {
    let k = spec.names.len();
    let n = spec.data.len().saturating_sub(spec.lags);
    if k == 0
        || spec.lags == 0
        || n <= spec.bandwidth
        || n <= k
            .saturating_mul(spec.lags.saturating_add(1))
            .saturating_add(1)
    {
        return Err(invalid(
            "structural projection requires positive lags and enough complete origins",
        ));
    }
    crate::check_names(&spec.names, true)?;
    crate::check_level(spec.level)?;
    let count = spec
        .max_horizon
        .checked_add(1)
        .ok_or_else(|| invalid("projection horizon overflow"))?;
    let cols = spec.lags * k + k + 1;
    let width = cols.saturating_add(count.min(n));
    let cells = n.saturating_add(count).saturating_mul(k.saturating_pow(2));
    crate::check_workspace(
        cells
            .saturating_mul(20)
            .saturating_add(n.saturating_mul(width).saturating_mul(24)),
    )?;
    let steps = n
        .saturating_mul(count.min(n))
        .saturating_mul(k.saturating_pow(2));
    crate::check_work(
        steps.saturating_mul(width.saturating_pow(2).saturating_add(spec.bandwidth + 1)),
        "structural projection system",
    )?;
    matrix(&spec.data, spec.data.len(), k)?;
    if let Some(shocks) = &spec.shocks {
        matrix(shocks, n, k)?;
    }
    if let Some(path) = &spec.scenario {
        matrix(path, count, k)?;
    }
    Ok(n)
}

// A supported full-sample share can still have an unidentified correction.
fn shares(
    lags: &[f64],
    width: usize,
    base: &LeastSquares,
    shocks: &[Vec<f64>],
    j: usize,
    h: usize,
) -> Result<(f64, Result<f64>)> {
    let e = base.residuals();
    let n = e.len();
    let q = h + 1;
    if n <= q + 1 {
        return Err(invalid(
            "insufficient support for a forecast-error regression",
        ));
    }
    let mut path = Vec::with_capacity(n * q);
    for i in 0..n {
        path.extend(shocks[i..i + q].iter().map(|row| row[j]));
    }
    let design = PreparedDesign::new(&path, n, q, None, DesignOptions::core_ols(true))?;
    let model = design.solve(e)?;
    let residual = model.residuals();
    let rss = scaled_dot(residual, residual)?;
    let total = scaled_dot(e, e)?;
    if total <= 0. {
        return Err(invalid("zero forecast-error variance"));
    }
    let raw = finite(1. - rss / total)?;
    let corrected = if n <= width + 2 || n <= q + 2 {
        Err(invalid("insufficient support for FEVD deletions"))
    } else {
        jackknife(lags, width, base, &design, &model, raw)
    };
    Ok((raw, corrected))
}

// Invert a single row deletion algebraically in both regressions. With
// baseline residual e and hat matrix P, deletion i changes e to
// e + P[:,i] e_i/(1-P_ii) on the retained rows. Residualize the baseline
// design on the shock matrix once to evaluate all deleted RSS values.
fn jackknife(
    lags: &[f64],
    width: usize,
    base: &LeastSquares,
    design: &PreparedDesign,
    model: &LeastSquares,
    raw: f64,
) -> Result<f64> {
    let e = base.residuals();
    let n = e.len();
    let residual = model.residuals();
    let total = scaled_dot(e, e)?;
    let rss = scaled_dot(residual, residual)?;
    let p = base.leverage();
    let z = model.leverage();
    let map = base.coefficient_weights()?;
    let mut orthogonal = Vec::with_capacity(width);
    for column in crate::panel::columns_of(lags, width) {
        orthogonal.push(design.project_residuals(&column)?.residuals);
    }
    let mut cross = vec![0.; width];
    let mut gram = vec![0.; width * width];
    for (u, x) in orthogonal.iter().enumerate() {
        cross[u] = scaled_dot(x, residual)?;
        for (v, y) in orthogonal.iter().enumerate() {
            gram[u * width + v] = scaled_dot(x, y)?;
        }
    }
    let mut deletions = Vec::with_capacity(n);
    let tol = 64. * f64::EPSILON * n as f64;
    let mut change = vec![0.; width];
    for i in 0..n {
        if 1. - p[i] <= tol || 1. - z[i] <= tol {
            return Err(invalid("deleting one origin loses FEVD rank"));
        }
        let delta = e[i] / (1. - p[i]);
        let denominator = total - delta * e[i];
        if denominator <= tol * total {
            return Err(invalid(
                "deleting one origin loses forecast-error variation",
            ));
        }
        for (u, c) in change.iter_mut().enumerate() {
            *c = delta * map[(u + 1) * n + i];
        }
        let mut sum = rss + 2. * scaled_dot(&change, &cross)?;
        let mut omitted = residual[i];
        for (u, &c) in change.iter().enumerate() {
            sum += c * scaled_dot(&gram[u * width..(u + 1) * width], &change)?;
            omitted += c * orthogonal[u][i];
        }
        let deleted = sum - omitted * omitted / (1. - z[i]);
        deletions.push(finite(1. - deleted / denominator)?);
    }
    let average = neumaier_sum(deletions)? / n as f64;
    finite(raw + (n - 1) as f64 * (raw - average))
}

fn horizon(
    spec: &StructuralProjectionSpec,
    shocks: &[Vec<f64>],
    lags: &[f64],
    h: usize,
    critical: f64,
) -> Result<(ProjectionImpulse, Vec<f64>)> {
    let k = spec.names.len();
    let width = k * spec.lags;
    let n = shocks.len().saturating_sub(h);
    if n <= width + k + 1 || n <= spec.bandwidth {
        return Err(invalid("insufficient origins for this structural horizon"));
    }
    let forecast_lags = &lags[shocks.len() * width..];
    let lags = &lags[..n * width];
    let mut design = Vec::with_capacity(n * (width + k));
    for (i, shock) in shocks[..n].iter().enumerate() {
        design.extend_from_slice(&lags[i * width..(i + 1) * width]);
        design.extend_from_slice(shock);
    }
    let dates: Vec<_> = (0..n as i64).collect();
    let mut result = ProjectionImpulse::empty(h, shocks.len(), spec.lags);
    let mut forecasts = Vec::with_capacity(k);
    let restricted = PreparedDesign::new(lags, n, width, None, DesignOptions::core_ols(true))?;
    let unrestricted =
        PreparedDesign::new(&design, n, width + k, None, DesignOptions::core_ols(true))?;
    for series in 0..k {
        let y: Vec<_> = spec.data[spec.lags + h..]
            .iter()
            .map(|row| row[series])
            .collect();
        let base = restricted.solve(&y)?;
        let fit = unrestricted.solve(&y)?;
        let coefficients = fit.coefficients();
        forecasts.push(finite(
            coefficients[0] + scaled_dot(forecast_lags, &coefficients[1..=width])?,
        )?);
        result.response.push(coefficients[width + 1..].to_vec());
        let mut errors = Vec::with_capacity(k);
        let mut bands = Vec::with_capacity(k);
        let mut raw = Vec::with_capacity(k);
        let mut adjusted = Vec::with_capacity(k);
        let mut reasons = Vec::with_capacity(k);
        for j in 0..k {
            let mut scores = fit.coefficient_weight_column(width + 1 + j)?;
            for (score, r) in scores.iter_mut().zip(fit.residuals()) {
                *score *= r;
            }
            let covariance = long_run_sum(
                &dates,
                &[&scores],
                spec.bandwidth,
                HacKernel::Bartlett,
                false,
            )?;
            let se = finite(covariance[0][0].sqrt())?;
            errors.push(se);
            bands.push(interval(coefficients[width + 1 + j], se, critical)?);
            let variance =
                if crate::regression::linear::negligible_residual(base.residuals(), &y, true) {
                    Err(invalid("unresolved forecast-error variation"))
                } else {
                    shares(lags, width, &base, shocks, j, h)
                };
            match variance {
                Ok((share, Ok(corrected))) => {
                    raw.push(Some(share));
                    adjusted.push(Some(corrected));
                    reasons.push(None);
                }
                Ok((share, Err(e))) => {
                    raw.push(Some(share));
                    adjusted.push(None);
                    reasons.push(Some(e.to_string()));
                }
                Err(e) => {
                    raw.push(None);
                    adjusted.push(None);
                    reasons.push(Some(e.to_string()));
                }
            }
        }
        result.std_errors.push(errors);
        result.pointwise.push(bands);
        result.fevd.push(raw);
        result.corrected_fevd.push(adjusted);
        result.fevd_unavailable.push(reasons);
    }
    Ok((result, forecasts))
}

impl ProjectionImpulse {
    fn empty(horizon: usize, n: usize, lags: usize) -> Self {
        Self {
            horizon,
            rows: (lags..lags + n.saturating_sub(horizon)).collect(),
            response: vec![],
            std_errors: vec![],
            pointwise: vec![],
            fevd: vec![],
            corrected_fevd: vec![],
            fevd_unavailable: vec![],
            unavailable: None,
        }
    }
}

/// Estimate a full impulse system by horizon-specific regressions on current
/// structural shocks, lagged outcomes and a constant. For each response,
/// regress its direct forecast errors on the contemporaneous through future
/// path of one shock at a time. Bias correction uses a fixed-design delete-one
/// jackknife refitting both regressions. It holds the shock extraction fixed.
///
/// # References
///
/// Gorodnichenko and Lee (2020), [Forecast Error Variance Decompositions with Local Projections](https://doi.org/10.1080/07350015.2019.1610661).
/// Here the correction leaves the shock identification fixed and does not
/// force the individual shares to sum to one.
///
/// # Arguments
///
/// * `spec` - A [`crate::StructuralProjectionSpec`] with a finite T by K
///   matrix of consecutive observations, oldest first, and K series names
///   in column order. With positive lag count p, supply T − p rows of K
///   identified shocks aligned to the observations after lag trimming, or
///   omit them for recursive identification in name order. Specify the
///   maximum response horizon H and common Bartlett lag in periods, and
///   coverage in (0, 1). An optional scenario contains H + 1 rows of K
///   shocks in historical shock units, starting one period after the data.
///
/// # Returns
///
/// One impulse record and one optional direct and scenario forecast per
/// horizon from zero through the requested maximum. Omit the path to copy
/// the direct forecasts. An explicit path requires all intermediate responses.
/// Inspect [`crate::ProjectionImpulse`] for unsupported regressions or variance
/// shares. The historical remainder retains unexplained and omitted effects.
///
/// # Errors
///
/// Rejects misaligned data, singular recursive systems, invalid settings,
/// arithmetic failure in history or scenario accumulation and excessive work.
/// Unsupported horizon regressions
/// and variance decompositions include individual failure reasons.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{StructuralProjectionSpec, structural_projection};
///
/// let fit = structural_projection(&StructuralProjectionSpec {
///     data: vec![vec![1.], vec![0.], vec![-1.], vec![2.], vec![1.], vec![3.]],
///     names: vec!["output".into()], lags: 1, max_horizon: 2,
///     bandwidth: 0, level: 0.9,
///     shocks: Some(vec![vec![1.], vec![2.], vec![0.], vec![-1.], vec![3.]]),
///     scenario: None,
/// })?;
/// assert_eq!(fit.forecasts, fit.scenario_forecasts);
/// // The final horizon has only three origins for three coefficients.
/// assert!(fit.impulses[2].unavailable.is_some());
/// assert!(fit.forecasts[2].is_none());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
pub fn structural_projection(spec: &StructuralProjectionSpec) -> Result<StructuralProjectionFit> {
    let n = validate(spec)?;
    let critical = crate::normal_critical(spec.level)?;
    let k = spec.names.len();
    let observations: Vec<_> = spec.data.iter().flatten().copied().collect();
    let auxiliary = VarSpec {
        names: spec.names.clone(),
        lags: spec.lags,
        intercept: true,
        horizon: 1,
    };
    let shocks = if let Some(values) = &spec.shocks {
        values.clone()
    } else {
        let model = crate::var(&observations, &auxiliary)?;
        model.shocks.chunks_exact(k).map(<[f64]>::to_vec).collect()
    };
    // Include the final observed lag block for the direct forecast origin.
    let lags = crate::series::var::lag_design(&observations, &auxiliary, n + 1);
    let mut impulses = Vec::new();
    let mut forecasts = Vec::new();
    let mut scenario_forecasts = Vec::new();
    let mut history = vec![vec![vec![0.; k]; k]; n];
    let mut remainder = spec.data[spec.lags..].to_vec();
    for h in 0..=spec.max_horizon {
        let (result, forecast) = match horizon(spec, &shocks, &lags, h, critical) {
            Ok((result, forecast)) => (result, Some(forecast)),
            Err(error) => {
                let mut result = ProjectionImpulse::empty(h, n, spec.lags);
                result.unavailable = Some(error.to_string());
                (result, None)
            }
        };
        for (origin, shock) in shocks.iter().take(n.saturating_sub(h)).enumerate() {
            let t = origin + h;
            for (i, response) in result.response.iter().enumerate() {
                for (j, (&b, &s)) in response.iter().zip(shock).enumerate() {
                    history[t][i][j] = finite(b.mul_add(s, history[t][i][j]))?;
                    remainder[t][i] = finite((-b).mul_add(s, remainder[t][i]))?;
                }
            }
        }
        impulses.push(result);
        let mut scenario = forecast.clone();
        if let (Some(path), Some(values)) = (&spec.scenario, &mut scenario) {
            for (lag, impulse) in impulses.iter().enumerate() {
                if impulse.unavailable.is_some() {
                    scenario = None;
                    break;
                }
                for (v, response) in values.iter_mut().zip(&impulse.response) {
                    *v = finite(*v + scaled_dot(response, &path[h - lag])?)?;
                }
            }
        }
        forecasts.push(forecast);
        scenario_forecasts.push(scenario);
    }
    Ok(StructuralProjectionFit {
        names: spec.names.clone(),
        recursive: spec.shocks.is_none(),
        shocks,
        impulses,
        forecasts,
        scenario_forecasts,
        history,
        remainder,
    })
}
