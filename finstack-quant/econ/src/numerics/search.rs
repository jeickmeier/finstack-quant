//! Projected descent, limited-memory two-loop recursion and feasible simplex.
//!
//! Search directly in coefficient units, clipping trial steps at the box
//! before measuring descent. See Nocedal and Wright (2006),
//! [Numerical Optimization](https://doi.org/10.1007/978-0-387-40065-5),
//! sections 3.1, 7.2 and 16.6.

use super::bounded::BoundOptimizer;
use crate::{ParameterBound, optimize::bfgs_update};
use finstack_quant_core::{Error, Result, math::solver::BrentSolver};
use nalgebra::{DMatrix, DVector};
use std::collections::VecDeque;

pub(super) type Vector = DVector<f64>;
/// Common least-squares objective for all solvers. The design and response
/// have the same scale factor, so bounds stay in the original coordinates.
pub(super) struct BoxProblem<'a> {
    /// One closed interval for each design column.
    pub bounds: &'a [ParameterBound],
    /// Full-column-rank matrix with any constant already present.
    pub design: &'a DMatrix<f64>,
    /// One scaled outcome per design row.
    pub response: &'a Vector,
}
fn failure(reason: &str) -> Error {
    Error::Computation(format!("bounded optimization {reason}"))
}

impl BoxProblem<'_> {
    fn objective(&self, x: &Vector) -> f64 {
        0.5 * (self.design * x - self.response).norm_squared()
    }
    pub(super) fn gradient(&self, x: &Vector) -> Vector {
        self.design.tr_mul(&(self.design * x - self.response))
    }
    pub(super) fn feasible(&self, mut x: Vector) -> Vector {
        for (v, b) in x.iter_mut().zip(self.bounds) {
            *v = v.clamp(
                b.lower.unwrap_or(f64::NEG_INFINITY),
                b.upper.unwrap_or(f64::INFINITY),
            );
        }
        x
    }
    /// Remove only components whose negative gradient would leave the box.
    /// A coefficient at a limit may still need to move into the interior.
    pub(super) fn projected(&self, x: &Vector, g: &Vector) -> Vector {
        Vector::from_fn(x.len(), |i, _| {
            let b = self.bounds[i];
            if (g[i] > 0. && b.lower.is_some_and(|l| x[i] <= l))
                || (g[i] < 0. && b.upper.is_some_and(|u| x[i] >= u))
            {
                0.
            } else {
                g[i]
            }
        })
    }
    /// Backtrack against the displacement after clipping. A trial projected
    /// back to its starting point cannot satisfy the strict descent test.
    fn step(&self, x: &Vector, cost: f64, g: &Vector, d: &Vector) -> Option<(Vector, f64)> {
        let mut length = 1.;
        for _ in 0..40 {
            let next = self.feasible(x + length * d);
            let slope = g.dot(&(&next - x));
            if slope < 0. && slope.is_finite() {
                let value = self.objective(&next);
                if value.is_finite() && value <= cost + 1e-4 * slope {
                    return Some((next, value));
                }
            }
            length *= 0.5;
        }
        None
    }
}

/// Accepted displacement and gradient difference with positive inner product.
struct Pair {
    step: Vector,
    change: Vector,
    curvature: f64,
}
/// Apply the limited-memory inverse Hessian to the negative projected gradient.
/// The newest pair sets the scale between the backward and forward passes.
fn direction(history: &VecDeque<Pair>, projected: &Vector) -> Vector {
    let mut q = projected.clone();
    let mut alpha = vec![0.; history.len()];
    for (pair, a) in history.iter().zip(&mut alpha).rev() {
        *a = pair.step.dot(&q) / pair.curvature;
        q.axpy(-*a, &pair.change, 1.);
    }
    if let Some(last) = history.back() {
        q *= last.curvature / last.change.norm_squared();
    }
    for (pair, a) in history.iter().zip(alpha) {
        let beta = pair.change.dot(&q) / pair.curvature;
        q.axpy(a - beta, &pair.step, 1.);
    }
    -q
}

fn projected_search(
    problem: &BoxProblem<'_>,
    mut x: Vector,
    dense: bool,
    tol: &Vector,
    limit: usize,
) -> Result<(Vector, usize)> {
    let mut history = VecDeque::with_capacity(8);
    let mut inverse = dense.then(|| DMatrix::identity(x.len(), x.len()));
    let mut value = problem.objective(&x);
    let mut g = problem.gradient(&x);
    for iteration in 0..=limit {
        if !value.is_finite() || g.iter().any(|v| !v.is_finite()) {
            return Err(failure("nonfinite objective or gradient"));
        }
        let projected = problem.projected(&x, &g);
        if projected.iter().zip(tol).all(|(g, t)| g.abs() <= *t) {
            return Ok((x, iteration));
        }
        if iteration == limit {
            break;
        }
        let mut d = if let Some(h) = &inverse {
            -(h * &projected)
        } else {
            direction(&history, &projected)
        };
        for (v, &slope) in d.iter_mut().zip(&projected) {
            if slope == 0. {
                *v = 0.;
            }
        }
        let (next, cost) = problem
            .step(&x, value, &g, &d)
            .or_else(|| problem.step(&x, value, &g, &(-&projected)))
            .ok_or_else(|| failure("line search failed"))?;
        let next_g = problem.gradient(&next);
        let step = &next - &x;
        let change = &next_g - &g;
        if let Some(h) = &mut inverse {
            bfgs_update(h, &step, &change);
        } else {
            let curvature = change.dot(&step);
            if curvature.is_finite() && curvature > 1e-10 * step.norm() * change.norm() {
                if history.len() == 8 {
                    history.pop_front();
                }
                history.push_back(Pair {
                    step,
                    change,
                    curvature,
                });
            }
        }
        x = next;
        g = next_g;
        value = cost;
    }
    Err(failure("iteration limit exceeded"))
}

