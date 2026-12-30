//! Local, synchronous user covariance estimators for least squares.

use crate::{
    check_names, check_work, check_workspace, map_core_numeric,
    regression::{covariance::score_bounds, linear::residual_tolerance},
    with_intercept_name,
};
use finstack_quant_core::{
    Error, Result,
    math::{linalg::validate_covariance_matrix, stats::LeastSquares},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Complete observation rows for a single least-squares covariance callback.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CustomCovarianceSpec {
    /// Unique nonblank slope names in column order.
    pub names: Vec<String>,
    /// Estimate a constant before the slopes.
    pub intercept: bool,
    /// One finite row per observation, excluding the constant.
    pub x: Vec<Vec<f64>>,
    /// Finite outcomes in row order.
    pub y: Vec<f64>,
    /// Positive finite analytic inverse-variance weights. Omit for unit weights.
    pub weights: Option<Vec<f64>>,
    /// Optional grouping dimensions, each containing one nonblank string ID per observation.
    #[serde(default)]
    pub groups: Vec<Vec<String>>,
}

/// Information passed by reference to a fit-local covariance estimator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovarianceInput {
    /// Coefficient labels in estimation order, including any intercept first.
    pub names: Vec<String>,
    /// Number of complete input observations.
    pub n_obs: usize,
    /// Full design rank and width of each score row.
    pub rank: usize,
    /// Number of observations less fitted rank.
    pub residual_df: usize,
    /// Observation-by-coefficient influence rows in coefficient units.
    /// Each row already includes analytic weights and the inverse normal matrix.
    /// Sum outer products directly to recover HC0 without any further scaling.
    pub scores: Vec<Vec<f64>>,
    /// Absolute numerical resolution bounds on the matching score entries.
    pub score_bounds: Vec<Vec<f64>>,
    /// Original inverse-variance weights, explicitly one per row for OLS.
    pub weights: Vec<f64>,
    /// Group labels by dimension then observation, unchanged from the specification.
    pub groups: Vec<Vec<String>>,
}

/// Sampling covariance returned by a custom estimator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovarianceOutput {
    /// Both axes in exactly the coefficient order supplied to the callback.
    pub names: Vec<String>,
    /// Finite, symmetric positive semidefinite matrix in product coefficient units.
    pub matrix: Vec<Vec<f64>>,
}

/// Least-squares estimates with a validated custom covariance and its exact inputs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CustomCovarianceFit {
    /// Coefficients in the order of the callback labels.
    pub coefficients: Vec<f64>,
    /// Raw unweighted residuals in original row order and response units.
    pub residuals: Vec<f64>,
    /// Input to the single callback invocation.
    pub context: CovarianceInput,
    /// Unmodified covariance supplied by the estimator.
    pub estimate: CovarianceOutput,
    /// Square roots of the covariance diagonal in coefficient units.
    pub std_errors: Vec<f64>,
}

fn prepare(spec: &CustomCovarianceSpec) -> Result<(LeastSquares, CovarianceInput)> {
    check_names(&spec.names, spec.intercept)?;
    let n = spec.y.len();
    let p = spec.names.len();
    let rank = p + usize::from(spec.intercept);
    if rank == 0 || n <= rank || spec.x.len() != n || spec.x.iter().any(|row| row.len() != p) {
        return Err(Error::Validation("custom covariance requires complete rows and positive design and residual degrees of freedom".into()));
    }
    if spec
        .groups
        .iter()
        .any(|group| group.len() != n || group.iter().any(|id| id.trim().is_empty()))
    {
        return Err(Error::Validation(
            "each grouping dimension needs one nonblank ID per observation".into(),
        ));
    }
    check_workspace(
        n.saturating_mul(
            rank.saturating_mul(16)
                .saturating_add(24)
                .saturating_add(spec.groups.len().saturating_mul(3)),
        ),
    )?;
    check_work(
        n.saturating_mul(rank.saturating_pow(2)),
        "custom covariance",
    )?;
    let solution = LeastSquares::fit(
        &spec.x.iter().flatten().copied().collect::<Vec<_>>(),
        p,
        &spec.y,
        spec.intercept,
        spec.weights.as_deref(),
    )
    .map_err(|err| map_core_numeric("custom covariance design", err))?;
    let mut derivative = solution
        .coefficient_weights()
        .map_err(|err| map_core_numeric("custom covariance derivative", err))?;
    let tolerance = residual_tolerance(&spec.y, spec.intercept);
    let residuals = solution.residuals();
    let multipliers = residuals
        .iter()
        .map(|&e| (e, tolerance))
        .collect::<Vec<_>>();
    let bounds = score_bounds(&mut derivative, &multipliers, false);
    if derivative
        .iter()
        .chain(&bounds)
        .any(|value| !value.is_finite())
    {
        return Err(Error::Computation(
            "custom covariance influence rows exceed finite precision".into(),
        ));
    }
    let rows = |values: &[f64]| {
        (0..n)
            .map(|i| values.chunks_exact(n).map(|column| column[i]).collect())
            .collect()
    };
    let context = CovarianceInput {
        names: with_intercept_name(&spec.names, spec.intercept),
        n_obs: n,
        rank,
        residual_df: solution.residual_dof(),
        scores: rows(&derivative),
        score_bounds: rows(&bounds),
        weights: spec.weights.clone().unwrap_or_else(|| vec![1.; n]),
        groups: spec.groups.clone(),
    };
    Ok((solution, context))
}

/// Estimate ordinary or weighted least squares with a user covariance function.
///
/// # Arguments
///
/// * `spec` - Complete design, responses, intercept choice, optional inverse-variance
///   weights and grouping dimensions in the same observation order.
/// * `estimator` - Called once with the fitted influence rows and their labels.
///   Return the covariance in the supplied coefficient order. The callback owns
///   finite-sample corrections and is never retained or registered globally.
///
/// # Errors
///
/// Propagates callback failures and rejects malformed designs, nonpositive residual
/// degrees of freedom, rank deficiency, mislabeled, asymmetric or indefinite returns.
pub fn custom_covariance(
    spec: &CustomCovarianceSpec,
    estimator: impl FnOnce(&CovarianceInput) -> Result<CovarianceOutput>,
) -> Result<CustomCovarianceFit> {
    let (solution, context) = prepare(spec)?;
    let rank = context.rank;
    let estimate = estimator(&context)?;
    if estimate.names != context.names
        || estimate.matrix.len() != rank
        || estimate.matrix.iter().any(|row| row.len() != rank)
    {
        return Err(Error::Validation(
            "custom covariance must match both labeled coefficient axes in order".into(),
        ));
    }
    validate_covariance_matrix(
        &estimate
            .matrix
            .iter()
            .flatten()
            .copied()
            .collect::<Vec<_>>(),
        rank,
    )?;
    let std_errors = (0..rank).map(|j| estimate.matrix[j][j].sqrt()).collect();
    Ok(CustomCovarianceFit {
        coefficients: solution.coefficients().to_vec(),
        residuals: solution.residuals().to_vec(),
        context,
        estimate,
        std_errors,
    })
}
