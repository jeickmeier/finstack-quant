//! Simulation requests, replay coordinates and path outcomes.
//! Choose the observation law separately from its source of randomness.
//! The output separates observed cells from latent paths and population targets.

use super::{TimeDesign, VectorDesign};
use crate::PolicySpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Reproducible primitive randomness, independent of the economic model's shock transformation.
/// Pass a previous [`GeneratorFit::innovations`] matrix to `Fixed` for exact
/// input replay. Only `Seeded` can supply a batch of consecutive streams.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GeneratorSource {
    /// Supply standard-normal coordinates, one row per step including burn-in.
    Fixed {
        /// Exactly `burn_in + observations` finite rows in the selected design’s draw order.
        /// The required number of columns counts primitive drivers, including auxiliary draws.
        innovations: Vec<Vec<f64>>,
    },
    /// A single indexed PCG64 stream. No preceding replicate needs to run.
    Seeded {
        /// Canonical decimal string for a `u64`, preserving every bit across hosts.
        /// Examples include `"0"`, `"42"` and `"18446744073709551615"`.
        /// A leading plus, padding or whitespace (`"+42"`, `"042"`, `" 42"`) is invalid.
        seed: String,
        /// Zero-based replicate passed to Core's path stream mixer.
        replicate: u32,
    },
}

/// Microeconomic observation rule. The first coefficient is always the intercept.
/// Censoring retains an outcome at the limit. Truncation and selection
/// keep the row and mark the unobserved outcome as missing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CrossOutcome {
    /// Independent Gaussian errors of unit variance.
    Ols,
    /// Error standard deviation one half plus the absolute first regressor.
    Hc,
    /// Equally sized contiguous clusters with a shared Gaussian error component.
    Cluster {
        /// Positive observations per cluster, dividing the sample size.
        size: usize,
        /// Within-cluster error correlation in [0, 1], including both endpoints.
        rho: f64,
    },
    /// Endogenous first regressor for IV and GMM studies.
    Iv {
        /// One or more first-stage slopes on independent standard normal instruments.
        first_stage: Vec<f64>,
        /// One direct outcome effect per instrument, in first-stage order.
        /// Nonzero effects violate the exclusion restriction.
        direct: Vec<f64>,
        /// Correlation between first-stage and structural disturbances in [-1,1].
        rho: f64,
    },
    /// Binary logistic choice with exact average marginal effects.
    Logit,
    /// Binary Gaussian latent choice with exact average marginal effects.
    Probit,
    /// Ordered probit with zero-based outcome categories.
    Ordered {
        /// One or more strictly increasing finite thresholds in latent units.
        /// The number of outcome categories is one greater than the threshold count.
        cutpoints: Vec<f64>,
    },
    /// Multinomial logit with a zero-index baseline, beta for alternative one.
    Multinomial {
        /// One or more rows for alternatives two onward. Each row must match
        /// `beta` in length and list the intercept before the slopes.
        additional: Vec<Vec<f64>>,
    },
    /// Poisson count with log mean equal to the linear index.
    Poisson,
    /// Negative binomial count with variance mean plus squared mean divided by size.
    NegativeBinomial {
        /// Gamma mixing shape in the inclusive range 0.5 through `4.5e15`.
        size: f64,
    },
    /// Gaussian latent outcome reported at or above a fixed floor.
    Tobit {
        /// Finite reported value for all latent outcomes at or below the threshold.
        floor: f64,
    },
    /// Gaussian sample with outcomes below a lower bound unobserved.
    Truncated {
        /// Finite inclusive lower bound in outcome units. A smaller draw leaves the outcome null.
        floor: f64,
    },
    /// Gaussian selection equation with an independent excluded regressor.
    Heckman {
        /// Selection equation intercept, slopes in `beta` order and one extra
        /// slope for the excluded regressor. Supply one more entry than in `beta`.
        selection: Vec<f64>,
        /// Correlation of selection and outcome errors in [-1,1].
        rho: f64,
    },
    /// Heteroskedastic Gaussian error centered at a specified quantile.
    Quantile {
        /// Conditional probability strictly between zero and one.
        probability: f64,
    },
    /// Sharp discontinuity in the first regressor.
    Discontinuity {
        /// Running-variable value at which treatment starts.
        cutoff: f64,
        /// Additive change in the conditional mean at the cutoff.
        effect: f64,
    },
}

