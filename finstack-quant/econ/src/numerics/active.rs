//! Feasible active-set least squares.
//!
//! Fix coordinates at their limits and solve for the remaining exposures.
//! Moving toward that solution can activate another limit. A bound with the
//! wrong multiplier sign must be released before accepting stationarity.
//! See Nocedal and Wright (2006), [Numerical Optimization](https://doi.org/10.1007/978-0-387-40065-5),
//! section 16.5.

use super::search::{BoxProblem, Vector};
use crate::map_core_numeric;
use finstack_quant_core::{
    Error, Result,
    math::linalg::{ColumnScaledDesign, RankCutoff, SvdOptions},
};
use nalgebra::DMatrix;

// Hold the active coordinates at their exact bounds and fit the remainder
// against the partial response. Forming normal equations would square the
// condition number, particularly costly for correlated exposures.
fn face(problem: &BoxProblem<'_>, point: &Vector, fixed: &[bool]) -> Result<Vector> {
    let free: Vec<_> = (0..point.len()).filter(|&j| !fixed[j]).collect();
    let mut candidate = point.clone();
    if free.is_empty() {
        return Ok(candidate);
    }
    let mut rhs =
        DMatrix::from_column_slice(problem.response.len(), 1, problem.response.as_slice());
    for (j, &active) in fixed.iter().enumerate() {
        if active {
            rhs.column_mut(0)
                .axpy(-point[j], &problem.design.column(j), 1.);
        }
    }
    if rhs.iter().any(|r| !r.is_finite()) {
        return Err(Error::Computation(
            "active-set partial response overflowed".into(),
        ));
    }
    let fit = ColumnScaledDesign::new(
        problem.design.select_columns(&free),
        SvdOptions::thin(),
        RankCutoff::MaxDimEps { factor: 1. },
    )
    .and_then(|design| design.solve(&rhs))
    .map_err(|err| map_core_numeric("active-set free regression", err))?;
    for (i, j) in free.into_iter().enumerate() {
        candidate[j] = fit[(i, 0)];
    }
    Ok(candidate)
}

pub(super) fn solve(
    problem: &BoxProblem<'_>,
    mut point: Vector,
    tol: &Vector,
    limit: usize,
) -> Result<(Vector, usize)> {
    let mut fixed = vec![false; point.len()];
    for iteration in 1..=limit {
        let candidate = face(problem, &point, &fixed)?;
        // Stop at the first blocking limit along the feasible segment.
        // Breaking a tie in column order makes the path reproducible.
        let mut step = 1.;
        let mut blocker = None;
        for (j, bound) in problem.bounds.iter().enumerate() {
            let Some(endpoint) = bound
                .lower
                .filter(|&l| candidate[j] < l)
                .or_else(|| bound.upper.filter(|&u| candidate[j] > u))
            else {
                continue;
            };
            let delta = candidate[j] - point[j];
            let fraction = (endpoint - point[j]) / delta;
            if !delta.is_finite() || !(0.0..=1.0).contains(&fraction) {
                return Err(Error::Computation(
                    "active-set blocking step is not representable".into(),
                ));
            }
            if fraction < step || blocker.is_none() {
                step = fraction;
                blocker = Some((j, endpoint));
            }
        }
        if let Some((j, endpoint)) = blocker {
            point = problem.feasible(&point + step * (candidate - &point));
            point[j] = endpoint;
            fixed[j] = true;
        } else {
            point = candidate;
        }

        let score = problem.gradient(&point);
        if score.iter().any(|v| !v.is_finite()) {
            return Err(Error::Computation("active-set score overflowed".into()));
        }
        let projected = problem.projected(&point, &score);
        if projected.iter().zip(tol).all(|(g, t)| g.abs() <= *t) {
            return Ok((point, iteration));
        }
        if blocker.is_none() {
            // At a feasible face optimum only wrong-sign multipliers can
            // improve the criterion. Release one constraint and refit.
            let release = (0..fixed.len()).find(|&j| fixed[j] && projected[j].abs() > tol[j]);
            let Some(j) = release else {
                return Err(Error::Computation(
                    "active-set free regression failed stationarity".into(),
                ));
            };
            fixed[j] = false;
        }
    }
    Err(Error::Computation(
        "active-set iteration limit exceeded".into(),
    ))
}
