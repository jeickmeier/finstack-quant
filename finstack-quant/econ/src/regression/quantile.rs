//! Linear conditional quantiles via the sparse dual of the check-loss problem.

use crate::{
    BootstrapFit, BootstrapSpec, check_names, check_workspace, regression, regression::bootstrap,
};
use clarabel::{
    algebra::CscMatrix,
    solver::{DefaultSettingsBuilder, DefaultSolver, IPSolver, SolverStatus, SupportedConeT},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        stats::{DesignOptions, PreparedDesign, median},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const CHECK_TOLERANCE: f64 = 1e-8;

/// Linear conditional quantiles on a common estimation sample.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantileSpec {
    /// Unique slope labels in predictor order, excluding the implicit intercept.
    pub names: Vec<String>,
    /// Estimate a separate constant for each probability.
    pub intercept: bool,
    /// Strictly increasing probabilities in (0, 1). Supply 0.5 for the median.
    pub quantiles: Vec<f64>,
    /// Optional paired resampling of rows or entire clusters, shared across quantiles.
    pub bootstrap: Option<BootstrapSpec>,
}

/// Results ordered by increasing requested probability. Fits are unconstrained across quantiles.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantileFit {
    /// Coefficient labels, starting with "intercept" when a constant was fitted.
    pub names: Vec<String>,
    /// Whether each coefficient vector includes a leading constant.
    pub intercept: bool,
    /// Probability associated with each row of coefficients and fitted values.
    pub quantiles: Vec<f64>,
    /// Coefficients in original units, by quantile then term.
    pub coefficients: Vec<Vec<f64>>,
    /// Conditional quantiles in response units, by quantile then training observation.
    pub fitted: Vec<Vec<f64>>,
    /// Observed minus fitted responses, by quantile then training observation.
    pub residuals: Vec<Vec<f64>>,
    /// Number of observations used for every fit.
    pub n_obs: usize,
    /// Total adjacent quantile inversions over the fitted observations, excluding numerical ties.
    pub crossings: usize,
    /// Summed asymmetric absolute losses in original response units, one per quantile.
    pub objectives: Vec<f64>,
    /// Interior point iterations in quantile order, zero for exact intercept-only fits.
    pub iterations: Vec<u32>,
    /// Absolute difference between the realized loss and its dual bound, in response units.
    pub duality_gaps: Vec<f64>,
    /// Largest normalized constraint violation per quantile, including the residual decomposition.
    pub feasibility: Vec<f64>,
    /// Optional bootstrap summaries flattened in quantile-major, then coefficient order.
    pub uncertainty: Option<BootstrapFit>,
}

/// Predicted conditional quantiles without rearrangement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantilePrediction {
    /// Responses in original units, by quantile then new observation.
    pub predictions: Vec<Vec<f64>>,
    /// Adjacent inversions summed over observations, excluding numerical ties.
    pub crossings: usize,
}

fn check_quantiles(probabilities: &[f64]) -> Result<()> {
    if probabilities.is_empty()
        || probabilities.iter().any(|&p| !(0.0 < p && p < 1.0))
        || probabilities.windows(2).any(|w| w[1] <= w[0])
    {
        return Err(Error::Validation(
            "quantiles must be strictly increasing probabilities between zero and one".into(),
        ));
    }
    Ok(())
}

fn check_loss(residuals: &[f64], tau: f64) -> Result<f64> {
    neumaier_sum(
        residuals
            .iter()
            .map(|&e| if e >= 0.0 { tau * e } else { (tau - 1.0) * e }),
    )
}

