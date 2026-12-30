use super::{CompiledModel, declarations::*, program::ModelJacobian};
use crate::{check_finite, check_work};
use finstack_quant_core::{Error, Result};
use nalgebra::{DMatrix, DVector};

type Matrix = DMatrix<f64>;
type Vector = DVector<f64>;

fn failure(model: &CompiledModel, residual: &Vector, reason: &str) -> Error {
    let i = residual.iamax();
    Error::Computation(format!(
        "Steady state {reason} at {} (scaled residual {})",
        model.labels[i], residual[i]
    ))
}
fn scale(raw: &[f64], model: &CompiledModel) -> Result<Vector> {
    let r = Vector::from_iterator(raw.len(), raw.iter().zip(&model.scales).map(|(x, s)| x / s));
    check_finite(r.as_slice())?;
    Ok(r)
}
fn scaled_matrix(raw: &[f64], model: &CompiledModel, spec: &ModelSpec) -> Result<Matrix> {
    let n = model.labels.len();
    let m = Matrix::from_fn(n, n, |i, j| {
        raw[i * n + j] * spec.variables[j].scale / model.scales[i]
    });
    check_finite(m.as_slice())?;
    Ok(m)
}
fn charge(work: &mut usize, cost: usize) -> Result<()> {
    *work = work.saturating_add(cost);
    check_work(*work, "steady-state solution")
}
// A unit root has singular static derivatives despite a regular dated
// system. A nonzero determinant at any point proves normal rank. A degree
// 2n determinant needs at most 2n+1 distinct evaluations in exact arithmetic.
fn regular(
    j: &ModelJacobian,
    model: &CompiledModel,
    spec: &ModelSpec,
    work: &mut usize,
) -> Result<()> {
    let n = model.labels.len();
    for r in 0..=2 * n {
        charge(work, n.saturating_pow(3))?;
        let z = match r {
            0 => 1.,
            1 => 0.,
            2 => -1.,
            _ => (if r.is_multiple_of(2) { 1. } else { -1. }) * (((r - 1) / 2) as f64 / n as f64),
        };
        let raw: Vec<_> = (0..n * n)
            .map(|i| j.lag[i] + z * (j.current[i] + z * j.lead[i]))
            .collect();
        let a = scaled_matrix(&raw, model, spec)?;
        let max = a.amax();
        if max > 0. && a.full_piv_lu().u().diagonal().amin() > max * (n as f64) * 64. * f64::EPSILON
        {
            return Ok(());
        }
    }
    Err(invalid(format!(
        "underdetermined or singular dated equations {:?}",
        model.labels
    )))
}

// Powell's dogleg in scaled coordinates. On a singular linearization the
// Cauchy segment is still available if the merit gradient is nonzero.
fn dogleg(a: &Matrix, f: &Vector, radius: f64) -> Option<Vector> {
    let newton = a.clone().lu().solve(&(-f));
    if let Some(p) = &newton
        && p.norm() <= radius
    {
        return newton;
    }
    let descent = -(a.transpose() * f);
    let norm = descent.norm();
    if !(norm > 0. && norm.is_finite()) {
        return None;
    }
    let unit = descent / norm;
    let length = norm / (a * &unit).norm_squared();
    if length >= radius {
        return Some(unit * radius);
    }
    let c = unit * length;
    let Some(p) = newton else {
        return Some(c);
    };
    let edge = p - &c;
    let beta = c.dot(&edge);
    let squared = edge.norm_squared();
    let room = (radius * radius - c.norm_squared()).max(0.);
    let factor = room / (beta + (beta * beta + squared * room).sqrt());
    Some(c + edge * factor)
}

/// Solve a structural economy at constant levels and zero innovations.
///
/// Equations use raw residuals. Variable and equation scales normalize the
/// nonlinear solve. All accepted solutions satisfy the open bounds, the
/// scaled residual tolerance and a regular dated linearization. A supplied
/// equilibrium may select a level on a unit-root path.
///
/// # Arguments
///
/// * `spec` - Symbol declarations, postfix equations, agent choices, strict
///   domains, starting levels and numerical method. The default is Newton
///   with a scaled residual tolerance of 1e−10 and up to 100 steps.
///
/// # Errors
///
/// Rejects inconsistent symbols, shapes or timing, infeasible levels,
/// singular systems, unresolved residuals and excessive memory or work.
pub fn steady_state(spec: &ModelSpec) -> Result<SteadyStateFit> {
    equilibrium(spec, true)
}

