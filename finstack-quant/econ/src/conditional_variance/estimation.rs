//! Conditional density maximization, observed Hessian and cumulative score diagnostics.
//!
//! The optimizer works in transformed coordinates. Keep parameter names,
//! link derivatives and both covariance axes in the same free-parameter order
//! when reporting uncertainty in the original units.

use super::{
    ConditionalVarianceSpec, VarianceEstimation, VarianceInference, VarianceLaw, VarianceModel,
    dynamics::{Engine, Parameters},
};
use crate::{check_work, check_workspace, optimize};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log},
        special_functions::logistic,
        summation::neumaier_sum,
    },
};
use nalgebra::DMatrix;
use std::cell::Cell;

#[derive(Clone, Copy)]
enum Link {
    Linear(f64),
    Above(f64),
    Interval(f64, f64),
}
impl Link {
    fn encode(self, value: f64) -> Result<f64> {
        let point = match self {
            Self::Linear(scale) => value / scale,
            Self::Above(offset) => log(value - offset),
            Self::Interval(lo, hi) => log((value - lo) / (hi - value)),
        };
        if point.is_finite() {
            Ok(point)
        } else {
            Err(Error::Validation(
                "volatility estimation requires an interior start for each free parameter".into(),
            ))
        }
    }
    fn decode(self, point: f64) -> Result<(f64, f64)> {
        Ok(match self {
            Self::Linear(scale) => (point * scale, scale),
            Self::Above(offset) => (offset + exp(point), exp(point)),
            Self::Interval(lo, hi) => {
                let z = logistic(point)?;
                (lo + (hi - lo) * z, (hi - lo) * z * (1. - z))
            }
        })
    }
}

type Slot<'a> = (String, Link, &'a mut f64);
fn lags<'a>(out: &mut Vec<Slot<'a>>, name: &str, values: &'a mut [f64], link: Link) {
    out.extend(
        values
            .iter_mut()
            .enumerate()
            .map(|(i, v)| (format!("{name}_{}", i + 1), link, v)),
    );
}
fn fields(p: &mut Parameters, options: VarianceEstimation, scale: f64) -> Vec<Slot<'_>> {
    use Link::*;
    use VarianceModel::*;
    let direct = Linear(1.);
    let slope = Interval(0., 1.);
    let mut result = Vec::new();
    if options.estimate_mean {
        result.push(("mean".into(), Linear(scale), &mut p.mean));
    }
    let intercept = if matches!(p.model, Egarch { .. } | Fiegarch { .. }) {
        direct
    } else {
        Above(0.)
    };
    result.push(("omega".into(), intercept, &mut p.omega));
    match &mut p.model {
        Arch { alpha } => lags(&mut result, "alpha", alpha, slope),
        Garch { alpha, beta } => {
            lags(&mut result, "alpha", alpha, slope);
            lags(&mut result, "beta", beta, slope);
        }
        Gjr { alpha, beta, gamma } => {
            lags(&mut result, "alpha", alpha, Above(0.));
            lags(&mut result, "gamma", gamma, direct);
            lags(&mut result, "beta", beta, slope);
        }
        Egarch { alpha, beta, gamma } => {
            lags(&mut result, "alpha", alpha, direct);
            lags(&mut result, "gamma", gamma, direct);
            let link = if beta.len() == 1 {
                Interval(-1., 1.)
            } else {
                direct
            };
            lags(&mut result, "beta", beta, link);
        }
        Aparch {
            alpha,
            beta,
            gamma,
            delta,
        } => {
            lags(&mut result, "alpha", alpha, Above(0.));
            lags(&mut result, "gamma", gamma, Interval(-1., 1.));
            lags(&mut result, "beta", beta, slope);
            result.push(("delta".into(), Above(0.), delta));
        }
        Igarch { alpha } => result.push(("alpha".into(), slope, alpha)),
        Component {
            alpha,
            beta,
            rho,
            phi,
            ..
        } => result.extend([
            ("alpha".into(), slope, alpha),
            ("beta".into(), slope, beta),
            ("rho".into(), slope, rho),
            ("phi".into(), slope, phi),
        ]),
        Figarch { phi, d, beta, .. } => result.extend([
            ("phi".into(), Interval(0., 0.5), phi),
            ("d".into(), slope, d),
            ("beta".into(), slope, beta),
        ]),
        Fiegarch {
            alpha,
            gamma,
            d,
            beta,
            ..
        } => result.extend([
            ("alpha".into(), direct, alpha),
            ("gamma".into(), direct, gamma),
            ("d".into(), Interval(0., 0.5), d),
            ("beta".into(), Interval(-1., 1.), beta),
        ]),
    }
    if options.estimate_shape {
        match &mut p.distribution {
            VarianceLaw::Normal => {}
            VarianceLaw::StudentT { nu } => result.push(("nu".into(), Above(2.), nu)),
            VarianceLaw::GeneralizedError { shape } => {
                result.push(("shape".into(), Above(0.), shape))
            }
        }
    }
    result
}

