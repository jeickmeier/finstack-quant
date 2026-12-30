use super::{
    adapters::{news, reference, transform},
    bank,
    kernel::*,
    moments,
    types::*,
};
use crate::{check_finite, ensure_finite_computation};
use finstack_quant_core::Result;

/// Project a common policy shift across dated causal responses.
///
/// Solves the weighted least-squares problem jointly across posterior support
/// points. A supplied rule replaces the optimality equations, while losses are
/// still evaluated on the resulting path. Exact rules require implementability
/// at every support point. Singular unconstrained designs use minimum norm.
///
/// # Arguments
///
/// * `spec` - Decision and information dates, ordered axes and units, forecast
///   baseline and causal responses, optional rule, loss, bounds and posterior
///   support. Date-major rows follow the caller's date order. A one-unit shift
///   changes the path by the corresponding response column.
pub fn counterfactual(spec: &CounterfactualSpec) -> Result<CounterfactualFit> {
    let s = spec;
    validate(s)?;
    let reference = transform(s, reference(s)?)?;
    let (points, bank) = bank::support(s, &reference)?;
    let kernel = Kernel::new(s)?;
    let bounds = Bounds::new(s);
    let choice = kernel.solve(&points, &bounds)?;
    let x = &choice.x;
    let n = s.baseline.len();
    let mut path = Vector::zeros(n);
    let mut baseline_loss = 0.;
    let mut loss = 0.;
    for p in &points {
        let y = &p.base + &p.r * x;
        baseline_loss += p.weight * kernel.loss(&p.base);
        loss += p.weight * kernel.loss(&y);
        path += y * p.weight;
    }
    check_finite(path.iter().chain([&loss, &baseline_loss]))?;
    let uncertainty = if !s.draws.is_empty() || bank.is_some() {
        Some(risk(&kernel, &bounds, &points, x, &path, loss)?)
    } else {
        None
    };
    let (lower, upper) = endpoints(s, x)?;
    let spanning_error = if let Some(c) = &s.comparison {
        let count = c.first().map_or(0, Vec::len);
        guard(count.max(n).max(x.len()), 1)?;
        let desired = matrix(c, n, count)?;
        let (loading, _) = projection(&reference, &desired)?;
        Some(ensure_finite_computation(
            (&reference * loading - desired).amax(),
            "policy span error",
        )?)
    } else {
        None
    };
    let moments = s
        .wold
        .as_ref()
        .map(|w| moments::evaluate(s, &kernel, &reference, w))
        .transpose()?;
    let plans = revisions(s, &kernel, x)?;
    Ok(CounterfactualFit {
        decision: s.decision,
        vintage: s.vintage,
        dates: s.dates.clone(),
        outcomes: s.outcomes.clone(),
        instruments: s.instruments.clone(),
        units: s.units.clone(),
        shifts: x.as_slice().to_vec(),
        path: path.as_slice().to_vec(),
        responses: rows(&reference),
        baseline_loss,
        loss,
        rank: choice.rank,
        errors: choice.errors,
        exact: choice.exact,
        active_lower: Bounds::active(&bounds.lo, x),
        active_upper: Bounds::active(&bounds.hi, x),
        spanning_error,
        lower,
        upper,
        uncertainty,
        bank,
        moments,
        plans,
    })
}

