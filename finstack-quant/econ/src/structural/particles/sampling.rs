//! Outer parameter weights and repeated state-filter runs.
//!
//! Chronological updates consume a date at a time. Tempering reweights the
//! same full-sample likelihood estimates by successive power increments.
//! Outer resampling follows each summary except at the final target.

use super::{
    ParticleFit, ParticleSpec, ParticleStage,
    filter::{Cloud, Transition, normalize, resample},
};
use crate::{
    check_finite, check_work, check_workspace, ensure_finite_computation,
    structural::perturb::PrunedPolicy,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log},
        random::Pcg64Rng,
    },
};

/// Estimate the likelihood and filtered observable of one structural calibration.
///
/// # Arguments
///
/// * `spec` - A [`crate::ParticleSpec`] with one unit-mass calibration, one
///   replica and at least two state particles. Set `max_particles` equal to
///   `particles`, `temperatures` to `[1.0]` and `delayed_acceptance` to false.
///   Initialize with one steady-state deviation per variable in model order.
///   Supply one level of the named observable per period after transition
///   and its measurement noise standard deviation in the same units. At
///   least one level must be observed. `None` advances time without a reading.
///
/// # Returns
///
/// One stage per date, including missing dates, the accumulated log likelihood
/// and a single calibration with unit posterior mass.
///
/// # Errors
///
/// Requires one model, one replica, equal initial and maximum counts, powers
/// `[1]` and no delayed acceptance. Rejects all-missing observations, invalid
/// [`crate::ParticleSpec`] controls, unknown observables, infeasible transitions,
/// collapsed weights and excessive work or memory.
///
/// # Examples
///
/// Track a scalar autoregression through one date with no reading.
///
/// ```
/// use finstack_quant_econ::{
///     ModelEquation, ModelOp::*, ModelSpec, ModelVariable, ParticleModel,
///     ParticleSpec, PolicySpec, particle_filter, smc_squared, tempered_smc,
/// };
///
/// let law = ModelSpec::builder()
///     .variable(ModelVariable { name: "x".into(), ..Default::default() })
///     .shock("e")
///     .equation(ModelEquation {
///         label: "law".into(),
///         residual: vec![Current("x".into()), Lag("x".into()), Constant(0.8),
///                        Mul, Sub, Shock("e".into()), Constant(0.3), Mul, Sub],
///         ..Default::default()
///     })
///     .build()?;
/// let mut spec = ParticleSpec {
///     models: vec![ParticleModel { policy: PolicySpec::new(law), prior: 1.0 }],
///     order: 1, scale: 1.0, initial: vec![0.0], observable: "x".into(),
///     observations: vec![Some(0.2), None, Some(-0.1)], measurement_std: 0.4,
///     particles: 64, max_particles: 64, replicates: 1, resample_fraction: 0.5,
///     delayed_acceptance: false, temperatures: vec![1.0], seed: 1729,
/// };
/// let filtered = particle_filter(&spec)?;
/// assert_eq!(filtered.stages.len(), 3);
///
/// // Replicate the filter under the same calibration and compare stage axes.
/// spec.replicates = 4;
/// let nested = smc_squared(&spec)?;
/// assert_eq!(nested.stages[1].periods, 2);
/// spec.temperatures = vec![0.5, 1.0];
/// let tempered = tempered_smc(&spec)?;
/// assert_eq!(tempered.stages.len(), 2);
/// assert_eq!(tempered.stages[0].periods, 3);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// Gordon, Salmond and Smith (1993), [Novel approach to nonlinear/non-Gaussian
/// Bayesian state estimation](https://doi.org/10.1049/ip-f-2.1993.0015).
/// This bootstrap filter uses pruned structural transitions and systematic
/// resampling when state ESS falls below the configured threshold.
pub fn particle_filter(spec: &ParticleSpec) -> Result<ParticleFit> {
    run(spec, Method::Filter)
}

