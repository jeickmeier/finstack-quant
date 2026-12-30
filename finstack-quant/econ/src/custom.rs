//! Local, synchronous user covariance estimators for least squares.
//!
//! The estimator receives influence rows in coefficient units after least-squares
//! weighting. For built-in cluster and spatial kernels, use [`crate::sandwich()`].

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
///
/// Supply more rows than fitted terms and keep each grouping dimension in the same
/// observation order as `y`. Grouping labels travel to the callback unchanged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CustomCovarianceSpec {
    /// Unique nonblank slope names in column order.
    pub names: Vec<String>,
    /// Estimate a constant before the slopes.
    pub intercept: bool,
    /// One finite predictor row per outcome, with one column per label in `names` order.
    /// For an intercept alone, supply one empty row per outcome.
    pub x: Vec<Vec<f64>>,
    /// One finite outcome per row of `x`, aligned with weights and all grouping
    /// dimensions.
    pub y: Vec<f64>,
    /// Positive finite inverse-variance weights, one per response. Omit for unit
    /// weights. The callback receives influence scores with these weights already
    /// applied.
    pub weights: Option<Vec<f64>>,
    /// Group labels by dimension then observation. Each dimension requires one nonblank
    /// label per row. An empty outer vector requests no grouping information.
    #[serde(default)]
    pub groups: Vec<Vec<String>>,
}

/// Information passed by reference to a fit-local covariance estimator.
///
/// The score rows already incorporate the inverse normal matrix. A covariance routine
/// expecting raw regressors times residuals needs a different input.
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
    /// Absolute numerical resolution bounds in the same observation-by-coefficient
    /// layout and units as `scores`.
    pub score_bounds: Vec<Vec<f64>>,
    /// Original inverse-variance weights, explicitly one per row for OLS.
    pub weights: Vec<f64>,
    /// Group labels by dimension then observation, unchanged from the specification.
    pub groups: Vec<Vec<String>>,
}

/// Sampling covariance returned by a custom estimator.
///
/// Return one square matrix indexed by `names`. The estimator supplies all corrections
/// and scaling before the matrix is validated.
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
/// * `spec` - Use [`crate::CustomCovarianceSpec`] with one finite predictor row per outcome,
///   in named slope order and excluding any intercept. Supply more rows than fitted terms.
///   Optional positive inverse-variance weights change the fit. Each grouping dimension
///   supplies one label per observation to the callback.
/// * `estimator` - Invoked once after a successful fit with a borrowed
///   [`crate::CovarianceInput`]. Its influence rows already incorporate weights and the
///   inverse normal matrix. Return a [`crate::CovarianceOutput`] with both axes in the
///   supplied label order and all desired finite-sample corrections applied. The covariance
///   must be finite, symmetric and positive semidefinite. The callback is never retained.
///
/// # Returns
///
/// A [`crate::CustomCovarianceFit`] retaining the complete callback input and its
/// validated covariance. Standard errors follow the same coefficient order, including a
/// leading constant if fitted.
///
/// # Errors
///
/// Propagates callback failures and rejects malformed designs, nonpositive residual
/// degrees of freedom, rank deficiency, mislabeled, asymmetric or indefinite returns.
///
/// # References
///
/// * White (1980), [A Heteroskedasticity-Consistent Covariance Matrix Estimator and a Direct
///   Test for Heteroskedasticity](https://doi.org/10.2307/1912934). The built-in influence
///   scaling permits HC0 by summing outer products. A custom callback owns any corrections.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{CovarianceOutput, CustomCovarianceSpec, custom_covariance};
///
/// let sample = CustomCovarianceSpec {
///     names: vec![], intercept: true, x: vec![vec![], vec![], vec![], vec![]],
///     y: vec![1., 1., 3., 3.], weights: None, groups: vec![],
/// };
/// // Supply an external variance estimate for this intercept-only sample.
/// let external = CovarianceOutput { names: vec!["intercept".into()], matrix: vec![vec![0.25]] };
/// let fit = custom_covariance(&sample, |_| Ok(external))?;
/// assert_eq!(fit.context.n_obs, 4);
/// assert_eq!(fit.std_errors, [0.5]);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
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
