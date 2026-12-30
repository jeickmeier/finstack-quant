//! Controls shared by the three finite-prior particle methods.
//!
//! State counts refer to particles inside a filter. Outer counts refer to
//! replicas of those filters, each attached to a calibration.

use crate::PolicySpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A point of the discrete structural parameter prior.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParticleModel {
    /// Calibrated structural equations, with the same variable and shock order at every point.
    pub policy: PolicySpec,
    /// Positive finite prior probability. Masses over calibrations must sum to one within `1e-12`.
    pub prior: f64,
}

/// Bootstrap likelihood and parameter sampling controls for a scalar observation.
///
/// | Method | Prior points and replicas | State count | Powers | Delayed acceptance |
/// | --- | --- | --- | --- | --- |
/// | [`crate::particle_filter()`] | One of each | Fixed | `[1]` | Off |
/// | [`crate::smc_squared()`] | At least one of each | Fixed or adaptive | `[1]` | Optional |
/// | [`crate::tempered_smc()`] | At least one of each | Fixed | Strictly increasing in `(0, 1]`, ending at one | Optional |
///
/// For a fixed count set `max_particles` equal to `particles`. Every method
/// needs at least one finite observation and a common variable and shock axis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ParticleSpec {
    /// Nonempty finite prior support. The ordinary filter requires one calibration.
    pub models: Vec<ParticleModel>,
    /// Pruned transition order, one through three.
    pub order: usize,
    /// Common positive scale multiplying independent standard normal structural shocks.
    pub scale: f64,
    /// One finite pre-sample deviation per variable in model order. Adding it
    /// to each calibration’s own steady state must leave every level feasible.
    pub initial: Vec<f64>,
    /// Name of the variable observed in levels after each transition.
    pub observable: String,
    /// One entry per date in chronological order. At least one finite level is
    /// required. `None` propagates the state without a measurement update.
    pub observations: Vec<Option<f64>>,
    /// Positive standard deviation of independent Gaussian measurement noise in level units.
    pub measurement_std: f64,
    /// Initial number of state particles per calibration draw, at least two.
    pub particles: usize,
    /// Upper bound for SMC² count doubling. Equal to particles for fixed-count methods.
    pub max_particles: usize,
    /// Positive number of independent filters initialized per prior point.
    /// Each receives an equal share of that point’s mass. Use one for the ordinary filter.
    pub replicates: usize,
    /// Fraction in `(0, 1]` applied separately to state and outer counts.
    /// Low state ESS triggers resampling before propagation and can trigger
    /// count adaptation in SMC². Low outer ESS triggers a resampling and
    /// proposal sweep only when another stage remains.
    pub resample_fraction: f64,
    /// Screen outer proposals with the zero-innovation path before likelihood correction.
    /// The ordinary filter has no proposals and requires false.
    pub delayed_acceptance: bool,
    /// Strictly increasing likelihood powers in `(0, 1]` ending at one. Use `[1]` for date sequencing.
    pub temperatures: Vec<f64>,
    /// Seed for the reproducible PCG64 draw sequence.
    pub seed: u32,
}

/// Summary at one date or likelihood power.
///
/// Prediction uses the previous parameter weights. Filtered levels and
/// effective sample sizes follow any adaptive state exchange and weight
/// update. The three resampling and proposal fields describe subsequent
/// outer operations. On the final stage these operations are skipped.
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
    /// Smallest effective state sample size across clouds after any count
    /// increase. The pre-exchange minimum also affects [`ParticleFit::unreliable`].
    pub state_ess: f64,
    /// Effective parameter sample size, one for the ordinary filter.
    pub parameter_ess: f64,
    /// State particles per parameter after any adaptive exchange.
    pub particles: usize,
    /// Whether systematic outer resampling and one Metropolis sweep followed
    /// this summary. Inner state resampling is independent of this flag.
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
    /// Final cloud weights summed by calibration in input order. The final
    /// stage retains its weighted population without resampling or mutation.
    pub posterior: Vec<f64>,
    /// Sum of pointwise minima of prior and posterior probabilities.
    pub prior_overlap: f64,
    /// True if any stage has state ESS below two before or after exchange,
    /// or parameter ESS below two with multiple clouds. A low pre-exchange
    /// ESS can trigger this flag even when every displayed ESS is at least two.
    /// A false flag does not establish Monte Carlo accuracy.
    pub unreliable: bool,
    /// One summary per date for the filter and SMC², or per power for tempered SMC.
    pub stages: Vec<ParticleStage>,
}
