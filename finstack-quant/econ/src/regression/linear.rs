//! Linear inference from the derivative of the checked least-squares fit.
//! The same derivative maps structural residuals to IV scores.

use crate::{
    HacKernel, check_level, check_names, check_workspace, max_abs,
    regression::covariance::{Scaling, calculation_error},
    scale::origin_span,
    with_intercept_name,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        special_functions::{student_t_cdf, student_t_inv_cdf},
        stats::LeastSquares,
        summation::ScaledSumOfSquares,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Sampling covariance of the coefficient vector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Covariance {
    /// Independent errors with common variance after whitening.
    Classical,
    /// Independent score products with no finite-sample multiplier.
    Hc0,
    /// HC0 times the ratio of observations to residual degrees of freedom.
    Hc1,
    /// Divide each squared residual by one minus its full leverage.
    Hc2,
    /// Use leave-one-out residuals in the independent score products.
    Hc3,
    /// Serially robust covariance without prewhitening or finite-sample correction.
    Hac {
        /// HAC bandwidth from zero through sample size minus one. Zero gives HC0.
        bandwidth: usize,
        /// Lag window at scale bandwidth + 1. Quadratic spectral uses all pairs at positive bandwidth.
        kernel: HacKernel,
    },
    /// Sum score vectors within cluster before taking outer products.
    Cr0,
    /// CR0 times G/(G−1) times (N−1)/(N−K), including absorbed rank in K.
    Cr1,
    /// Marginal CR0 covariances summed, minus the joint-cell CR0 covariance.
    Cr0TwoWay,
    /// Two-way clustering with each marginal and joint CR1 correction applied separately.
    Cr1TwoWay,
}

impl Covariance {
    pub(crate) fn two_way(self) -> bool {
        matches!(self, Self::Cr0TwoWay | Self::Cr1TwoWay)
    }

    pub(crate) fn clustered(self) -> bool {
        matches!(self, Self::Cr0 | Self::Cr1) || self.two_way()
    }
}

/// Named columns, optional analytic weights and pointwise inference choices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinearSpec {
    /// Distinct slope labels in design order. Exclude the automatically named intercept.
    pub names: Vec<String>,
    /// Fit an additional constant and report it before the slopes.
    pub intercept: bool,
    /// Sampling covariance used for standard errors, tests and intervals.
    pub covariance: Covariance,
    /// Two-sided coverage probability, strictly between zero and one.
    pub level: f64,
    /// Positive finite inverse-variance weights, one per row. None gives OLS.
    #[serde(default)]
    pub weights: Option<Vec<f64>>,
    /// Strictly increasing integer ordinals for HAC. Gaps preserve their length.
    /// Omit for consecutive observations or any other covariance estimator.
    #[serde(default)]
    pub periods: Option<Vec<i32>>,
    /// First grouping dimension, one code per observation for all clustered methods.
    #[serde(default)]
    pub clusters: Option<Vec<i32>>,
    /// Second grouping dimension, one code per observation for two-way clustering only.
    #[serde(default)]
    pub other_clusters: Option<Vec<i32>>,
}

/// Design used to estimate a vector of coefficients.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LinearDesign {
    /// Ordinary or weighted regression with a leading constant.
    WithIntercept,
    /// Ordinary or weighted regression without a constant.
    ThroughOrigin,
    /// Slopes after removal of entity or entity and period effects.
    Absorbed,
    /// Regression using the instrument space, possibly after absorption.
    Instrumented,
}

