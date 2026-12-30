//! Bootstrap state propagation within one calibration.
//!
//! Each cloud carries normalized log weights. Low effective sample size
//! triggers systematic resampling before the next transition. A missing
//! observation still consumes a transition and leaves its likelihood unchanged.

use super::ParticleSpec;
use crate::{
    ensure_finite_computation,
    structural::perturb::{PrunedPolicy, PrunedState},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log},
        random::Pcg64Rng,
    },
};

/// Normalize log weights in place, retaining the normalizing constant and ESS.
pub(crate) fn normalize(weights: &mut [f64]) -> Result<(f64, f64)> {
    let peak = weights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mass = weights.iter().map(|w| exp(w - peak)).sum::<f64>();
    if !mass.is_finite() || mass <= 0. {
        return Err(Error::Computation("particle weights collapsed".into()));
    }
    let log_mass = log(mass);
    let mut squares = 0.;
    for weight in weights {
        *weight = (*weight - peak) - log_mass;
        squares += exp(2. * *weight);
    }
    Ok((peak + log_mass, 1. / squares))
}

/// One random origin shared by evenly spaced points on the cumulative mass.
pub(crate) fn resample<T: Clone>(items: &mut Vec<T>, weights: &mut [f64], rng: &mut Pcg64Rng) {
    let n = items.len();
    let origin = rng.uniform();
    let mut j = 0;
    let mut sum = exp(weights[0]);
    let mut next = Vec::with_capacity(n);
    for i in 0..n {
        let target = (origin + i as f64) / n as f64;
        while target >= sum && j + 1 < n {
            j += 1;
            sum += exp(weights[j]);
        }
        next.push(items[j].clone());
    }
    *items = next;
    weights.fill(-log(n as f64));
}

pub(super) struct Transition {
    pub policy: PrunedPolicy,
    pub index: usize,
}

#[derive(Clone)]
pub(super) struct Cloud {
    pub model: usize,
    pub likelihood: f64,
    pub predicted: f64,
    pub filtered: f64,
    pub ess: f64,
    states: Vec<PrunedState>,
    weights: Vec<f64>,
}

fn observation(y: f64, level: f64, std: f64) -> f64 {
    let z = (y - level) / std;
    -0.5 * z * z - log(std) - 0.5 * log(std::f64::consts::TAU)
}

impl Transition {
    /// Deterministic surrogate used only for the first acceptance decision.
    pub(super) fn screen(&self, spec: &ParticleSpec, periods: usize) -> Result<f64> {
        let mut state = self.policy.initial(&spec.initial)?;
        let zeros = vec![0.; self.policy.shocks.len()];
        let mut score = 0.;
        for y in &spec.observations[..periods] {
            let level = self.policy.advance(&mut state, &zeros)?[self.index];
            if let Some(value) = y {
                score += observation(*value, level, spec.measurement_std);
            }
        }
        ensure_finite_computation(score, "nonfinite particle screening likelihood")
    }
}

impl Cloud {
    pub(super) fn new(
        spec: &ParticleSpec,
        law: &Transition,
        model: usize,
        count: usize,
    ) -> Result<Self> {
        Ok(Self {
            model,
            likelihood: 0.,
            predicted: 0.,
            filtered: 0.,
            ess: count as f64,
            states: vec![law.policy.initial(&spec.initial)?; count],
            weights: vec![-log(count as f64); count],
        })
    }

    pub(super) fn advance(
        &mut self,
        spec: &ParticleSpec,
        law: &Transition,
        y: Option<f64>,
        rng: &mut Pcg64Rng,
    ) -> Result<f64> {
        let count = self.states.len();
        if self.ess < spec.resample_fraction * count as f64 {
            resample(&mut self.states, &mut self.weights, rng);
            self.ess = count as f64;
        }
        let mut draws = vec![0.; law.policy.shocks.len()];
        let mut levels = Vec::with_capacity(count);
        self.predicted = 0.;
        for (state, weight) in self.states.iter_mut().zip(&mut self.weights) {
            for draw in &mut draws {
                *draw = rng.normal(0., 1.)?;
            }
            let level = law.policy.advance(state, &draws)?[law.index];
            self.predicted += exp(*weight) * level;
            if let Some(value) = y {
                *weight += observation(value, level, spec.measurement_std);
            }
            levels.push(level);
        }
        if y.is_none() {
            self.filtered = self.predicted;
            return Ok(0.);
        }
        let (increment, ess) = normalize(&mut self.weights)?;
        self.ess = ess;
        self.filtered = levels
            .iter()
            .zip(&self.weights)
            .map(|(v, w)| v * exp(*w))
            .sum();
        self.likelihood = ensure_finite_computation(
            self.likelihood + increment,
            "invalid particle log likelihood",
        )?;
        Ok(increment)
    }
}
