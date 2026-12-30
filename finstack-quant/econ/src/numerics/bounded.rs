//! Sign, floor and cap restrictions for linear exposures.
use super::search::{BoxProblem, Vector, minimize};
use crate::{
    ParameterBound, check_finite, check_names, check_work, check_workspace, map_core_numeric,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{log, powi},
        linalg::{BoundedSvd, RankCutoff, SvdOptions},
    },
};
use nalgebra::DMatrix;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Solver for the closed coefficient box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BoundOptimizer {
    /// Projected limited-memory BFGS using up to eight secant pairs.
    #[default]
    Lbfgs,
    /// Projected dense inverse BFGS.
    Bfgs,
    /// Active-set least squares with a rank-checked thin SVD on each free face.
    ActiveSet,
    /// Feasible Nelder–Mead with an independent projected-score check.
    Simplex,
    /// Minimize along one finite interval by endpoint scores and a bracketed Brent solve.
    Scalar,
}
fn iterations() -> usize {
    500
}

/// Regression of a response on exposure columns with closed coefficient limits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoundedRegressionSpec {
    /// Finite observations by named regressor, including any constant explicitly.
    pub x: Vec<Vec<f64>>,
    /// Finite response in observation order.
    pub y: Vec<f64>,
    /// Unique nonempty coefficient names in column order.
    pub names: Vec<String>,
    /// Starting coefficients strictly inside all supplied limits, in model units.
    pub initial: Vec<f64>,
    /// One pair per coefficient. Missing limits are unbounded. Initial transforms
    /// use the open interior, and minimization permits either endpoint.
    pub bounds: Option<Vec<ParameterBound>>,
    /// Solver, defaulting to projected limited-memory BFGS.
    #[serde(default)]
    pub method: BoundOptimizer,
    /// Positive iteration budget, default 500.
    #[serde(default = "iterations")]
    pub max_iterations: usize,
}

/// Constrained least squares estimates and stationarity diagnostics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoundedRegressionFit {
    /// Coefficient axis in original order.
    pub names: Vec<String>,
    /// Solver selected by the caller.
    pub method: BoundOptimizer,
    /// Least squares coefficients in natural units.
    pub coefficients: Vec<f64>,
    /// Response predictions in row order.
    pub fitted: Vec<f64>,
    /// Observed responses less predictions.
    pub residuals: Vec<f64>,
    /// Half the sum of squared residuals.
    pub objective: f64,
    /// Objective derivatives with respect to the coefficients.
    pub gradient: Vec<f64>,
    /// Derivatives after removing outward descent at active limits.
    pub projected_gradient: Vec<f64>,
    /// Nonnegative floor multipliers in coefficient order. These are subtracted
    /// from the objective gradient in the stationarity equation.
    pub lower_multipliers: Vec<f64>,
    /// Nonnegative cap multipliers in coefficient order. These are added
    /// to the objective gradient in the stationarity equation.
    pub upper_multipliers: Vec<f64>,
    /// Completed optimizer updates, or Brent interior evaluations for scalar minimization.
    pub iterations: usize,
    /// Initial coefficients transformed by identity, log distance to one
    /// endpoint or log odds between two finite endpoints.
    pub unconstrained: Vec<f64>,
    /// Initial natural coefficients recovered by the inverse transformation.
    pub decoded: Vec<f64>,
    /// Signed derivatives of the inverse transformation at the initial point.
    pub derivatives: Vec<f64>,
    /// Log absolute determinant of the inverse transformation at the initial point.
    pub log_jacobian: f64,
}