/// Update a finite calibration prior by nested sequential Monte Carlo (SMC²).
///
/// # Arguments
///
/// * `spec` - A [`crate::ParticleSpec`] with positive prior masses summing to
///   one on calibrations sharing variable and shock order. Set `temperatures`
///   to `[1.0]` and supply consecutive scalar levels, including `None` for gaps.
///   Each prior point starts with `replicates` independent filters of at least
///   two particles each. A `max_particles` cap above `particles` permits count
///   doubling and likelihood-ratio exchange when the smallest state ESS falls
///   below `resample_fraction` times the current state count.
///
/// # Returns
///
/// One stage per date and final probabilities aggregated over replicas in
/// model order. Check [`crate::ParticleFit::unreliable`] alongside the stage
/// effective sample sizes. See [`crate::particle_filter()`] for a comparison.
///
/// # Errors
///
/// Requires powers `[1]`, a positive replica count and a cap at least as large
/// as the initial state count. Rejects invalid prior masses or incompatible
/// axes, missing observation support, invalid controls or policy solutions,
/// failed likelihood replays, collapsed weights and resource excess.
///
/// # References
///
/// Chopin, Jacob and Papaspiliopoulos (2013), [SMC²: an efficient algorithm
/// for sequential analysis of state space models](https://doi.org/10.1111/j.1467-9868.2012.01046.x).
/// Here the outer prior has finite support and each point starts with the
/// same number of independent state filters.
pub fn smc_squared(spec: &ParticleSpec) -> Result<ParticleFit> {
    run(spec, Method::Nested)
}

/// Bridge the structural prior to the full posterior by likelihood tempering.
///
/// # Arguments
///
/// * `spec` - A [`crate::ParticleSpec`] with a finite calibration prior,
///   positive replica count and equal `particles` and `max_particles` of at
///   least two. Supply the full chronological series in observation units
///   with `None` for missing levels. Set `temperatures` to strictly increasing
///   positive powers ending at one. Each stage reweights the full-sample
///   bootstrap likelihood estimate on the joint space of calibrations and
///   filter draws. Only the endpoint targets the posterior.
///
/// # Returns
///
/// One stage per power, each covering the full observation history. Predicted
/// and filtered levels refer to the last date. Final weights are grouped by
/// calibration. See [`crate::particle_filter()`] for a comparison of stage axes.
///
/// # Errors
///
/// Rejects adaptive counts, powers outside `(0, 1]`, repeated or decreasing
/// powers and schedules ending below one. Also rejects incompatible models,
/// invalid prior or controls, all-missing data, failed filter runs, collapsed
/// weights and resource excess.
///
/// # References
///
/// Herbst and Schorfheide (2014), [Sequential Monte Carlo Sampling for
/// DSGE Models](https://doi.org/10.1002/jae.2397). This variant uses fixed
/// powers and stochastic likelihood estimates on a discrete prior.
pub fn tempered_smc(spec: &ParticleSpec) -> Result<ParticleFit> {
    run(spec, Method::Tempered)
}

#[derive(Clone, Copy, PartialEq)]
enum Method {
    Filter,
    Nested,
    Tempered,
}

