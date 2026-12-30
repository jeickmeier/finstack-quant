use super::{TimeDesign, VectorDesign};
use crate::PolicySpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Reproducible primitive randomness, independent of the economic model's shock transformation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GeneratorSource {
    /// Supply standard-normal coordinates, one row per step including burn-in.
    Fixed {
        /// Rectangular finite matrix in the selected design's draw order.
        innovations: Vec<Vec<f64>>,
    },
    /// A single indexed PCG64 stream. No preceding replicate needs to run.
    Seeded {
        /// Unsigned 64-bit seed in decimal digits, preserving every bit across hosts.
        seed: String,
        /// Zero-based replicate passed to Core's path stream mixer.
        replicate: u32,
    },
}

/// Microeconomic observation rule. The first coefficient is always the intercept.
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
        /// Error intraclass correlation between zero and one.
        rho: f64,
    },
    /// Endogenous first regressor for IV and GMM studies.
    Iv {
        /// First-stage coefficients on independent standard Gaussian instruments.
        first_stage: Vec<f64>,
        /// Direct outcome effects of those instruments. Nonzero entries violate exclusion.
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
        /// Strictly increasing finite thresholds in latent outcome units.
        cutpoints: Vec<f64>,
    },
    /// Multinomial logit with a zero-index baseline, beta for alternative one.
    Multinomial {
        /// Coefficient rows for alternatives two onward in intercept-first order.
        additional: Vec<Vec<f64>>,
    },
    /// Poisson count with log mean equal to the linear index.
    Poisson,
    /// Negative binomial count with variance mean plus squared mean divided by size.
    NegativeBinomial {
        /// Gamma mixing shape, at least one half.
        size: f64,
    },
    /// Lower-censored Gaussian outcome.
    Tobit {
        /// Censoring threshold in outcome units.
        floor: f64,
    },
    /// Gaussian sample with outcomes below a lower bound unobserved.
    Truncated {
        /// Minimum observed level.
        floor: f64,
    },
    /// Gaussian selection equation with an independent excluded regressor.
    Heckman {
        /// Coefficients for intercept, shared regressors and the additional exclusion.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "family",
    content = "parameters",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum GeneratorDesign {
    /// Independent cross section or grouped observations with no burn-in.
    Cross {
        /// Intercept then slopes on one or more unit-variance normal predictors.
        beta: Vec<f64>,
        /// Observation, endogeneity, selection or assignment mechanism.
        outcome: CrossOutcome,
    },
    /// Logit selection on observables and a constant additive treatment effect.
    Propensity {
        /// Intercept and predictor slopes determining log odds of treatment.
        assignment: Vec<f64>,
        /// Intercept and slopes for the untreated conditional mean.
        outcome: Vec<f64>,
        /// Treated minus untreated outcome in levels.
        effect: f64,
    },
    /// Serially dependent errors for long-run covariance studies.
    Hac {
        /// Stationary autoregressive slope with unit innovation variance.
        rho: f64,
    },
    /// Balanced entity-major dynamic panel with correlated random effects.
    Panel {
        /// Observations per entity, dividing the retained row count.
        periods: usize,
        /// Intercept and contemporary regressor slope.
        beta: [f64; 2],
        /// Unit-effect loading on the entity's mean regressor.
        mundlak: f64,
        /// Lagged dependent-variable coefficient, initial level zero.
        persistence: f64,
        /// AR coefficient on idiosyncratic disturbances initialized at zero.
        serial: f64,
        /// Standard deviation of a common date shock.
        common_std: f64,
    },
    /// Balanced staggered adoption with explicit cohorts and event-time effects.
    Staggered {
        /// One-based adoption date per entity, zero for never treated.
        cohorts: Vec<usize>,
        /// Effects by entity then nonnegative event time, empty for never treated.
        effects: Vec<Vec<f64>>,
        /// Slope on negative event times, zero for parallel trends.
        pretrend: f64,
        /// Slope on independent observed controls.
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
        /// Lower-triangular correlation factor with unit row norms.
        impact: Vec<Vec<f64>>,
        /// Positive variance intercept by series.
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
        /// Observable variable names in output order.
        observables: Vec<String>,
        /// Additive trend per step by observable, zero at the first simulated date.
        trends: Vec<f64>,
        /// Independent nonnegative observation error standard deviations.
        measurement_std: Vec<f64>,
    },
    /// Gaussian policy-effect draws around a reference response path.
    PolicyEffects {
        /// Mean effect by horizon, starting at impact.
        effects: Vec<f64>,
        /// Nonnegative standard deviation common to all horizons.
        std: f64,
        /// Correlation between adjacent horizons in [-1,1].
        correlation: f64,
    },
}

/// A vector autoregression drives location factors and optionally conditional scales.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FactorDesign {
    /// Square one-step factor transition, initialized at zero, with unit normal shocks.
    pub transition: Vec<Vec<f64>>,
    /// Optional factor-by-shock impact matrix. Identity by default. A rectangular
    /// matrix can restrict shocks to the current block of a companion transition.
    pub impact: Option<Vec<Vec<f64>>>,
    /// Series by factor location loadings.
    pub loadings: Vec<Vec<f64>>,
    /// Optional loading rows on previous factors for distributed common shocks.
    pub lagged: Option<Vec<Vec<f64>>>,
    /// Optional rows loading factors into the log conditional innovation scale.
    pub log_scale: Option<Vec<Vec<f64>>>,
    /// Stationary persistence of series-specific errors, initialized at zero.
    pub persistence: f64,
    /// Nonnegative idiosyncratic innovation standard deviation before scaling.
    pub std: f64,
    /// Optional degrees of freedom above two for unit-variance Student idiosyncratic
    /// innovations. Omit for normal errors.
    pub degrees: Option<f64>,
    /// Optional conditional quantile probability for population targets.
    pub quantile: Option<f64>,
    /// Number of final columns reporting quarterly sums with weights 1,2,3,2,1.
    #[serde(default)]
    pub quarterly: usize,
}

/// One indexed study. Burn-in and masking never change the primitive draw sequence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneratorSpec {
    /// Model, coefficients, scales and initial conditions.
    pub design: GeneratorDesign,
    /// Positive number of returned rows. Panel and staggered studies are entity-major.
    /// Panel VAR and pooled mean group studies have one row per date.
    pub observations: usize,
    /// Additional initial rows to generate before retaining observations.
    #[serde(default)]
    pub burn_in: usize,
    /// Supplied normal coordinates or a reproducible indexed stream.
    pub source: GeneratorSource,
    /// Optional retained-row by output-column availability, true for observed entries.
    pub mask: Option<Vec<Vec<bool>>>,
}

/// Observable sample and the primitive coordinates and economic targets behind it.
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

/// One attempted simulation. Exactly one of sample and error is present.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GeneratorOutcome {
    /// Absolute stream index, including the offset in the input source.
    pub replicate: u32,
    /// Complete observable and latent history when the simulation succeeded.
    pub sample: Option<GeneratorFit>,
    /// Numerical failure for this path, without replacement or reseeding.
    pub error: Option<String>,
}

/// Economic simulation paths in ascending stream order, including failures.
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