// With just a constant the solution is an order statistic. If the minimizers
// span an interval, choose its midpoint. Sorting in original units preserves
// distinctions between small values even with an arbitrarily large outlier.
fn empirical(y: &[f64], fit: &mut QuantileFit) -> Result<()> {
    let mut sorted = y.to_vec();
    sorted.sort_unstable_by(f64::total_cmp);
    for &tau in &fit.quantiles {
        let index = tau * y.len() as f64;
        let rounded = index.round();
        let nearest = rounded as usize;
        let estimate = if nearest > 0
            && nearest < y.len()
            && (index - rounded).abs() <= 16.0 * f64::EPSILON * rounded
        {
            sorted[nearest - 1].midpoint(sorted[nearest])
        } else {
            sorted[(index.floor() as usize).min(y.len() - 1)]
        };
        let residuals: Vec<_> = y.iter().map(|v| v - estimate).collect();
        fit.objectives.push(check_loss(&residuals, tau)?);
        fit.coefficients.push(vec![estimate]);
        fit.fitted.push(vec![estimate; y.len()]);
        fit.residuals.push(residuals);
        fit.iterations.push(0);
        fit.duality_gaps.push(0.0);
        fit.feasibility.push(0.0);
    }
    Ok(())
}

fn empirical_coefficients(y: &[f64], quantiles: &[f64]) -> Vec<f64> {
    let mut sorted = y.to_vec();
    sorted.sort_unstable_by(f64::total_cmp);
    quantiles
        .iter()
        .map(|&tau| {
            let index = tau * y.len() as f64;
            let rounded = index.round();
            let nearest = rounded as usize;
            if nearest > 0
                && nearest < y.len()
                && (index - rounded).abs() <= 16.0 * f64::EPSILON * rounded
            {
                sorted[nearest - 1].midpoint(sorted[nearest])
            } else {
                sorted[(index.floor() as usize).min(y.len() - 1)]
            }
        })
        .collect()
}

// With an intercept, centring also keeps the solver tolerance independent of
// a large common offset. Through-origin models only permit rescaling.
struct Scale {
    origin: f64,
    span: f64,
}

impl Scale {
    fn new(values: impl Iterator<Item = f64>, center: bool) -> Self {
        let (lo, hi) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        });
        let origin = if center { lo.midpoint(hi) } else { 0.0 };
        let span = (hi - origin).max(origin - lo);
        Self {
            origin,
            span: if span == 0.0 { 1.0 } else { span },
        }
    }

    fn normalize(&self, value: f64) -> f64 {
        (value - self.origin) / self.span
    }
}

// Minimize -y'a subject to X'a = 0 and tau - 1 <= a <= tau. The
// multipliers for the equalities are the regression coefficients, and the
// two sets of bound multipliers are positive and negative residual parts.
// This needs n variables and at most n*(k+2) stored matrix entries.
struct Problem {
    constraints: CscMatrix<f64>,
    objective: Vec<f64>,
    predictors: Vec<Scale>,
    response: Scale,
    center: f64,
    typical: f64,
}

impl Problem {
    fn new(rows: &[f64], y: &[f64], k: usize, intercept: bool) -> Result<Self> {
        let n = y.len();
        let predictors: Vec<_> = (0..k)
            .map(|j| Scale::new(rows.chunks_exact(k).map(|row| row[j]), intercept && j != 0))
            .collect();
        let response = Scale::new(y.iter().copied(), intercept);
        let center = if intercept {
            median(y)?.unwrap_or(0.0)
        } else {
            0.0
        };
        let magnitudes: Vec<_> = y.iter().map(|v| (v - center).abs()).collect();
        let typical = median(&magnitudes)?
            .filter(|v| *v > 0.0)
            .unwrap_or_else(|| {
                magnitudes
                    .into_iter()
                    .filter(|v| *v > 0.0)
                    .reduce(f64::min)
                    .unwrap_or(1.0)
            });
        let objective = y.iter().map(|&v| -response.normalize(v)).collect();
        let mut ptr = Vec::with_capacity(n + 1);
        let mut index = Vec::with_capacity(n * (k + 2));
        let mut values = Vec::with_capacity(n * (k + 2));
        let mut scaled = Vec::with_capacity(n * k);
        ptr.push(0);
        for (i, row) in rows.chunks_exact(k).enumerate() {
            for (j, (&v, scale)) in row.iter().zip(&predictors).enumerate() {
                let x = scale.normalize(v);
                scaled.push(x);
                if x != 0.0 {
                    index.push(j);
                    values.push(x);
                }
            }
            index.extend([k + i, k + n + i]);
            values.extend([1.0, -1.0]);
            ptr.push(values.len());
        }
        // Apply Core's full-rank policy independently of the response.
        PreparedDesign::new(&scaled, n, k, None, DesignOptions::core_ols(false))?;
        Ok(Self {
            constraints: CscMatrix::new(k + 2 * n, n, ptr, index, values),
            objective,
            predictors,
            response,
            center,
            typical,
        })
    }