/// Coefficients and two-sided Student-t inference, ordered by `names`.
///
/// For zero or numerically unresolved variance the test, p-value and interval
/// are absent and a warning identifies the coefficient.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinearFit {
    /// Model design governing which out-of-sample operations are defined.
    pub design: LinearDesign,
    /// Labels for coefficients, both covariance axes and all coefficient summaries.
    pub names: Vec<String>,
    /// Original-unit coefficients, with an estimated intercept first.
    pub coefficients: Vec<f64>,
    /// Symmetric sampling covariance in the order of `names` on both axes.
    pub covariance: Vec<Vec<f64>>,
    /// Nonnegative square roots of covariance diagonal entries.
    pub std_errors: Vec<f64>,
    /// Signed t statistics for the null of a zero coefficient, when defined.
    pub statistics: Vec<Option<f64>>,
    /// Two-sided Student-t probabilities, absent for undefined tests.
    pub p_values: Vec<Option<f64>>,
    /// Lower pointwise bounds in coefficient units, absent for unsupported inference.
    pub lower: Vec<Option<f64>>,
    /// Upper pointwise bounds in coefficient units, absent with the lower bound.
    pub upper: Vec<Option<f64>>,
    /// Unwhitened residuals in the retained response order.
    pub residuals: Vec<f64>,
    /// Whether all residuals are indistinguishable from zero at the fitted response scale.
    pub negligible_residuals: bool,
    /// Original zero-based row indices corresponding to the residuals.
    pub rows: Vec<usize>,
    /// Number of retained observations.
    pub n_obs: usize,
    /// Full design rank including the constant and any absorbed effects.
    pub rank: usize,
    /// Retained sample size less full design rank.
    pub residual_df: usize,
    /// Reference t degrees of freedom. For clustering, the smaller marginal count minus one.
    pub reference_df: usize,
    /// Coverage probability for the reported intervals.
    pub level: f64,
    /// Numerical singular-value threshold on the scaled non-absorbed design.
    pub cutoff: f64,
    /// Raw sum of squared residuals in outcome units squared, before weighting.
    pub rss: f64,
    /// Whether analytic weights were supplied.
    pub weighted: bool,
    /// Covariance estimator and small-sample correction used.
    pub method: Covariance,
    /// Number of distinct groups along the first clustering dimension.
    pub cluster_count: Option<usize>,
    /// Number of distinct groups along the second dimension, for two-way clustering.
    pub other_cluster_count: Option<usize>,
    /// Number of occupied joint cells, for two-way clustering.
    pub intersection_count: Option<usize>,
    /// Full diagonal of the whitened projection, available for ordinary linear fits.
    pub leverage: Option<Vec<f64>>,
    /// Cook's distances for linear fits, absent for a unit leverage or zero residual scale.
    pub cooks_distance: Option<Vec<Option<f64>>>,
    /// Inference limitations, such as few clusters or undefined coefficient tests.
    pub warnings: Vec<String>,
}

/// Fit a full-rank linear model with optional analytic weighting and robust inference.
///
/// # Arguments
///
/// * `x` - Finite predictors in row-major order, one column per slope label.
///   For an intercept-only model supply an empty slice and no slope labels.
/// * `y` - Finite responses aligned with design rows, weights and any clusters.
/// * `spec` - Column labels, explicit intercept, coverage, weights and covariance policy.
///   Each requested cluster dimension must contain at least two distinct groups.
///   HAC uses chronological influence vectors and exactly matched period lags,
///   with residual degrees of freedom for pointwise t tests and intervals.
///
/// # Errors
///
/// Rejects malformed or rank-deficient designs, nonpositive residual degrees
/// of freedom, inappropriate cluster codes, indefinite two-way covariance
/// and undefined leverage corrections.
/// Returns a computation error when a required output is unrepresentable.
pub fn linear(x: &[f64], y: &[f64], spec: &LinearSpec) -> Result<LinearFit> {
    check_workspace(y.len().saturating_mul(8))?;
    let rows: Vec<_> = (0..y.len()).collect();
    fit_with_diagnostics(x, y, spec, 0, &rows, true)
}

pub(crate) fn fit_without_diagnostics(
    x: &[f64],
    y: &[f64],
    spec: &LinearSpec,
) -> Result<LinearFit> {
    check_workspace(y.len().saturating_mul(8))?;
    let rows: Vec<_> = (0..y.len()).collect();
    fit_with_diagnostics(x, y, spec, 0, &rows, false)
}

pub(crate) fn fit(
    x: &[f64],
    y: &[f64],
    spec: &LinearSpec,
    absorbed_rank: usize,
    rows: &[usize],
) -> Result<LinearFit> {
    fit_with_diagnostics(x, y, spec, absorbed_rank, rows, false)
}

fn fit_with_diagnostics(
    x: &[f64],
    y: &[f64],
    spec: &LinearSpec,
    absorbed_rank: usize,
    rows: &[usize],
    diagnostics: bool,
) -> Result<LinearFit> {
    check_level(spec.level)?;
    check_names(&spec.names, spec.intercept)?;
    let n = y.len();
    let k = spec.names.len() + usize::from(spec.intercept);
    if k == 0
        || n <= k.saturating_add(absorbed_rank)
        || n.checked_mul(spec.names.len()) != Some(x.len())
    {
        return Err(Error::Validation("linear design needs one row per response, named columns and positive residual degrees of freedom".into()));
    }
    check_workspace(n.saturating_mul(k.saturating_mul(12).saturating_add(24)))?;
    let solution = solve(
        x,
        y,
        spec.names.len(),
        spec.intercept,
        spec.weights.as_deref(),
    )?;
    let design = if absorbed_rank != 0 {
        LinearDesign::Absorbed
    } else if spec.intercept {
        LinearDesign::WithIntercept
    } else {
        LinearDesign::ThroughOrigin
    };
    calculate(FitInput {
        solution: &solution,
        spec,
        absorbed_rank,
        rows,
        residuals: solution.residuals(),
        outcome: y,
        design,
        compute_diagnostics: diagnostics,
    })
}

