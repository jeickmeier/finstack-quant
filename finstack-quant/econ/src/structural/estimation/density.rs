//! Resolve named free parameters, normalize bounded priors and map coordinates.
//!
//! Optimization evaluates the natural density at a decoded point. Posterior
//! transitions also need the change-of-variables Jacobian. Prior proposals
//! start inside the declared bounds but can still fail policy validation.

use super::{measurements::Sample, types::*};
use crate::{
    LinearStateSpec, ModelSpec, PolicySpec, check_finite, check_names,
    linear_states::state_likelihood, structural::dynamics::Linear,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log},
        random::Pcg64Rng,
        special_functions::{norm_cdf, standard_normal_inv_cdf},
    },
};

pub(super) fn invalid(s: &str) -> Error {
    Error::Validation(format!("Structural estimation: {s}"))
}
pub(super) const LOG_TAU: f64 = 1.8378770664093453;

pub(super) struct Axis {
    index: usize,
    pub lower: f64,
    pub upper: f64,
    prior: Option<StructuralPrior>,
    cdf: f64,
    mass: f64,
}

impl Axis {
    fn new(spec: &EstimationSpec, p: &EstimatedParameter) -> Result<Self> {
        let index = spec
            .model
            .parameters
            .iter()
            .position(|v| v.name == p.name)
            .ok_or_else(|| invalid("unknown free parameter"))?;
        let par = &spec.model.parameters[index];
        let lower = par.lower.unwrap_or(f64::NEG_INFINITY);
        let upper = par.upper.unwrap_or(f64::INFINITY);
        if !(lower < par.value && par.value < upper) {
            return Err(invalid("invalid initial parameter or bounds"));
        }
        let (cdf, mass) = match p.prior {
            Some(StructuralPrior::Uniform) => (0., upper - lower),
            Some(StructuralPrior::Normal { mean, sd }) => {
                if !mean.is_finite() || !sd.is_finite() || sd <= 0. {
                    return Err(invalid("invalid Gaussian prior"));
                }
                let a = if lower.is_finite() {
                    norm_cdf((lower - mean) / sd)?
                } else {
                    0.
                };
                let b = if upper.is_finite() {
                    norm_cdf((upper - mean) / sd)?
                } else {
                    1.
                };
                (a, b - a)
            }
            None if spec.method == EstimationMethod::PosteriorMode
                || spec.sampler.is_some()
                || spec.tempering.is_some() =>
            {
                return Err(invalid("posterior inference requires proper priors"));
            }
            None => (0., 1.),
        };
        if !(mass > 0. && mass.is_finite()) {
            return Err(invalid("prior mass must be positive and finite"));
        }
        Ok(Self {
            index,
            lower,
            upper,
            prior: p.prior.clone(),
            cdf,
            mass,
        })
    }
    fn encode(&self, x: f64) -> f64 {
        match (self.lower.is_finite(), self.upper.is_finite()) {
            (true, true) => log(x - self.lower) - log(self.upper - x),
            (true, false) => log(x - self.lower),
            (false, true) => log(self.upper - x),
            _ => x,
        }
    }
    fn decode(&self, z: f64) -> f64 {
        match (self.lower.is_finite(), self.upper.is_finite()) {
            (true, true) if z < 0. => self.lower + (self.upper - self.lower) / (1. + exp(-z)),
            (true, true) => self.upper - (self.upper - self.lower) / (1. + exp(z)),
            (true, false) => self.lower + exp(z),
            (false, true) => self.upper - exp(z),
            _ => z,
        }
    }
    fn jacobian(&self, x: f64) -> f64 {
        match (self.lower.is_finite(), self.upper.is_finite()) {
            (true, true) => {
                log(x - self.lower) + log(self.upper - x) - log(self.upper - self.lower)
            }
            (true, false) => log(x - self.lower),
            (false, true) => log(self.upper - x),
            _ => 0.,
        }
    }
    fn prior(&self, x: f64) -> f64 {
        let log_density = match self.prior {
            Some(StructuralPrior::Normal { mean, sd }) => {
                let z = (x - mean) / sd;
                -0.5 * (LOG_TAU + z * z) - log(sd)
            }
            _ => 0.,
        };
        log_density - log(self.mass)
    }
    fn draw(&self, rng: &mut Pcg64Rng) -> Result<f64> {
        let u = rng.uniform().max(f64::EPSILON);
        match self.prior {
            Some(StructuralPrior::Uniform) => Ok(self.lower + u * self.mass),
            Some(StructuralPrior::Normal { mean, sd }) => {
                Ok(mean + sd * standard_normal_inv_cdf(self.cdf + u * self.mass)?)
            }
            None => Err(invalid("missing prior")),
        }
    }
    pub(super) fn delta(&self, x: f64, scale: f64) -> Result<f64> {
        let step = (x.abs().max(1.) * scale).min((x - self.lower).min(self.upper - x) * 0.25);
        if step <= f64::EPSILON * x.abs().max(1.) {
            return Err(invalid("parameter too close to bound for derivatives"));
        }
        Ok(step)
    }
}