/// Economic law and the parameters defining its population and latent quantities.
/// Cross, propensity, panel and staggered designs require zero burn-in.
/// A wide panel VAR or pooled mean group design uses dates as rows instead.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "family",
    content = "parameters",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum GeneratorDesign {
    /// Independent cross section or grouped observations with no burn-in.
    /// Draw the predictors first, then the error or choice driver. Cluster,
    /// IV, multinomial and selection designs require additional coordinates.
    Cross {
        /// Intercept then slopes on one or more unit-variance normal predictors.
        beta: Vec<f64>,
        /// Observation, endogeneity, selection or assignment mechanism.
        outcome: CrossOutcome,
    },
    /// Logit selection on observables with a constant treatment effect.
    /// Fixed rows contain predictors, a treatment driver and an outcome error.
    Propensity {
        /// Intercept and at least one predictor slope determining treatment log odds.
        assignment: Vec<f64>,
        /// Untreated-mean coefficients matching `assignment` in length and order.
        outcome: Vec<f64>,
        /// Treated minus untreated outcome in levels.
        effect: f64,
    },
    /// Serially dependent errors for long-run covariance studies.
    Hac {
        /// AR(1) coefficient strictly between −1 and 1. Each row supplies one
        /// unit-variance innovation and the presample error is zero.
        rho: f64,
    },
    /// Balanced entity-major dynamic panel with correlated random effects.
    /// Each row supplies the regressor, unit, date and disturbance draws.
    /// The first row per entity sets its unit effect. The first entity supplies
    /// all common date shocks.
    Panel {
        /// Positive number of dates per entity, dividing the retained row count.
        periods: usize,
        /// Outcome intercept followed by the slope on the current regressor.
        beta: [f64; 2],
        /// Unit-effect loading on the entity's mean regressor.
        mundlak: f64,
        /// Lagged dependent-variable coefficient, initial level zero.
        persistence: f64,
        /// Idiosyncratic AR(1) coefficient strictly between −1 and 1. Errors start at zero.
        serial: f64,
        /// Nonnegative common date shock scale in outcome units. Zero disables the shock.
        common_std: f64,
    },
    /// Balanced staggered adoption in entity-major order. Fixed rows carry
    /// control, unit, date and disturbance draws in the same order as `Panel`.
    Staggered {
        /// One adoption date per entity from 1 through the common panel length,
        /// or zero for never treated. The entity count must divide the row count.
        cohorts: Vec<usize>,
        /// One path per entity from adoption through the last date inclusive,
        /// in outcome units. Supply an empty path for each never-treated entity.
        effects: Vec<Vec<f64>>,
        /// Slope on negative event times, zero for parallel trends.
        pretrend: f64,
        /// Common outcome slope on the contemporaneous observed control.
        slope: f64,
    },
    /// Single-series models and related spectral, volatility and lag benchmarks.
    Time(TimeDesign),
    /// Multivariate structural dynamics and population response targets.
    Vector(VectorDesign),
    /// Common factors, lagged loadings, scale variation and temporal aggregation.
    Factors(FactorDesign),
    /// Constant conditional correlation with diagonal GARCH(1,1) variance laws.
    MultivariateGarch {
        /// Square lower-triangular correlation factor for at least two series.
        /// Each row needs a positive diagonal and squared norm within `1e-12` of one.
        impact: Vec<Vec<f64>>,
        /// One positive variance intercept per row of the correlation factor.
        omega: Vec<f64>,
        /// Nonnegative coefficient on own lagged squared innovation.
        alpha: f64,
        /// Nonnegative coefficient on own lagged variance, with alpha plus beta below one.
        beta: f64,
    },
    /// Linear or pruned structural economy observed with trends and measurement noise.
    Structural {
        /// Structural policy equations and equilibrium controls.
        policy: Box<PolicySpec>,
        /// Approximation order one, two or three.
        order: usize,
        /// Common nonnegative standard deviation of structural innovations.
        scale: f64,
        /// Pre-sample deviations in declared variable order.
        initial: Vec<f64>,
        /// Nonempty list of policy model variable names in observation-column order.
        observables: Vec<String>,
        /// Additive trend per step by observable, zero at the first simulated date.
        trends: Vec<f64>,
        /// One nonnegative noise standard deviation per observable, in its level units.
        measurement_std: Vec<f64>,
    },
    /// Gaussian policy-effect draws around a reference response path.
    PolicyEffects {
        /// Nonempty mean response path starting at impact. Each row uses one draw per horizon.
        effects: Vec<f64>,
        /// Nonnegative standard deviation common to all horizons.
        std: f64,
        /// Correlation between adjacent horizons in [-1,1].
        correlation: f64,
    },
}