// A detached model report needs the same scaled solve to verify its supplied
// sample and recover the coefficient of determination without cancellation.
pub(crate) fn solve(
    x: &[f64],
    y: &[f64],
    slopes: usize,
    intercept: bool,
    weights: Option<&[f64]>,
) -> Result<LeastSquares> {
    LeastSquares::fit(x, slopes, y, intercept, weights)
        .map_err(|err| crate::map_core_numeric("Linear regression failed", err))
}

pub(crate) fn inference(
    solution: &LeastSquares,
    spec: &LinearSpec,
    absorbed_rank: usize,
    rows: &[usize],
    residuals: &[f64],
    outcome: &[f64],
) -> Result<LinearFit> {
    calculate(FitInput {
        solution,
        spec,
        absorbed_rank,
        rows,
        residuals,
        outcome,
        design: LinearDesign::Instrumented,
        compute_diagnostics: false,
    })
}

pub(crate) fn negligible_residual(residual: &[f64], y: &[f64], intercept: bool) -> bool {
    let tol = residual_tolerance(y, intercept);
    residual.iter().all(|v| v.abs() <= tol)
}

pub(crate) fn residual_tolerance(y: &[f64], intercept: bool) -> f64 {
    if y.is_empty() {
        return 0.0;
    }
    // Compare with the spread for a centered solve, so large level shifts
    // do not alter whether the residual is numerically distinguishable.
    let scale = if intercept {
        origin_span(y).map_or_else(|_| max_abs(y), |(_, span)| span)
    } else {
        max_abs(y)
    };
    8.0 * f64::EPSILON * y.len() as f64 * scale
}

struct FitInput<'a> {
    solution: &'a LeastSquares,
    spec: &'a LinearSpec,
    absorbed_rank: usize,
    rows: &'a [usize],
    residuals: &'a [f64],
    outcome: &'a [f64],
    design: LinearDesign,
    compute_diagnostics: bool,
}