    fn coefficients(&self, beta: &[f64], intercept: bool) -> Result<Vec<f64>> {
        let mut coefficients: Vec<_> = beta
            .iter()
            .zip(&self.predictors)
            .map(|(&b, scale)| b * self.response.span / scale.span)
            .collect();
        if intercept {
            let adjustment = coefficients
                .iter()
                .zip(&self.predictors)
                .skip(1)
                .map(|(b, scale)| -b * scale.origin);
            coefficients[0] = neumaier_sum(
                [coefficients[0], self.response.origin]
                    .into_iter()
                    .chain(adjustment),
            )?;
        }
        if coefficients.iter().any(|v| !v.is_finite()) {
            return Err(Error::Internal(
                "quantile coefficients exceed finite range".into(),
            ));
        }
        Ok(coefficients)
    }

    fn solve_coefficients(
        &self,
        tau: f64,
        rows: &[f64],
        y: &[f64],
        intercept: bool,
    ) -> Result<SolvedQuantile> {
        let n = y.len();
        let k = self.predictors.len();
        let mut bounds = vec![0.0; k];
        bounds.resize(k + n, tau);
        bounds.resize(k + 2 * n, 1.0 - tau);
        let cones = [
            SupportedConeT::ZeroConeT(k),
            SupportedConeT::NonnegativeConeT(2 * n),
        ];
        let tol = 1e-11_f64.min(1e-3 * tau.min(1.0 - tau));
        let settings = DefaultSettingsBuilder::default()
            .verbose(false)
            .tol_gap_abs(tol)
            .tol_gap_rel(tol)
            .tol_feas(tol)
            .build()
            .map_err(|e| Error::Internal(format!("invalid quantile solver settings: {e}")))?;
        let mut solver = DefaultSolver::new(
            &CscMatrix::zeros((n, n)),
            &self.objective,
            &self.constraints,
            &bounds,
            &cones,
            settings,
        )
        .map_err(|e| Error::Internal(format!("quantile solver initialization failed: {e}")))?;
        solver.solve();
        let result = &solver.solution;
        if result.status != SolverStatus::Solved
            || result.x.iter().chain(&result.z).any(|x| !x.is_finite())
            || ![
                result.r_prim,
                result.r_dual,
                result.obj_val,
                result.obj_val_dual,
            ]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err(Error::Internal(format!(
                "quantile {tau} has no finite optimum ({:?})",
                result.status
            )));
        }

        let beta = self.coefficients(&result.z[..k], intercept)?;
        let fitted = regression::fitted(rows, &beta)?;
        let mut residuals = Vec::with_capacity(n);
        let mut feasibility = result.r_prim.max(result.r_dual);
        for (i, &prediction) in fitted.iter().enumerate() {
            let residual = y[i] - prediction;
            // Complementarity in local shifted response units so neither a large
            // shared offset nor a single huge outlier masks a wrong quantile.
            let bound = if residual >= 0.0 { tau } else { tau - 1.0 };
            let slack = (residual * (result.x[i] - bound)).abs();
            let scale = (y[i] - self.center).abs().max(self.typical);
            if slack > CHECK_TOLERANCE * scale {
                return Err(Error::Internal(format!(
                    "quantile {tau} has unresolved complementary slackness at row {i}"
                )));
            }
            let positive = result.z[k + i];
            let negative = result.z[k + n + i];
            feasibility = feasibility
                .max(-positive)
                .max(-negative)
                .max(result.x[i] - tau)
                .max(tau - 1.0 - result.x[i])
                .max((residual / self.response.span - (positive - negative)).abs());
            residuals.push(residual);
        }
        let loss = check_loss(&residuals, tau)?;
        let normalized = loss / self.response.span;
        let gap = (normalized + result.obj_val).abs();
        let objective_error = gap.max((normalized + result.obj_val_dual).abs());
        if !objective_error.is_finite()
            || objective_error > CHECK_TOLERANCE * (1.0 + normalized)
            || feasibility > CHECK_TOLERANCE
            || !(gap * self.response.span).is_finite()
        {
            return Err(Error::Internal(format!(
                "quantile {tau} failed feasibility or duality checks"
            )));
        }
        Ok(SolvedQuantile {
            beta,
            fitted,
            residuals,
            iterations: result.iterations,
            loss,
            duality_gap: gap * self.response.span,
            feasibility,
        })
    }

    fn solve(&self, tau: f64, rows: &[f64], y: &[f64], fit: &mut QuantileFit) -> Result<()> {
        let solved = self.solve_coefficients(tau, rows, y, fit.intercept)?;
        fit.coefficients.push(solved.beta);
        fit.fitted.push(solved.fitted);
        fit.residuals.push(solved.residuals);
        fit.iterations.push(solved.iterations);
        fit.objectives.push(solved.loss);
        fit.duality_gaps.push(solved.duality_gap);
        fit.feasibility.push(solved.feasibility);
        Ok(())
    }
}