/// Fit linear exposures with coefficient limits and check stationarity.
///
/// # Arguments
///
/// * `spec` - Design rows, response, coefficient names, interior initial values,
///   optional limits, solver and iteration budget. Bounds apply in the units
///   of the corresponding coefficients. Include any constant explicitly.
///
/// # Errors
///
/// Rejects nonfinite or deficient designs, inconsistent dimensions or
/// names, invalid bounds or initial points, work limits, exhausted searches
/// and estimates that fail the projected-gradient check.
pub fn bounded_regression(spec: &BoundedRegressionSpec) -> Result<BoundedRegressionFit> {
    let (n, p) = (spec.y.len(), spec.names.len());
    if p == 0
        || n < p
        || spec.initial.len() != p
        || spec.x.len() != n
        || spec.x.iter().any(|row| row.len() != p)
        || spec.bounds.as_ref().is_some_and(|b| b.len() != p)
        || spec.max_iterations == 0
    {
        return Err(Error::Validation(
            "bounded regression needs a conformable tall design and positive budget".into(),
        ));
    }
    let cells = n.saturating_mul(p);
    let evals = match spec.method {
        BoundOptimizer::ActiveSet => p.saturating_mul(64).saturating_add(8),
        BoundOptimizer::Simplex => p.saturating_mul(3).saturating_add(8),
        BoundOptimizer::Scalar => 4,
        _ => 84,
    };
    check_workspace(
        cells
            .saturating_mul(28)
            .saturating_add(p.saturating_mul(64)),
    )?;
    check_work(
        cells.saturating_mul(
            p.saturating_mul(64)
                .saturating_add(evals.saturating_mul(spec.max_iterations)),
        ),
        "bounded regression",
    )?;
    check_names(&spec.names, false)?;
    check_finite(spec.x.iter().flatten().chain(&spec.y).chain(&spec.initial))?;
    let bounds = spec
        .bounds
        .clone()
        .unwrap_or_else(|| vec![ParameterBound::default(); p]);
    let mut unconstrained = Vec::with_capacity(p);
    let mut decoded = Vec::with_capacity(p);
    let mut derivatives = Vec::with_capacity(p);
    let mut log_jacobian = 0.;
    for (&bound, &value) in bounds.iter().zip(&spec.initial) {
        let coordinate = bound.encode(value)?;
        let (natural, slope) = bound.decode(coordinate)?;
        unconstrained.push(coordinate);
        decoded.push(natural);
        derivatives.push(slope);
        log_jacobian += log(slope.abs());
    }
    let design = DMatrix::from_fn(n, p, |i, j| spec.x[i][j]);
    let y = Vector::from_column_slice(&spec.y);
    let svd = BoundedSvd::compute(
        design.clone(),
        SvdOptions {
            common_scale: true,
            ..SvdOptions::thin()
        },
    )
    .map_err(|e| map_core_numeric("bounded design", e))?;
    svd.check_full_column_rank(RankCutoff::MaxDimEps { factor: 1. })?;
    // A common unit change must not alter the optimizer's step sizes.
    let units = design.amax();
    let scaled_x = &design / units;
    let scaled_y = &y / units;
    let problem = BoxProblem {
        bounds: &bounds,
        design: &scaled_x,
        response: &scaled_y,
    };
    let start = Vector::from_column_slice(&spec.initial);
    let target = scaled_x.tr_mul(&scaled_y);
    let tolerance = Vector::from_fn(p, |j, _| {
        1e-8 * target[j].abs().max(powi(scaled_x.column(j).amax(), 2))
    });
    if tolerance.iter().any(|t| !t.is_finite() || *t <= 0.) {
        return Err(Error::Computation(
            "bounded regression score scale not representable".into(),
        ));
    }
    let (point, iterations) = minimize(
        &problem,
        start,
        spec.method,
        &tolerance,
        spec.max_iterations,
    )?;
    let fitted = &design * &point;
    let residuals = &y - &fitted;
    let objective = 0.5 * residuals.norm_squared();
    let gradient = -design.tr_mul(&residuals);
    let projected = problem.projected(&point, &gradient);
    if point
        .iter()
        .chain(&fitted)
        .chain(&residuals)
        .chain(&gradient)
        .chain([&objective, &log_jacobian])
        .any(|v| !v.is_finite())
    {
        return Err(Error::Computation(
            "bounded estimate exceeds finite binary64 range".into(),
        ));
    }
    // A large exposure must not mask a missing small exposure. Qualify
    // each score against the same criterion in its own column's units.
    if projected
        .iter()
        .zip(&tolerance)
        .any(|(score, t)| score.abs() / units / units > *t)
    {
        return Err(Error::Computation(
            "bounded estimate failed projected score check".into(),
        ));
    }
    // Only an exactly active bound can carry a multiplier. Projection
    // removes the outward component, leaving the Lagrangian gradient.
    let (lower_multipliers, upper_multipliers) = gradient
        .iter()
        .zip(&projected)
        .map(|(g, p)| ((g - p).max(0.), (p - g).max(0.)))
        .unzip();
    Ok(BoundedRegressionFit {
        names: spec.names.clone(),
        method: spec.method,
        coefficients: point.as_slice().to_vec(),
        fitted: fitted.as_slice().to_vec(),
        residuals: residuals.as_slice().to_vec(),
        objective,
        gradient: gradient.as_slice().to_vec(),
        projected_gradient: projected.as_slice().to_vec(),
        lower_multipliers,
        upper_multipliers,
        iterations,
        unconstrained,
        decoded,
        derivatives,
        log_jacobian,
    })
}