fn calculate(input: FitInput<'_>) -> Result<LinearFit> {
    let FitInput {
        solution,
        spec,
        absorbed_rank,
        rows,
        residuals,
        outcome,
        design,
        compute_diagnostics,
    } = input;
    let diagnostics = compute_diagnostics
        && matches!(
            design,
            LinearDesign::WithIntercept | LinearDesign::ThroughOrigin
        );
    let n = residuals.len();
    let k = solution.coefficients().len();
    let rank = k.saturating_add(absorbed_rank);
    if n <= rank
        || outcome.len() != n
        || rows.len() != n
        || solution.residuals().len() != n
        || spec.names.len() + usize::from(spec.intercept) != k
    {
        return Err(Error::Validation(
            "linear inference requires aligned rows and positive residual degrees of freedom"
                .into(),
        ));
    }
    let residual_df = n - rank;
    let mut rss_acc = ScaledSumOfSquares::new();
    for &e in residuals {
        rss_acc.add(e).map_err(|_| calculation_error())?;
    }
    let rss = rss_acc.sum_of_squares().map_err(|_| calculation_error())?;
    let max_weight = spec
        .weights
        .as_ref()
        .map(|w| w.iter().copied().fold(0.0, f64::max))
        .unwrap_or(1.0);
    let root_weight = |i: usize| {
        spec.weights
            .as_ref()
            .map_or(1.0, |w| (w[i] / max_weight).sqrt())
    };
    let sigma = if spec.weights.is_some() {
        let mut weighted_acc = ScaledSumOfSquares::new();
        for (i, &e) in residuals.iter().enumerate() {
            weighted_acc
                .add(e * root_weight(i))
                .map_err(|_| calculation_error())?;
        }
        let weighted_norm = weighted_acc.norm().map_err(|_| calculation_error())?;
        if weighted_norm == 0.0 && rss > 0.0 {
            return Err(calculation_error());
        }
        weighted_norm / (residual_df as f64).sqrt()
    } else {
        rss_acc.norm().map_err(|_| calculation_error())? / (residual_df as f64).sqrt()
    };
    let leverage = diagnostics.then(|| solution.leverage());
    let guard = 16.0 * f64::EPSILON * n as f64;
    let tol = residual_tolerance(outcome, spec.intercept);
    let exact_fit = residuals.iter().all(|v| v.abs() <= tol);
    // The classical estimator pools all residuals. Robust covariance instead
    // needs a numerical support check on each term's own score contributions.
    let scaling = match spec.covariance {
        Covariance::Classical => Scaling::Classical {
            sigma,
            root_weights: (0..n).map(root_weight).collect(),
        },
        Covariance::Hc2 | Covariance::Hc3 => {
            let h = leverage.as_ref().ok_or_else(|| {
                Error::Validation("HC2 and HC3 require full linear model leverage".into())
            })?;
            let multipliers = residuals
                .iter()
                .zip(h)
                .enumerate()
                .map(|(i, (&e, &h))| {
                    let rest = 1.0 - h;
                    if rest <= guard {
                        return Err(Error::Validation(format!(
                            "leverage correction undefined at row {i} with unit leverage"
                        )));
                    }
                    let divisor = if spec.covariance == Covariance::Hc2 {
                        rest.sqrt()
                    } else {
                        rest
                    };
                    Ok((e / divisor, tol / divisor))
                })
                .collect::<Result<Vec<_>>>()?;
            Scaling::RowMultipliers(multipliers)
        }
        _ => Scaling::RowMultipliers(residuals.iter().map(|&e| (e, tol)).collect()),
    };
    let crate::regression::covariance::Estimate {
        matrix: covariance,
        variance_bound,
        cluster_count,
        other_cluster_count,
        intersection_count,
    } = crate::regression::covariance::estimate(
        solution.coefficient_weights().map_err(|err| {
            crate::map_core_numeric("Linear coefficient weights cannot be represented", err)
        })?,
        &scaling,
        spec,
        residual_df,
    )?;
    let smallest = cluster_count.into_iter().chain(other_cluster_count).min();
    let reference_df = smallest.map_or(residual_df, |g| g - 1);
    let mut warnings = Vec::new();
    if let Some(g) = smallest
        && g < 30
    {
        warnings.push(format!(
            "Only {g} clusters. Small-sample inference may be unreliable."
        ));
    }
    let cooks_distance = leverage.as_ref().map(|hat| {
        hat.iter()
            .enumerate()
            .map(|(i, &h)| {
                if exact_fit || sigma == 0.0 || 1.0 - h <= guard {
                    return None;
                }
                let t = (residuals[i] * root_weight(i) / sigma) / (1.0 - h);
                let value = t * t * (h / rank as f64);
                value.is_finite().then_some(value)
            })
            .collect::<Vec<_>>()
    });
    if cooks_distance
        .as_ref()
        .is_some_and(|v| v.iter().any(Option::is_none))
    {
        warnings.push("Cook's distance unavailable for zero residual scale, unit leverage or unrepresentable distance.".into());
    }
    let names = with_intercept_name(&spec.names, spec.intercept);
    let mut statistics = Vec::with_capacity(k);
    let mut p_values = Vec::with_capacity(k);
    let mut std_errors = Vec::with_capacity(k);
    let mut lower = Vec::with_capacity(k);
    let mut upper = Vec::with_capacity(k);
    let critical = -student_t_inv_cdf((1.0 - spec.level) * 0.5, reference_df as f64)
        .map_err(|err| crate::map_core_numeric("Linear critical value failed", err))?;
    for (i, &b) in solution.coefficients().iter().enumerate() {
        let se = covariance[i][i].sqrt();
        std_errors.push(se);
        if !exact_fit && covariance[i][i] > variance_bound[i] {
            let lo = b - critical * se;
            let hi = b + critical * se;
            let statistic = b / se;
            if !lo.is_finite() || !hi.is_finite() || !statistic.is_finite() {
                return Err(calculation_error());
            }
            lower.push(Some(lo));
            upper.push(Some(hi));
            statistics.push(Some(statistic));
            p_values.push(Some(
                2.0 * student_t_cdf(-statistic.abs(), reference_df as f64)
                    .map_err(|err| crate::map_core_numeric("Linear p-value failed", err))?,
            ));
        } else {
            lower.push(None);
            upper.push(None);
            statistics.push(None);
            p_values.push(None);
            warnings.push(format!(
                "{} has zero or numerically unresolved standard error. Its t test and interval are undefined.",
                names[i]
            ));
        }
    }
    Ok(LinearFit {
        design,
        names,
        coefficients: solution.coefficients().to_vec(),
        std_errors,
        statistics,
        p_values,
        lower,
        upper,
        covariance,
        rank,
        residuals: residuals.to_vec(),
        negligible_residuals: exact_fit,
        rows: rows.to_vec(),
        n_obs: n,
        residual_df,
        reference_df,
        cutoff: solution.cutoff(),
        level: spec.level,
        rss,
        weighted: spec.weights.is_some(),
        method: spec.covariance,
        cluster_count,
        other_cluster_count,
        intersection_count,
        leverage,
        cooks_distance,
        warnings,
    })
}