/// A vector autoregression drives location factors and optionally conditional scales.
/// Draw factor shocks first, then one idiosyncratic innovation per series.
/// The monthly latent paths remain available even when the last columns
/// are observed only as quarterly sums.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorDesign {
    /// Square one-step factor transition, initialized at zero, with unit normal shocks.
    pub transition: Vec<Vec<f64>>,
    /// Optional factor-by-shock impact matrix. Identity by default. A rectangular
    /// matrix can restrict shocks to the current block of a companion transition.
    pub impact: Option<Vec<Vec<f64>>>,
    /// One row per reported series with a coefficient on each current factor.
    pub loadings: Vec<Vec<f64>>,
    /// Optional matrix matching `loadings` for the previous factors. Omit for no lagged term.
    pub lagged: Option<Vec<Vec<f64>>>,
    /// Optional matrix matching `loadings`. The exponential of each row’s index
    /// multiplies `std`. Omit for constant innovation scale.
    pub log_scale: Option<Vec<Vec<f64>>>,
    /// Common AR(1) coefficient strictly between −1 and 1 for series errors initialized at zero.
    pub persistence: f64,
    /// Nonnegative idiosyncratic innovation standard deviation before scaling.
    pub std: f64,
    /// Optional degrees of freedom above two for unit-variance Student idiosyncratic
    /// innovations. Omit for normal errors.
    pub degrees: Option<f64>,
    /// Probability strictly between zero and one. Omit to skip the monthly conditional quantile target.
    pub quantile: Option<f64>,
    /// Number of trailing series reporting weighted sums with weights 1,2,3,2,1.
    /// The first possible observation is simulated month six, then every third month,
    /// counting burn-in. Zero (default) keeps all series monthly.
    #[serde(default)]
    pub quarterly: usize,
}

/// One indexed study. Burn-in and masking never change the primitive draw sequence.
/// Use [`crate::generate_sample()`] to retain a single path or embed the
/// same seeded request in [`GeneratorBatchSpec`] to vary the stream index.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneratorSpec {
    /// Observation law determining the required driver width and order, returned
    /// column labels and population targets.
    pub design: GeneratorDesign,
    /// Positive number of returned rows. Panel and staggered studies are entity-major.
    /// Panel VAR and pooled mean group studies have one row per date.
    pub observations: usize,
    /// Additional initial rows to simulate and discard from observed values.
    /// Defaults to zero. Cross, propensity, panel and staggered designs require zero.
    #[serde(default)]
    pub burn_in: usize,
    /// Supplied normal coordinates or a reproducible indexed stream.
    pub source: GeneratorSource,
    /// Optional retained-row by output-column mask. False hides a cell.
    /// True or no mask preserves the design’s selection and frequency rules.
    pub mask: Option<Vec<Vec<bool>>>,
}

/// Observable sample and the primitive coordinates and economic targets behind it.
/// Row zero of `values` corresponds to row `burn_in` of `innovations`.
/// The same offset applies to time paths in `truth`, but population parameters
/// and response horizons have their own axes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneratorFit {
    /// Ordered variable names corresponding to columns in values.
    pub names: Vec<String>,
    /// Retained rows, with unavailable or masked entries represented by null.
    pub values: Vec<Vec<Option<f64>>>,
    /// Standard normal inputs in simulation order, including burn-in.
    pub innovations: Vec<Vec<f64>>,
    /// Named population quantities and latent vectors before masking and burn-in removal.
    /// Multicolumn paths are flattened in row-major order.
    pub truth: BTreeMap<String, Vec<f64>>,
    /// Number of initial rows excluded from values.
    pub burn_in: usize,
    /// Decimal PCG64 seed for indexed draws, absent for fixed inputs.
    pub seed: Option<String>,
    /// Zero-based stream index, absent for fixed inputs.
    pub replicate: Option<u32>,
}

/// A contiguous range of independent, replayable economic simulation paths.
/// Chunking changes the schedule only. Resource limits include all retained
/// paths and their burn-in draws, even when chunks contain a single path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneratorBatchSpec {
    /// Shared design, mask and observation schedule. The seeded source supplies
    /// the master seed and the first replicate index. Fixed inputs are excluded.
    pub sample: GeneratorSpec,
    /// Number of consecutive replicate indices, positive and without u32 wrap.
    pub replications: u32,
    /// Paths scheduled together, from one to replications. All results are retained.
    pub chunk_size: usize,
}

/// One attempted simulation. Exactly one of `sample` and `error` is present.
/// Reuse `replicate` with the master seed to examine the same path individually.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneratorOutcome {
    /// Absolute stream index, including the offset in the input source.
    pub replicate: u32,
    /// Complete observable and latent history when the simulation succeeded.
    pub sample: Option<GeneratorFit>,
    /// Message from a path-specific computation failure, absent on success.
    /// The failed stream is neither replaced nor reseeded.
    pub error: Option<String>,
}

/// Economic simulation paths in ascending stream order, including failures.
/// A completed batch can have no successful samples. Inspect `failed` before
/// summarizing the surviving paths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneratorBatchFit {
    /// Master PCG64 seed, a canonical decimal string on every host.
    pub seed: String,
    /// Number of paths without a sample. No failed outcome is discarded.
    pub failed: usize,
    /// One result per requested index, in request order across chunk boundaries.
    pub outcomes: Vec<GeneratorOutcome>,
}