fn compile(spec: &ParticleSpec, method: Method) -> Result<Vec<Transition>> {
    if spec.models.is_empty()
        || spec.particles < 2
        || spec.max_particles < spec.particles
        || spec.replicates == 0
        || !(1..=3).contains(&spec.order)
        || !(spec.resample_fraction > 0. && spec.resample_fraction <= 1.)
        || !spec.measurement_std.is_finite()
        || spec.measurement_std <= 0.
        || !spec.scale.is_finite()
        || spec.scale <= 0.
        || !spec.observations.iter().any(Option::is_some)
    {
        return Err(Error::Validation(
            "invalid particle counts, scales, observations or resampling controls".into(),
        ));
    }
    if (method == Method::Filter
        && (spec.models.len() != 1 || spec.replicates != 1 || spec.delayed_acceptance))
        || (method != Method::Nested && spec.particles != spec.max_particles)
        || (method != Method::Tempered && spec.temperatures != [1.])
        || spec.temperatures.last() != Some(&1.)
        || !spec.temperatures.iter().all(|x| *x > 0.)
        || spec.temperatures.windows(2).any(|w| w[0] >= w[1])
    {
        return Err(Error::Validation(
            "particle method conflicts with model count, adaptation, screening or powers".into(),
        ));
    }
    let prior = spec.models.iter().map(|m| m.prior).sum::<f64>();
    if !spec
        .models
        .iter()
        .all(|m| m.prior.is_finite() && m.prior > 0.)
        || (prior - 1.).abs() > 1e-12
    {
        return Err(Error::Validation(
            "particle prior requires positive probabilities summing to one".into(),
        ));
    }
    check_finite(spec.observations.iter().flatten())?;
    check_finite(&spec.initial)?;
    let outer = spec.replicates.saturating_mul(spec.models.len());
    let count = outer.saturating_mul(spec.max_particles);
    let dates = spec.observations.len();
    let steps = if method == Method::Tempered {
        spec.temperatures.len()
    } else {
        dates
    };
    let width = spec
        .models
        .iter()
        .map(|m| {
            let model = &m.policy.model;
            model
                .variables
                .len()
                .saturating_add(model.shocks.len())
                .saturating_add(1)
        })
        .max()
        .unwrap_or(1);
    let tensor = width.saturating_pow(spec.order as u32 + 1);
    // Three concurrent copies during propagation, replay and resampling.
    // Each particle carries three pruned levels and at most one dated
    // (lag, innovation) pair for checking nonlinear leads.
    let population = count.saturating_mul(64usize.saturating_add(width.saturating_mul(12)));
    let mut workspace = population
        .saturating_add(spec.models.len().saturating_mul(tensor).saturating_mul(4))
        .saturating_add(steps.saturating_mul(24));
    check_workspace(workspace)?;
    // Charge the worst case, including a complete prefix replay per proposal
    // and exchange. Fixed single-cloud filtering does no prefix replays.
    let replays = if outer == 1 && spec.particles == spec.max_particles {
        1
    } else {
        steps.saturating_mul(3).saturating_add(1)
    };
    let propagations = count.saturating_mul(dates).saturating_mul(replays);
    check_work(
        propagations.saturating_mul(tensor),
        "structural particle inference",
    )?;
    let mut laws: Vec<Transition> = Vec::with_capacity(spec.models.len());
    for model in &spec.models {
        let policy = PrunedPolicy::new(&model.policy, spec.order, spec.scale)?;
        workspace = workspace.saturating_add(policy.domain.workspace);
        check_workspace(workspace)?;
        // Every outer draw may be reassigned to the most expensive law.
        check_work(
            propagations.saturating_mul(tensor.saturating_add(policy.domain.work)),
            "structural particle inference",
        )?;
        if let Some(first) = laws.first()
            && (first.policy.variables != policy.variables || first.policy.shocks != policy.shocks)
        {
            return Err(Error::Validation(
                "particle models have incompatible variable or shock axes".into(),
            ));
        }
        let index = policy
            .variables
            .iter()
            .position(|v| v == &spec.observable)
            .ok_or_else(|| Error::Validation("unknown particle observable".into()))?;
        laws.push(Transition { policy, index });
    }
    Ok(laws)
}

struct Population<'a> {
    spec: &'a ParticleSpec,
    laws: Vec<Transition>,
    clouds: Vec<Cloud>,
    weights: Vec<f64>,
    count: usize,
    rng: Pcg64Rng,
}

impl<'a> Population<'a> {
    fn new(spec: &'a ParticleSpec, method: Method) -> Result<Self> {
        let laws = compile(spec, method)?;
        let mut clouds = Vec::new();
        let mut weights = Vec::new();
        for (model, law) in laws.iter().enumerate() {
            for _ in 0..spec.replicates {
                clouds.push(Cloud::new(spec, law, model, spec.particles)?);
                weights.push(log(spec.models[model].prior) - log(spec.replicates as f64));
            }
        }
        normalize(&mut weights)?;
        Ok(Self {
            spec,
            laws,
            clouds,
            weights,
            count: spec.particles,
            rng: Pcg64Rng::new(spec.seed.into(), 0),
        })
    }

    fn replay(&mut self, model: usize, periods: usize) -> Result<Cloud> {
        let law = &self.laws[model];
        let mut cloud = Cloud::new(self.spec, law, model, self.count)?;
        for &y in &self.spec.observations[..periods] {
            cloud.advance(self.spec, law, y, &mut self.rng)?;
        }
        Ok(cloud)
    }

    fn advance(&mut self, periods: usize) -> Result<()> {
        let y = self.spec.observations[periods - 1];
        for (cloud, weight) in self.clouds.iter_mut().zip(&mut self.weights) {
            *weight += cloud.advance(self.spec, &self.laws[cloud.model], y, &mut self.rng)?;
        }
        Ok(())
    }

    fn min_ess(&self) -> f64 {
        self.clouds
            .iter()
            .map(|cloud| cloud.ess)
            .fold(f64::INFINITY, f64::min)
    }

    fn exchange(&mut self, periods: usize) -> Result<()> {
        self.count = self.count.saturating_mul(2).min(self.spec.max_particles);
        for i in 0..self.clouds.len() {
            let proposal = self.replay(self.clouds[i].model, periods)?;
            // The fresh filter is proposed from its driving-noise law. Only
            // the two likelihood estimates survive in the extended density ratio.
            self.weights[i] += proposal.likelihood - self.clouds[i].likelihood;
            self.clouds[i] = proposal;
        }
        Ok(())
    }