pub(super) struct Problem<'a> {
    pub spec: &'a EstimationSpec,
    pub axes: Vec<Axis>,
    pub sample: Sample,
}

impl<'a> Problem<'a> {
    pub(super) fn new(spec: &'a EstimationSpec) -> Result<Self> {
        if spec.parameters.len() > crate::optimize::MAX_PARAMETERS
            || (spec.parameters.is_empty()
                && (spec.method != EstimationMethod::Evaluate
                    || spec.sampler.is_some()
                    || spec.tempering.is_some()))
        {
            return Err(invalid("estimation requires 1 to 32 free parameters"));
        }
        check_names(
            &spec
                .parameters
                .iter()
                .map(|v| v.name.clone())
                .collect::<Vec<_>>(),
            false,
        )?;
        let axes = spec
            .parameters
            .iter()
            .map(|v| Axis::new(spec, v))
            .collect::<Result<_>>()?;
        let sample = Sample::new(spec)?;
        Ok(Self { spec, axes, sample })
    }
    pub(super) fn encode(&self, x: &[f64]) -> Vec<f64> {
        self.axes.iter().zip(x).map(|(a, &x)| a.encode(x)).collect()
    }
    pub(super) fn decode(&self, z: &[f64]) -> Vec<f64> {
        self.axes.iter().zip(z).map(|(a, &z)| a.decode(z)).collect()
    }
    pub(super) fn prior(&self, x: &[f64]) -> f64 {
        self.axes.iter().zip(x).map(|(a, &x)| a.prior(x)).sum()
    }
    pub(super) fn jacobian(&self, x: &[f64]) -> f64 {
        self.axes.iter().zip(x).map(|(a, &x)| a.jacobian(x)).sum()
    }
    pub(super) fn draw(&self, rng: &mut Pcg64Rng) -> Result<Vec<f64>> {
        self.axes.iter().map(|a| a.draw(rng)).collect()
    }
    pub(super) fn start(&self) -> Vec<f64> {
        self.axes
            .iter()
            .map(|a| self.spec.model.parameters[a.index].value)
            .collect()
    }
    pub(super) fn model(&self, x: &[f64]) -> Result<ModelSpec> {
        check_finite(x)?;
        let mut model = self.spec.model.clone();
        for (a, &x) in self.axes.iter().zip(x) {
            if !(a.lower < x && x < a.upper) {
                return Err(invalid("proposal outside parameter bounds"));
            }
            model.parameters[a.index].value = x;
        }
        Ok(model)
    }
    pub(super) fn realize(
        &self,
        x: &[f64],
    ) -> Result<(Linear, LinearStateSpec, super::measurements::Mat)> {
        let policy = Linear::solve(&PolicySpec::new(self.model(x)?))?;
        if !policy.fit.stationary {
            return Err(invalid("requires a stationary solution"));
        }
        let (system, map) = self
            .sample
            .system(&policy.a, &policy.b, &policy.fit.levels)?;
        Ok((policy, system, map))
    }
    pub(super) fn likelihood(&self, x: &[f64]) -> Result<f64> {
        state_likelihood(&self.realize(x)?.1)
    }
    pub(super) fn objective(&self, x: &[f64]) -> Result<f64> {
        let posterior = self.spec.method == EstimationMethod::PosteriorMode;
        Ok(self.likelihood(x)? + if posterior { self.prior(x) } else { 0. })
    }
}