struct SolvedQuantile {
    beta: Vec<f64>,
    fitted: Vec<f64>,
    residuals: Vec<f64>,
    iterations: u32,
    loss: f64,
    duality_gap: f64,
    feasibility: f64,
}

// The training residual scale is invariant to translations of the response.
// Also allow rounding error from representing the two predictions at their levels.
fn crossings(values: &[Vec<f64>], fit: &QuantileFit) -> Result<usize> {
    let errors = fit
        .residuals
        .get(values.len() / 2)
        .filter(|r| !r.is_empty() && r.len() == fit.n_obs)
        .ok_or_else(|| Error::Validation("missing quantile residuals for crossing check".into()))?;
    check_workspace(errors.len().saturating_mul(3))?;
    let tolerance = CHECK_TOLERANCE
        * median(&errors.iter().map(|v| v.abs()).collect::<Vec<_>>())?
            .ok_or_else(|| Error::Validation("invalid quantile residuals".into()))?;
    Ok(values
        .windows(2)
        .map(|pair| {
            pair[0]
                .iter()
                .zip(&pair[1])
                .filter(|&(&lo, &hi)| {
                    lo - hi > tolerance + 32.0 * f64::EPSILON * lo.abs().max(hi.abs())
                })
                .count()
        })
        .sum())
}

// Budget sparse solver factors, work vectors and all returned quantile rows.
fn workspace_per_row(k: usize, n_quantiles: usize) -> usize {
    k.saturating_mul(32)
        .saturating_add(256)
        .saturating_add(8usize.saturating_mul(n_quantiles))
}

fn estimate(x: &[f64], y: &[f64], spec: &QuantileSpec) -> Result<QuantileFit> {
    let n = y.len();
    let width = spec.names.len();
    let k = width + usize::from(spec.intercept);
    if k == 0 || n <= k || y.iter().any(|v| !v.is_finite()) {
        return Err(Error::Validation(
            "quantile regression needs at least one term and more finite outcomes than coefficients".into(),
        ));
    }
    check_workspace(n.saturating_mul(workspace_per_row(k, spec.quantiles.len())))?;
    let rows = regression::design(x, n, width, spec.intercept)?;
    let mut fit = QuantileFit {
        names: crate::with_intercept_name(&spec.names, spec.intercept),
        intercept: spec.intercept,
        quantiles: spec.quantiles.clone(),
        coefficients: vec![],
        fitted: vec![],
        residuals: vec![],
        n_obs: n,
        crossings: 0,
        objectives: vec![],
        iterations: vec![],
        duality_gaps: vec![],
        feasibility: vec![],
        uncertainty: None,
    };
    if width == 0 {
        empirical(y, &mut fit)?;
    } else {
        let problem = Problem::new(&rows, y, k, spec.intercept)?;
        for &tau in &spec.quantiles {
            problem.solve(tau, &rows, y, &mut fit)?;
        }
    }
    fit.crossings = crossings(&fit.fitted, &fit)?;
    Ok(fit)
}