/// Let the policy pencil distinguish coincident zeros and indeterminacy.
///
/// # Arguments
///
/// * `spec` - Economy to solve before policy-specific rank classification.
pub(crate) fn linearize(spec: &ModelSpec) -> Result<SteadyStateFit> {
    equilibrium(spec, false)
}

fn equilibrium(spec: &ModelSpec, check_rank: bool) -> Result<SteadyStateFit> {
    let model = CompiledModel::new(spec)?;
    let n = spec.variables.len();
    let zero = vec![0.; spec.shocks.len()];
    let mut x: Vec<_> = spec.variables.iter().map(|v| v.initial).collect();
    let mut radius = 1.;
    let mut work = 0usize;
    let evaluation = model
        .rows
        .iter()
        .map(|row| row.operations)
        .sum::<usize>()
        .saturating_add(n.saturating_mul(3 * n + zero.len()));
    let mut iteration = 0;
    loop {
        charge(&mut work, evaluation.saturating_mul(2))?;
        let j = model.jacobian(&x, &x, &x, &zero)?;
        let f = scale(&j.residuals, &model)?;
        let jacobian: Vec<_> = (0..n * n)
            .map(|i| j.lag[i] + j.current[i] + j.lead[i])
            .collect();
        check_finite(&jacobian)?;
        if f.amax() <= spec.tolerance {
            if check_rank {
                regular(&j, &model, spec, &mut work)?;
            }
            return Ok(SteadyStateFit {
                variables: spec.variables.iter().map(|v| v.name.clone()).collect(),
                shocks: spec.shocks.clone(),
                equations: model.labels,
                rows: model.rows,
                levels: x,
                residuals: j.residuals,
                max_residual: f.amax(),
                lag: j.lag,
                current: j.current,
                lead: j.lead,
                innovation: j.innovation,
                jacobian,
                iterations: iteration,
                solver: spec.solver,
                workspace_bytes: model.workspace * size_of::<f64>(),
            });
        }
        if spec.solver == SteadySolver::Analytic {
            return Err(failure(&model, &f, "failed analytic verification"));
        }
        if iteration == spec.max_iterations {
            return Err(failure(&model, &f, "iteration limit"));
        }
        iteration += 1;
        charge(&mut work, n.saturating_pow(3))?;
        let a = scaled_matrix(&jacobian, &model, spec)?;
        let trust = spec.solver == SteadySolver::TrustRegion;
        let mut p = if trust {
            dogleg(&a, &f, radius)
        } else {
            a.clone().lu().solve(&(-&f))
        }
        .ok_or_else(|| failure(&model, &f, "singular derivative or stationary non-root"))?;
        check_finite(p.as_slice())?;
        let merit = f.norm_squared();
        if !merit.is_finite() {
            return Err(failure(&model, &f, "nonfinite merit"));
        }
        let mut accepted = false;
        for _ in 0..48 {
            charge(&mut work, evaluation)?;
            let trial: Vec<_> = spec
                .variables
                .iter()
                .enumerate()
                .map(|(i, v)| x[i] + p[i] * v.scale)
                .collect();
            let comparison = model
                .evaluate(&trial, &trial, &trial, &zero)
                .and_then(|raw| scale(&raw, &model));
            let reduction = comparison.map_or(f64::NEG_INFINITY, |r| merit - r.norm_squared());
            let predicted = merit - (&f + &a * &p).norm_squared();
            let ratio = if predicted > 0. {
                reduction / predicted
            } else {
                f64::NEG_INFINITY
            };
            if trust {
                if ratio < 0.25 {
                    radius *= 0.25;
                } else if ratio > 0.75 && p.norm() > 0.99 * radius {
                    radius *= 2.;
                }
            }
            if ratio > 1e-4 && reduction > 0. {
                x = trial;
                accepted = true;
                break;
            }
            if trust {
                break;
            }
            p *= 0.5;
        }
        if !accepted && (!trust || radius <= f64::EPSILON) {
            return Err(failure(&model, &f, "no feasible descent"));
        }
    }
}
