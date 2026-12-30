use crate::PolicySpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A point of the discrete structural parameter prior.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParticleModel {
    /// Calibrated structural equations, with the same variable and shock order at every point.
    pub policy: PolicySpec,
    /// Strictly positive prior probability. The supplied masses must sum to one.
    pub prior: f64,
}

/// Bootstrap likelihood and parameter sampling controls for a scalar observation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParticleSpec {
    /// Nonempty finite prior support. The ordinary filter requires one calibration.
    pub models: Vec<ParticleModel>,
    /// Pruned transition order, one through three.
    pub order: usize,
    /// Common positive scale multiplying independent standard normal structural shocks.
    pub scale: f64,
    /// Pre-sample deviations from each model's deterministic steady state in variable order.
    pub initial: Vec<f64>,
    /// Name of the variable observed in levels after each transition.
    pub observable: String,
    /// Consecutive scalar levels. Missing dates propagate without a measurement update.
    pub observations: Vec<Option<f64>>,
    /// Positive standard deviation of independent Gaussian measurement noise in level units.
    pub measurement_std: f64,
    /// Initial number of state particles per calibration draw, at least two.
    pub particles: usize,
    /// Upper bound for SMC² count doubling. Equal to particles for fixed-count methods.
    pub max_particles: usize,
    /// Independent outer replicas per prior point. Use one for the ordinary filter.
    pub replicates: usize,
    /// Resample when relative effective sample size falls below this fraction in (0,1].
    pub resample_fraction: f64,
    /// Screen outer proposals with the zero-innovation path before likelihood correction.
    /// The ordinary filter has no proposals and requires false.
    pub delayed_acceptance: bool,
    /// Increasing positive likelihood powers ending at one. Use `[1]` for date sequencing.
    pub temperatures: Vec<f64>,
    /// Seed for the reproducible PCG64 draw sequence.
    pub seed: u32,
}

/// Summary at a date or likelihood power, before outer resampling and mutation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParticleStage {
    /// Number of processed dates including missing observations.
    pub periods: usize,
    /// Current likelihood power, always one for chronological filtering.
    pub temperature: f64,
    /// Contribution to the log marginal likelihood, including any particle exchange.
    pub log_increment: f64,
    /// Mean observable before the latest observation under the preceding parameter weights.
    /// At a tempering step this uses the preceding power's weights.
    pub predicted: f64,
    /// Mean of the latest conditional level estimates under the updated outer weights.
    pub filtered: f64,
    /// Smallest effective state sample size across the current parameter population.
    pub state_ess: f64,
    /// Effective parameter sample size, one for the ordinary filter.
    pub parameter_ess: f64,
    /// State particles per parameter after any adaptive exchange.
    pub particles: usize,
    /// Whether systematic outer resampling and one Metropolis sweep took place.
    pub resampled: bool,
    /// Proposals rejected by the delayed-acceptance screen.
    pub screened: usize,
    /// Proposals accepted after the full likelihood correction.
    pub accepted: usize,
}

/// Particle evidence, calibration probabilities and chronological or tempering diagnostics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParticleFit {
    /// Log of the estimated marginal density of the observed data in level units.
    pub log_evidence: f64,
    /// Final weighted calibration probabilities in input order before the last mutation.
    pub posterior: Vec<f64>,
    /// Sum of pointwise minima of prior and posterior probabilities.
    pub prior_overlap: f64,
    /// True if a stage has fewer than two effective state or nontrivial outer draws.
    /// A false flag does not establish Monte Carlo accuracy.
    pub unreliable: bool,
    /// One summary per date for the filter and SMC², or per power for tempered SMC.
    pub stages: Vec<ParticleStage>,
}