    fn rejuvenate(&mut self, stage: &mut ParticleStage) -> Result<()> {
        resample(&mut self.clouds, &mut self.weights, &mut self.rng);
        stage.resampled = true;
        for i in 0..self.clouds.len() {
            let mut u = self.rng.uniform();
            let candidate = self
                .spec
                .models
                .iter()
                .position(|m| {
                    u -= m.prior;
                    u < 0.
                })
                .unwrap_or(self.spec.models.len() - 1);
            // An independence proposal from the prior cancels both prior
            // terms. The second test removes the first-stage surrogate ratio.
            let screen = if self.spec.delayed_acceptance {
                let current = self.clouds[i].model;
                let ratio = stage.temperature
                    * (self.laws[candidate].screen(self.spec, stage.periods)?
                        - self.laws[current].screen(self.spec, stage.periods)?);
                if log(self.rng.uniform()) >= ratio {
                    stage.screened += 1;
                    continue;
                }
                ratio
            } else {
                0.
            };
            let proposal = self.replay(candidate, stage.periods)?;
            let ratio = stage.temperature * (proposal.likelihood - self.clouds[i].likelihood);
            if log(self.rng.uniform()) < ratio - screen {
                self.clouds[i] = proposal;
                stage.accepted += 1;
            }
        }
        Ok(())
    }
}

fn run(spec: &ParticleSpec, method: Method) -> Result<ParticleFit> {
    let mut pop = Population::new(spec, method)?;
    let dates = spec.observations.len();
    let tempered = method == Method::Tempered;
    let steps = if tempered {
        spec.temperatures.len()
    } else {
        dates
    };
    let mut stages = Vec::with_capacity(steps);
    let mut unreliable = false;
    let mut log_evidence = 0.;
    let mut previous = 0.;
    if tempered {
        for i in 0..pop.clouds.len() {
            pop.clouds[i] = pop.replay(pop.clouds[i].model, dates)?;
        }
    }
    for step in 0..steps {
        let periods = if tempered { dates } else { step + 1 };
        let temperature = if tempered {
            spec.temperatures[step]
        } else {
            1.
        };
        let old = pop.weights.clone();
        if tempered {
            for (cloud, weight) in pop.clouds.iter().zip(&mut pop.weights) {
                *weight += (temperature - previous) * cloud.likelihood;
            }
            previous = temperature;
        } else {
            pop.advance(periods)?;
        }
        let predicted = pop
            .clouds
            .iter()
            .zip(old)
            .map(|(c, w)| exp(w) * c.predicted)
            .sum();
        let min_ess = pop.min_ess();
        if pop.count < spec.max_particles && min_ess < spec.resample_fraction * pop.count as f64 {
            pop.exchange(periods)?;
        }
        let (log_increment, parameter_ess) = normalize(&mut pop.weights)?;
        log_evidence =
            ensure_finite_computation(log_evidence + log_increment, "nonfinite particle evidence")?;
        let filtered = pop
            .clouds
            .iter()
            .zip(&pop.weights)
            .map(|(c, w)| exp(*w) * c.filtered)
            .sum();
        let state_ess = pop.min_ess();
        unreliable |= min_ess.min(state_ess) < 2. || (pop.clouds.len() > 1 && parameter_ess < 2.);
        let mut stage = ParticleStage {
            periods,
            temperature,
            log_increment,
            predicted: ensure_finite_computation(predicted, "nonfinite particle prediction")?,
            filtered: ensure_finite_computation(filtered, "nonfinite filtered level")?,
            state_ess,
            parameter_ess,
            particles: pop.count,
            resampled: false,
            screened: 0,
            accepted: 0,
        };
        if step + 1 < steps && parameter_ess < spec.resample_fraction * pop.clouds.len() as f64 {
            pop.rejuvenate(&mut stage)?;
        }
        stages.push(stage);
    }
    let mut posterior = vec![0.; spec.models.len()];
    for (cloud, weight) in pop.clouds.iter().zip(pop.weights) {
        posterior[cloud.model] += exp(weight);
    }
    let prior_overlap = posterior
        .iter()
        .zip(&spec.models)
        .map(|(p, m)| p.min(m.prior))
        .sum();
    Ok(ParticleFit {
        log_evidence,
        posterior,
        prior_overlap,
        unreliable,
        stages,
    })
}