struct Likelihood<'a> {
    spec: &'a ConditionalVarianceSpec,
    options: VarianceEstimation,
}
impl Likelihood<'_> {
    fn parameters(&self, point: &[f64]) -> Result<Parameters> {
        let mut p = Parameters::from_spec(self.spec);
        for ((_, link, value), x) in fields(&mut p, self.options, self.spec.initial_variance.sqrt())
            .into_iter()
            .zip(point)
        {
            *value = link.decode(*x)?.0;
        }
        Ok(p)
    }
    fn terms(&self, point: &[f64]) -> Result<Vec<f64>> {
        let p = self.parameters(point)?;
        let engine = Engine::new(&p, self.spec.initial_variance)?;
        Ok(engine.filter(&self.spec.y)?.terms)
    }
    fn loss(&self, point: &[f64]) -> Result<f64> {
        Ok(-neumaier_sum(self.terms(point)?)? / self.spec.y.len() as f64)
    }

    // A saturated link can hide a descent direction from a transformed
    // gradient. Probe the original coefficients independently in both
    // directions, skipping only probes outside the admissible region.
    fn check_optimum(&self, parameters: &Parameters, loss: f64, count: usize) -> Result<()> {
        let scale = self.spec.initial_variance.sqrt();
        for i in 0..count {
            for sign in [-1., 1.] {
                let mut trial = parameters.clone();
                let (_, link, value) = fields(&mut trial, self.options, scale).swap_remove(i);
                let unit = match link {
                    Link::Linear(s) => s,
                    Link::Above(_) => value.abs(),
                    Link::Interval(lo, hi) => hi - lo,
                };
                *value += sign * 1e-5 * unit;
                let Ok(trace) = Engine::new(&trial, self.spec.initial_variance)
                    .and_then(|engine| engine.filter(&self.spec.y))
                else {
                    continue;
                };
                let candidate = -neumaier_sum(trace.terms)? / self.spec.y.len() as f64;
                if candidate < loss - 1e-10 * loss.abs().max(1.) {
                    return Err(Error::Computation(
                        "variance likelihood improves under an admissible coefficient perturbation"
                            .into(),
                    ));
                }
            }
        }
        Ok(())
    }
}

fn rows(m: &DMatrix<f64>) -> Vec<Vec<f64>> {
    m.row_iter().map(|r| r.iter().copied().collect()).collect()
}
fn info_error() -> Error {
    Error::Computation("unidentified or nonpositive likelihood information".into())
}

fn inference(likelihood: &Likelihood<'_>, point: &[f64]) -> Result<VarianceInference> {
    let mut p = likelihood.parameters(point)?;
    let mut names = Vec::new();
    let mut slopes = Vec::new();
    for ((name, link, _), &z) in fields(
        &mut p,
        likelihood.options,
        likelihood.spec.initial_variance.sqrt(),
    )
    .into_iter()
    .zip(point)
    {
        names.push(name);
        slopes.push(link.decode(z)?.1);
    }
    let k = point.len();
    let n = likelihood.spec.y.len();
    let mut hessian = DMatrix::zeros(k, k);
    let mut scores = DMatrix::zeros(n, k);
    let base = likelihood.terms(point)?;
    let mut probe = point.to_vec();
    let delta = 1e-4;
    // Differentiate the individual contributions before summation to
    // limit cancellation in the total observed information.
    for i in 0..k {
        probe[i] = point[i] + delta;
        let hi = likelihood.terms(&probe)?;
        probe[i] = point[i] - delta;
        let lo = likelihood.terms(&probe)?;
        probe[i] = point[i];
        for t in 0..n {
            scores[(t, i)] = (hi[t] - lo[t]) / (2. * delta);
        }
        hessian[(i, i)] =
            neumaier_sum((0..n).map(|t| (base[t] - hi[t]) + (base[t] - lo[t])))? / (delta * delta);
        for j in 0..i {
            let mut terms = vec![0.; n];
            for (a, b) in [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)] {
                probe[i] = point[i] + a * delta;
                probe[j] = point[j] + b * delta;
                for (total, value) in terms.iter_mut().zip(likelihood.terms(&probe)?) {
                    *total -= a * b * value;
                }
            }
            probe[i] = point[i];
            probe[j] = point[j];
            let cross = neumaier_sum(terms)? / (4. * delta * delta);
            hessian[(i, j)] = cross;
            hessian[(j, i)] = cross;
        }
    }
    let opg = scores.transpose() * &scores;
    let mut jac = DMatrix::zeros(k, k);
    for (i, slope) in slopes.into_iter().enumerate() {
        jac[(i, i)] = slope;
    }
    let influence = hessian.cholesky().ok_or_else(info_error)?.solve(&jac);
    let ordinary = &jac * &influence;
    let robust = influence.transpose() * &opg * &influence;
    if ordinary.iter().chain(robust.iter()).any(|v| !v.is_finite())
        || (0..k).any(|i| ordinary[(i, i)] <= 0. || robust[(i, i)] <= 0. || opg[(i, i)] <= 0.)
    {
        return Err(info_error());
    }
    // Nyblom's cumulative score process, bridged for the small numerical
    // score left by the optimizer. Both information matrices are sums.
    for mut col in scores.column_iter_mut() {
        let mean = col.sum() / n as f64;
        let mut running = 0.;
        for x in col.iter_mut() {
            running += *x - mean;
            *x = running;
        }
    }
    let integrated = scores.transpose() * &scores / n as f64;
    let stability = (0..k)
        .map(|i| integrated[(i, i)] / opg[(i, i)])
        .collect::<Vec<_>>();
    let joint_stability = opg.cholesky().map(|c| c.solve(&integrated).trace());
    if stability
        .iter()
        .chain(joint_stability.iter())
        .any(|v| !v.is_finite() || *v < 0.)
    {
        return Err(info_error());
    }
    Ok(VarianceInference {
        names,
        hessian_covariance: rows(&ordinary),
        robust_covariance: rows(&robust),
        hessian_errors: ordinary.diagonal().iter().map(|v| v.sqrt()).collect(),
        robust_errors: robust.diagonal().iter().map(|v| v.sqrt()).collect(),
        stability,
        joint_stability,
    })
}

