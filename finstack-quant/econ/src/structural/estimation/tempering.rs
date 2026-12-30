//! Continuous-prior sequential Monte Carlo with ESS-adaptive likelihood powers.
//!
//! Resample the continuous parameter population at each selected power,
//! then propose random walks in unconstrained coordinates. The Jacobian and
//! prior always have unit power. Only the likelihood is tempered.
use super::{
    density::{Problem, invalid},
    types::*,
};
use crate::{
    check_finite, check_work, check_workspace,
    structural::particles::filter::{normalize, resample},
};
use finstack_quant_core::{
    Result,
    math::{
        elementary::log,
        random::{Pcg64Rng, path_stream},
        summation::neumaier_sum,
    },
};

#[derive(Clone)]
struct Particle {
    z: Vec<f64>,
    ll: f64,
    prior: f64,
}

impl Particle {
    fn new(problem: &Problem<'_>, x: &[f64]) -> Result<Self> {
        let ll = problem.likelihood(x)?;
        let prior = problem.prior(x) + problem.jacobian(x);
        check_finite(&[ll, prior])?;
        Ok(Self {
            z: problem.encode(x),
            ll,
            prior,
        })
    }
    fn mutate(
        &mut self,
        problem: &Problem<'_>,
        power: f64,
        width: f64,
        rng: &mut Pcg64Rng,
    ) -> Result<bool> {
        let z = self
            .z
            .iter()
            .map(|&v| rng.normal(v, width))
            .collect::<Result<Vec<_>>>()?;
        let Ok(next) = Self::new(problem, &problem.decode(&z)) else {
            return Ok(false);
        };
        let delta = power * (next.ll - self.ll) + (next.prior - self.prior);
        if log(rng.uniform().max(f64::MIN_POSITIVE)) < delta {
            *self = next;
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

fn stage(
    items: &[Particle],
    weights: &mut [f64],
    power: f64,
    target: f64,
) -> Result<(f64, f64, f64)> {
    let mut reweight = |beta: f64| -> Result<(f64, f64)> {
        for (w, item) in weights.iter_mut().zip(items) {
            *w = (beta - power) * item.ll;
        }
        normalize(weights)
    };
    let (mass, ess) = reweight(1.)?;
    if ess >= target {
        return Ok((1., mass, ess));
    }
    let mut low = power;
    let mut high = 1.;
    for _ in 0..52 {
        let mid = 0.5 * (low + high);
        if reweight(mid)?.1 < target {
            high = mid
        } else {
            low = mid
        }
    }
    if low <= power {
        return Err(invalid("tempering stalled at collapsed weights"));
    }
    let (mass, ess) = reweight(low)?;
    Ok((low, mass, ess))
}

pub(super) fn run(
    problem: &Problem<'_>,
    s: &ModelTempering,
    posterior: Option<&ModelPosterior>,
    laplace: Option<f64>,
) -> Result<TemperedEstimate> {
    let n = s.particles;
    let p = problem.axes.len();
    if n < 2
        || s.max_stages == 0
        || !(s.ess_fraction > 0.
            && s.ess_fraction < 1.
            && s.step_size.is_finite()
            && s.step_size > 0.)
    {
        return Err(invalid("invalid continuous tempering controls"));
    }
    check_workspace(
        n.saturating_mul(32 + 8 * p)
            .saturating_add(s.max_stages.saturating_mul(12)),
    )?;
    check_work(
        n.saturating_mul(s.max_stages.saturating_add(1))
            .saturating_mul(problem.sample.work.saturating_add(54)),
        "continuous structural tempering",
    )?;
    let mut rng = Pcg64Rng::new(u64::from(s.seed), path_stream(u64::MAX));
    let mut items = Vec::with_capacity(n);
    let mut weights = Vec::with_capacity(n);
    let mut valid = 0;
    for _ in 0..n {
        let x = problem.draw(&mut rng)?;
        match Particle::new(problem, &x) {
            Ok(item) => {
                items.push(item);
                weights.push(0.);
                valid += 1;
            }
            Err(_) => {
                items.push(Particle {
                    z: vec![],
                    ll: f64::NEG_INFINITY,
                    prior: f64::NEG_INFINITY,
                });
                weights.push(f64::NEG_INFINITY);
            }
        }
    }
    if valid < 2 {
        return Err(invalid("structural prior weights collapsed"));
    }
    let mut result = TemperedEstimate {
        prior_feasible: valid as f64 / n as f64,
        temperatures: vec![],
        ess: vec![],
        move_rate: vec![],
        log_evidence: log(valid as f64 / n as f64),
        mean: vec![],
        draws: None,
        warnings: vec![],
    };
    if valid < n {
        normalize(&mut weights)?;
        resample(&mut items, &mut weights, &mut rng);
        if items.iter().any(|item| !item.ll.is_finite()) {
            return Err(invalid("infeasible parameter survived prior resampling"));
        }
    }
    let mut beta = 0.;
    while beta < 1. {
        if result.temperatures.len() >= s.max_stages {
            return Err(invalid("maximum tempering stages reached before posterior"));
        }
        let (next, mass, ess) = stage(&items, &mut weights, beta, s.ess_fraction * n as f64)?;
        result.log_evidence += mass - log(n as f64);
        result.temperatures.push(next);
        result.ess.push(ess);
        resample(&mut items, &mut weights, &mut rng);
        let mut accepted = 0;
        for item in &mut items {
            accepted += usize::from(item.mutate(problem, next, s.step_size, &mut rng)?);
        }
        result.move_rate.push(accepted as f64 / n as f64);
        beta = next;
    }
    let draws = items
        .iter()
        .map(|v| problem.decode(&v.z))
        .collect::<Vec<_>>();
    for j in 0..p {
        result
            .mean
            .push(neumaier_sum(draws.iter().map(|row| row[j]))? / n as f64);
    }
    result.draws = s.retain.then_some(draws);
    check_finite(&[result.log_evidence])?;
    if result.prior_feasible < 0.9
        || result.ess.iter().any(|&v| v < 10.)
        || result.move_rate.iter().any(|&v| v < 0.05)
    {
        result
            .warnings
            .push("Poor overlap, low effective particle count or low move rate".into());
    }
    if [
        laplace,
        posterior.and_then(|v| v.bridge),
        posterior.and_then(|v| v.geweke),
    ]
    .into_iter()
    .flatten()
    .any(|v| (result.log_evidence - v).abs() > 1.)
    {
        result
            .warnings
            .push("Tempered evidence differs from another estimate by over one log unit".into());
    }
    Ok(result)
}