fn risk(
    kernel: &Kernel,
    bounds: &Bounds,
    points: &[Point],
    x: &Vector,
    path: &Vector,
    loss: f64,
) -> Result<ProjectionRisk> {
    let groups = points.last().map_or(0, |p| p.group + 1);
    let mut centers = vec![Vector::zeros(path.len()); groups];
    let mut masses = vec![0.; groups];
    let mut conditional_shifts = Vec::with_capacity(points.len());
    let mut minimum = 0.;
    for p in points {
        centers[p.group] += (&p.base + &p.r * x) * p.weight;
        masses[p.group] += p.weight;
        let local = Point {
            weight: 1.,
            r: p.r.clone(),
            base: p.base.clone(),
            group: p.group,
        };
        let choice = kernel.solve(&[local], bounds)?;
        minimum += kernel.loss(&(&p.base + &p.r * &choice.x)) * p.weight;
        conditional_shifts.push(choice.x.as_slice().to_vec());
    }
    let mut between = Vector::zeros(path.len());
    let mut within = Vector::zeros(path.len());
    for (mean, w) in centers.iter_mut().zip(masses) {
        if w > 0. {
            *mean /= w;
            between += (&*mean - path).map(|x| x * x) * w;
        }
    }
    for p in points {
        let residual = &p.base + &p.r * x - &centers[p.group];
        within += residual.map(|v| v * v) * p.weight;
    }
    check_finite(within.iter().chain(between.iter()).chain([&minimum]))?;
    Ok(ProjectionRisk {
        regret: loss - minimum,
        model_variance: between.as_slice().to_vec(),
        parameter_variance: within.as_slice().to_vec(),
        conditional_shifts,
    })
}

type Endpoints = (Option<Vec<f64>>, Option<Vec<f64>>);

fn endpoints(s: &CounterfactualSpec, x: &Vector) -> Result<Endpoints> {
    let Some(interval) = &s.interval else {
        return Ok((None, None));
    };
    let n = s.baseline.len();
    let a = matrix(&interval.lower, n, x.len())?;
    let b = matrix(&interval.upper, n, x.len())?;
    let mut lo = s.baseline.clone();
    let mut hi = s.baseline.clone();
    for i in 0..n {
        for j in 0..x.len() {
            if a[(i, j)] > b[(i, j)] {
                return Err(invalid("reversed response endpoints"));
            }
            let pair = (x[j] * a[(i, j)], x[j] * b[(i, j)]);
            lo[i] += pair.0.min(pair.1);
            hi[i] += pair.0.max(pair.1);
        }
    }
    check_finite(lo.iter().chain(&hi))?;
    Ok((Some(lo), Some(hi)))
}

fn revisions(s: &CounterfactualSpec, kernel: &Kernel, x: &Vector) -> Result<Vec<PolicyPlan>> {
    let mut prev = x.clone();
    let mut when = s.decision;
    let mut vintage = s.vintage;
    let mut plans = Vec::with_capacity(s.revisions.len());
    let mut bounds = Bounds::new(s);
    for next in &s.revisions {
        if next.decision <= when
            || next.vintage > next.decision
            || next.vintage < vintage
            || next.dates != s.dates
            || !s.dates.iter().any(|d| *d > next.decision)
        {
            return Err(invalid(
                "inconsistent revision date, forecast grid or information vintage",
            ));
        }
        when = next.decision;
        vintage = next.vintage;
        let elapsed = (i64::from(when) - i64::from(s.decision)) as usize;
        let n = s.baseline.len();
        let mut r = transform(s, matrix(&next.responses, n, x.len())?)?;
        for (t, d) in s.dates.iter().enumerate() {
            if *d <= when {
                r.rows_mut(t * s.outcomes.len(), s.outcomes.len()).fill(0.);
            }
        }
        for j in 0..x.len() {
            if news(s, j) < elapsed {
                bounds.lo[j] = prev[j];
                bounds.hi[j] = prev[j];
            }
        }
        let p = Point {
            base: vector(&next.baseline, n)?,
            r,
            weight: 1.,
            group: 0,
        };
        let new = kernel.solve(std::slice::from_ref(&p), &bounds)?.x;
        let change = &new - &prev;
        let path = p.base + p.r * &new;
        check_finite(change.iter().chain(path.iter()))?;
        plans.push(PolicyPlan {
            decision: when,
            vintage,
            shifts: new.as_slice().to_vec(),
            revision: change.as_slice().to_vec(),
            path: path.as_slice().to_vec(),
            consistent: change.amax() <= 1e-8 * (1. + prev.amax()),
        });
        prev = new;
    }
    Ok(plans)
}