fn simplex(
    problem: &BoxProblem<'_>,
    start: Vector,
    tol: &Vector,
    limit: usize,
) -> Result<(Vector, usize)> {
    let n = start.len();
    let vertex = |candidate| {
        let point = problem.feasible(candidate);
        let cost = problem.objective(&point);
        (point, cost)
    };
    let mut points = vec![vertex(start.clone())];
    for i in 0..n {
        let mut x = start.clone();
        let stride = 0.05 * x[i].abs().max(1.);
        x[i] += stride;
        if problem.bounds[i].upper.is_some_and(|u| x[i] > u) {
            x[i] = start[i] - stride;
        }
        points.push(vertex(x));
    }
    for iteration in 0..=limit {
        points.sort_by(|a, b| a.1.total_cmp(&b.1));
        let best = &points[0].0;
        // Nonzero residuals can mask a final reduction smaller than one
        // objective ulp. Check all tied vertices for stationarity.
        for (candidate, cost) in &points {
            if !cost.is_finite() || *cost > points[0].1 {
                break;
            }
            let gradient = problem.gradient(candidate);
            if gradient.iter().all(|v| v.is_finite())
                && problem
                    .projected(candidate, &gradient)
                    .iter()
                    .zip(tol)
                    .all(|(g, t)| g.abs() <= *t)
            {
                return Ok((candidate.clone(), iteration));
            }
        }
        if iteration == limit {
            break;
        }
        let mut center = Vector::zeros(n);
        for (x, _) in &points[..n] {
            center.axpy(1. / n as f64, x, 1.);
        }
        let edge = &center - &points[n].0;
        let reflection = vertex(&center + &edge);
        if reflection.1 < points[0].1 {
            let expansion = vertex(&center + 2. * &edge);
            points[n] = if expansion.1 < reflection.1 {
                expansion
            } else {
                reflection
            };
        } else if reflection.1 < points[n - 1].1 {
            points[n] = reflection;
        } else {
            let outside = reflection.1 < points[n].1;
            let half = if outside { 0.5 } else { -0.5 };
            let contraction = vertex(&center + half * &edge);
            if contraction.1 < points[n].1.min(reflection.1) {
                points[n] = contraction;
            } else {
                let anchor = best.clone();
                for p in &mut points[1..] {
                    *p = vertex(0.5 * &anchor + 0.5 * &p.0);
                }
            }
        }
    }
    Err(failure("simplex iteration limit exceeded"))
}

// For a convex scalar objective a nonnegative derivative at the left
// endpoint or a nonpositive one at the right certifies a boundary minimum.
fn scalar(problem: &BoxProblem<'_>, limit: usize) -> Result<(Vector, usize)> {
    let (Some(lower), Some(upper)) = (problem.bounds[0].lower, problem.bounds[0].upper) else {
        return Err(Error::Validation(
            "scalar method needs finite lower and upper limits".into(),
        ));
    };
    if problem.bounds.len() != 1 {
        return Err(Error::Validation(
            "scalar method needs one coefficient".into(),
        ));
    }
    let point = |x| Vector::from_element(1, x);
    let score = |x| {
        crate::ensure_finite_computation(
            problem.gradient(&point(x))[0],
            "nonfinite scalar derivative",
        )
    };
    if score(lower)? >= 0. {
        return Ok((point(lower), 0));
    }
    if score(upper)? <= 0. {
        return Ok((point(upper), 0));
    }
    let mut iterations = 0;
    let x = BrentSolver::new(1e-12, limit)?.solve_in_bracket(
        |v| {
            if v > lower && v < upper {
                iterations += 1;
            }
            score(v)
        },
        lower,
        upper,
    )?;
    Ok((point(x), iterations))
}

pub(super) fn minimize(
    problem: &BoxProblem<'_>,
    start: Vector,
    method: BoundOptimizer,
    tol: &Vector,
    limit: usize,
) -> Result<(Vector, usize)> {
    match method {
        BoundOptimizer::ActiveSet => super::active::solve(problem, start, tol, limit),
        BoundOptimizer::Scalar => scalar(problem, limit),
        BoundOptimizer::Simplex => simplex(problem, start, tol, limit),
        BoundOptimizer::Lbfgs | BoundOptimizer::Bfgs => {
            projected_search(problem, start, method == BoundOptimizer::Bfgs, tol, limit)
        }
    }
}