pub(super) fn estimate(
    spec: &ConditionalVarianceSpec,
    options: VarianceEstimation,
    warnings: &mut Vec<String>,
) -> Result<(Parameters, usize, Option<VarianceInference>)> {
    let n = spec.y.len();
    if n < 12
        || spec.y.iter().all(|v| (v - spec.y[0]).abs() <= 0.)
        || options.estimate_shape && matches!(spec.distribution, VarianceLaw::Normal)
    {
        return Err(Error::Validation("variance fitting requires at least twelve varying returns and an estimable shape if requested".into()));
    }
    // With a free intercept FIGARCH needs three distinguishable weights
    // for phi, beta and d. The first FIEGARCH weight is constant in d.
    let width = spec.model.memory();
    let identifiable = match spec.model {
        VarianceModel::Figarch { .. } => width >= 3,
        VarianceModel::Fiegarch { .. } => width >= 2,
        _ => width < optimize::MAX_PARAMETERS,
    };
    if !identifiable {
        return Err(Error::Validation(
            "lag order or fractional truncation cannot support joint variance estimation".into(),
        ));
    }
    if !options.estimate_mean
        && !matches!(
            spec.model,
            VarianceModel::Egarch { .. } | VarianceModel::Fiegarch { .. }
        )
        && spec
            .y
            .iter()
            .all(|v| (v - spec.mean).abs().to_bits() == (spec.y[0] - spec.mean).abs().to_bits())
    {
        return Err(Error::Validation(
            "fixed-mean squared shocks have no variation".into(),
        ));
    }
    let mut start = Parameters::from_spec(spec);
    Engine::new(&start, spec.initial_variance)?;
    let point = fields(&mut start, options, spec.initial_variance.sqrt())
        .into_iter()
        .map(|(_, link, value)| link.encode(*value))
        .collect::<Result<Vec<f64>>>()?;
    let k = point.len();
    if k > optimize::MAX_PARAMETERS || n <= k + 1 {
        return Err(Error::Validation(
            "too many conditional variance parameters for this sample".into(),
        ));
    }
    check_workspace(n.saturating_mul(k + 18))?;
    // Reserve Hessian and optimality evaluations. Charge each actual
    // line-search and gradient probe so work scales with convergence.
    let per_call = n.saturating_mul(width);
    let work = Cell::new(per_call.saturating_mul(2 * k * k + 2 * k + 1));
    check_work(work.get(), "variance likelihood")?;
    let likelihood = Likelihood { spec, options };
    let result = optimize::minimize(&point, |z| {
        work.set(work.get().saturating_add(per_call));
        if work.get() > crate::MAX_WORK {
            return f64::INFINITY;
        }
        likelihood.loss(z).unwrap_or(f64::INFINITY)
    });
    check_work(work.get(), "variance likelihood")?;
    let fit = result?;
    let parameters = likelihood.parameters(&fit.point)?;
    likelihood.check_optimum(&parameters, fit.value, k)?;
    let info = match inference(&likelihood, &fit.point) {
        Ok(info) => {
            if info.joint_stability.is_none() {
                warnings.push("Joint stability unavailable for singular score information".into());
            }
            Some(info)
        }
        Err(Error::Validation(_) | Error::Computation(_)) => {
            warnings.push(
                "Likelihood inference unavailable at a boundary or with unresolved curvature"
                    .into(),
            );
            None
        }
        Err(error) => return Err(error),
    };
    Ok((parameters, fit.iterations, info))
}