fn estimate_coefficients(
    x: &[f64],
    y: &[f64],
    spec: &QuantileSpec,
    storage: &mut Vec<f64>,
) -> Result<Vec<f64>> {
    let n = y.len();
    let width = spec.names.len();
    let k = width + usize::from(spec.intercept);
    if k == 0 || n <= k || y.iter().any(|v| !v.is_finite()) {
        return Err(Error::Validation(
            "quantile regression needs at least one term and more finite outcomes than coefficients".into(),
        ));
    }
    check_workspace(n.saturating_mul(workspace_per_row(k, spec.quantiles.len())))?;
    let rows = regression::design::design_into(x, n, width, spec.intercept, storage)?;
    if width == 0 {
        return Ok(empirical_coefficients(y, &spec.quantiles));
    }
    let problem = Problem::new(rows, y, k, spec.intercept)?;
    let mut flat = Vec::with_capacity(k * spec.quantiles.len());
    for &tau in &spec.quantiles {
        let beta = problem
            .solve_coefficients(tau, rows, y, spec.intercept)?
            .beta;
        flat.extend(beta);
    }
    Ok(flat)
}

/// Fit conditional quantiles by minimizing summed asymmetric absolute deviations.
///
/// An intercept-only fit uses exact order statistics and the midpoint of any
/// interval of minimizers. Other fits use a sparse linear program and return
/// one optimal coefficient vector when the minimizing set is nonunique.
///
/// # Arguments
/// * `x` - Finite row-major training predictors, one column per slope label. Omit
///   the constant and pass an empty slice for an intercept-only model.
/// * `y` - Finite responses in row order. The number of observations must exceed
///   the coefficient count and the design must have full column rank.
/// * `spec` - Ordered labels, intercept choice, increasing probabilities in (0, 1)
///   and optional independent-row or cluster pairs bootstrap settings.
///
/// # Errors
/// Rejects invalid data, rank deficiency, excessive workspaces and invalid bootstrap
/// settings. Returns a calculation error for a failed or numerically unresolved solve.
pub fn quantile(x: &[f64], y: &[f64], spec: &QuantileSpec) -> Result<QuantileFit> {
    check_names(&spec.names, spec.intercept)?;
    check_quantiles(&spec.quantiles)?;
    let mut fit = estimate(x, y, spec)?;
    if let Some(settings) = &spec.bootstrap {
        let mut storage = Vec::new();
        fit.uncertainty = Some(bootstrap::bootstrap(
            x,
            y,
            spec.names.len(),
            settings,
            fit.names.len() * fit.quantiles.len(),
            workspace_per_row(fit.names.len(), fit.quantiles.len()),
            |sample, outcomes| estimate_coefficients(sample, outcomes, spec, &mut storage),
        )?);
    }
    Ok(fit)
}

/// Predict conditional quantiles in the fitted order and count adjacent inversions.
///
/// # Arguments
/// * `fit` - Stored [`quantile`] result, preserving term and probability order.
/// * `x` - Finite row-major predictors in the training units. For a constant-only
///   fit an empty slice requests one prediction at each probability.
/// * `names` - Training predictor labels in exact column order, excluding the constant.
///
/// # Errors
/// Rejects malformed coefficient axes, incompatible labels, incomplete or nonfinite
/// rows and predictions outside finite range.
pub fn predict_quantile(
    fit: &QuantileFit,
    x: &[f64],
    names: &[String],
) -> Result<QuantilePrediction> {
    check_quantiles(&fit.quantiles)?;
    if fit.n_obs == 0
        || fit.coefficients.len() != fit.quantiles.len()
        || fit.residuals.len() != fit.quantiles.len()
        || fit
            .residuals
            .iter()
            .any(|row| row.len() != fit.n_obs || row.iter().any(|v| !v.is_finite()))
    {
        return Err(Error::Validation(
            "expected one coefficient and residual row per quantile on nonempty training data"
                .into(),
        ));
    }
    let design = regression::design::PredictionDesign::new(
        x,
        names,
        &fit.names,
        fit.intercept,
        fit.quantiles.len(),
    )?;
    let predictions = fit
        .coefficients
        .iter()
        .map(|beta| design.predict(beta))
        .collect::<Result<Vec<_>>>()?;
    Ok(QuantilePrediction {
        crossings: crossings(&predictions, fit)?,
        predictions,
    })
}
