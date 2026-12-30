//! Sign, floor and cap restrictions for linear exposures.
//!
//! The optimizer uses a common scale for design and response. The returned
//! objective, derivatives and multipliers are evaluated in the caller's units.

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
///
/// All methods must pass the same projected-gradient check. Choose `Scalar`
/// for one coefficient with two finite endpoints or `ActiveSet` to refit the
/// free coefficients as constraints become active.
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
///
/// Supply at least one row per coefficient and a full-column-rank design.
/// Columns, names, initial values and bounds must have the same order.
/// Omitting `bounds` leaves every coefficient unrestricted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoundedRegressionSpec {
    /// One row per observation with a finite value for every named regressor.
    /// Supply any intercept as an explicit column of ones. All columns must
    /// be linearly independent at the numerical rank cutoff.
    pub x: Vec<Vec<f64>>,
    /// One finite observed response per design row, in the desired prediction units.
    pub y: Vec<f64>,
    /// One label per design column, nonempty and unique after trimming.
    /// Labels are copied verbatim to the result.
    pub names: Vec<String>,
    /// One finite starting coefficient per column in response units per unit
    /// of the predictor. Each start must be strictly inside its limits so
    /// that the initial change of coordinates has a finite value.
    pub initial: Vec<f64>,
    /// Lower and upper limits in the same order and units as `initial`.
    /// Omit the vector for an unconstrained fit or leave an individual limit
    /// absent to allow movement without bound in that direction. The final
    /// estimate can equal either endpoint.
    pub bounds: Option<Vec<ParameterBound>>,
    /// Search algorithm, defaulting to projected limited-memory BFGS on
    /// deserialization. The scalar solver requires exactly one coefficient
    /// with both a finite lower and a finite upper limit.
    #[serde(default)]
    pub method: BoundOptimizer,
    /// Positive search budget, default 500 on deserialization. Exhausting
    /// the budget before convergence fails the request.
    #[serde(default = "iterations")]
    pub max_iterations: usize,
}

/// Constrained least squares estimates and stationarity diagnostics.
///
/// A nonzero gradient at a binding limit can coexist with a zero projected
/// gradient. Read the multipliers in coefficient order to identify the active
/// constraints. The transformed coordinates and Jacobian describe the starting
/// point, which must be interior even when the final estimate lies on a bound.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoundedRegressionFit {
    /// Coefficient labels in input order, shared by the gradients and multipliers.
    pub names: Vec<String>,
    /// Solver selected by the caller.
    pub method: BoundOptimizer,
    /// Least squares coefficients in natural units.
    pub coefficients: Vec<f64>,
    /// One fitted value per design row in the original response units.
    pub fitted: Vec<f64>,
    /// Observed response minus fitted value for each row, in response units.
    pub residuals: Vec<f64>,
    /// Half the sum of squared residuals, in squared response units.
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
/// * `spec` - [`BoundedRegressionSpec`] containing an observation-by-regressor
///   design and one response per observation. Include any constant explicitly
///   and supply names, initial coefficients and optional bounds in column order.
///   Use the same units for each start and its limits. Start strictly inside
///   the box even when an endpoint is a plausible estimate. The solver and
///   iteration budget control how the constrained minimum is found.
///
/// # Returns
///
/// [`BoundedRegressionFit`] contains coefficients in the supplied order,
/// predictions and residuals in observation order, and the projected gradient
/// and bound multipliers for assessing stationarity.
///
/// # Errors
///
/// Rejects nonfinite or deficient designs, inconsistent dimensions or
/// names, invalid bounds or initial points, work limits, exhausted searches
/// and estimates that fail the projected-gradient check.
///
/// # Examples
///
/// Fit an exposure constrained to the unit interval. The scalar solver can
/// return an endpoint even though the starting value must be strictly inside.
///
/// ```
/// use finstack_quant_econ::{
///     BoundOptimizer, BoundedRegressionSpec, ParameterBound, bounded_regression,
/// };
///
/// let fit = bounded_regression(&BoundedRegressionSpec {
///     x: vec![vec![1.], vec![2.]],
///     y: vec![2., 4.],
///     names: vec!["market".into()],
///     initial: vec![0.5],
///     bounds: Some(vec![ParameterBound { lower: Some(0.), upper: Some(1.) }]),
///     method: BoundOptimizer::Scalar,
///     max_iterations: 100,
/// })?;
/// assert_eq!(fit.coefficients, [1.]);
/// assert!(fit.upper_multipliers[0] > 0.);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Nocedal and Wright (2006), [Numerical Optimization](https://doi.org/10.1007/978-0-387-40065-5),
///   sections 7.2 and 16.5, for limited-memory updates and active sets.
/// * Nelder and Mead (1965), [A Simplex Method for Function Minimization](https://doi.org/10.1093/comjnl/7.4.308).
///   Here the simplex stays feasible and the resulting point also undergoes
///   the projected-gradient check.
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
