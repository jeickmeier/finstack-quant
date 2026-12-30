//! Public wire records for projection, inference and diagnostics.
//!
//! A path stacks all outcomes at each date in the caller’s date order.
//! Response columns index instruments, each scaled to the stated unit.
//! Every posterior support point must preserve those row and column axes.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A dated counterfactual. Paths stack outcomes within each date in caller order.
///
/// For `h` forecast periods, `o` outcomes and `k` instruments, the baseline
/// has `h × o` entries and the response matrix has `h × o` rows by `k`
/// columns. Use either a fitted source or explicit responses. The reference
/// path and response menu remain required when supplying weighted support.
/// See [`crate::counterfactual()`] for a two-date example.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CounterfactualSpec {
    /// Last observed period, on an integer grid.
    pub decision: i32,
    /// Latest information period, at most the decision date.
    pub vintage: i32,
    /// Permutation of the consecutive forecast periods beginning at decision + 1.
    pub dates: Vec<i32>,
    /// Outcome labels, in the same order at every date.
    pub outcomes: Vec<String>,
    /// Unique labels for the policy directions (including news tenor if applicable).
    pub instruments: Vec<String>,
    /// Nonblank unit label per instrument. Use the same scaling for responses
    /// and shift bounds, for example one percentage point per rate shift.
    pub units: Vec<String>,
    /// Forecast under the old rule, date by outcome, in levels or deviations.
    pub baseline: Vec<f64>,
    /// Unit responses, one column per instrument. Omit when supplying a fitted source.
    #[serde(default)]
    pub responses: Vec<Vec<f64>>,
    /// Model or empirical adapter supplying the unit responses. Omit when providing
    /// the response matrix directly.
    pub source: Option<PolicySource>,
    /// One forecast date per instrument. Defaults to `decision + 1` even if
    /// the caller permutes the date blocks.
    pub implementation: Option<Vec<i32>>,
    /// Optional anticipation transformation. Requires exactly one instrument
    /// per implementation date with matching units. Omit to retain raw responses.
    pub information: Option<PolicyInformation>,
    /// Discounted quadratic objective. Default sum of squared baseline or intervention path entries.
    pub loss: Option<PolicyLoss>,
    /// Optional linear equations determining the choice instead of minimizing
    /// expected loss. Losses are still reported at the rule-implied choice.
    pub rule: Option<PolicyRule>,
    /// Instrument floors in the stated units. Omit for no lower bounds.
    pub lower: Option<Vec<f64>>,
    /// One cap per instrument in shift units. Omit for no upper bounds.
    /// Identical floors and caps impose fixed choices.
    pub upper: Option<Vec<f64>>,
    /// Optional posterior response draws, paired with forecasts or using the fixed baseline.
    #[serde(default)]
    pub draws: Vec<PolicyDraw>,
    /// Optional finite-support alternatives. When supplied, leave `draws` empty.
    /// Without either source the projection uses the reference point alone.
    pub bank: Option<ModelBank>,
    /// Optional response box in final policy units. Endpoints propagate signed
    /// shifts from the common baseline without reoptimizing the policy.
    pub interval: Option<ShockInterval>,
    /// One column per comparison direction, with rows stacked by date then outcome as
    /// in the baseline. Omit to skip the spanning test.
    pub comparison: Option<Vec<Vec<f64>>>,
    /// Optional innovation histories, moments and forecast signals. Requires
    /// an unbounded policy, so omit both `lower` and `upper`.
    pub wold: Option<WoldSpec>,
    /// Later decisions on the original dated menu, in chronological order.
    #[serde(default)]
    pub revisions: Vec<PolicyRevision>,
}

/// Sources of signed unit responses. All fits must be available at the stated vintage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PolicySource {
    /// Unique linear policy graph with one named innovation per policy direction.
    Policy {
        /// Unique solved policy graph whose response rows use model deviation units.
        fit: Box<crate::PolicyFit>,
        /// Named innovation for each column, repeated for different news tenors.
        shocks: Vec<String>,
    },
    /// Sequence-space consumption or asset responses from a household solution.
    Household {
        /// Solved household model with a Jacobian for each requested input.
        fit: Box<crate::HouseholdFit>,
        /// One input per instrument, each matching a unique Jacobian covering
        /// the horizon. Supported outcome names are `consumption` and `assets`.
        inputs: Vec<crate::HouseholdInput>,
    },
    /// Structural VAR responses, using the scale and cumulative convention of the fit.
    Identified {
        /// Structural impulse responses with impact at horizon zero.
        fit: Box<crate::ShockFit>,
        /// Zero-based structural shock column for each direction.
        columns: Vec<usize>,
    },
    /// Local projections, one fit for each outcome/instrument pair in row-major order.
    Local {
        /// Effects indexed by horizon and state, including horizon zero.
        fits: Vec<crate::ProjectionFit>,
        /// Requested LP state, absent for pooled estimates.
        state: Option<bool>,
    },
}

/// Policy equations `A y + D u = b`, with optional exact enforcement.
///
/// Here `y` stacks outcomes by forecast date and `u` holds one shift per
/// instrument. Use `outcomes` for `A`, `direct` for `D` and `rhs` for `b`.
/// All three must share the same nonempty equation axis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyRule {
    /// Equation rows by dated outcome columns.
    pub outcomes: Vec<Vec<f64>>,
    /// Rule rows by instrument columns. Omit for zero direct effects of choices.
    pub direct: Option<Vec<Vec<f64>>>,
    /// One target per rule equation in row order, in the equation’s units.
    pub rhs: Vec<f64>,
    /// Require every support point’s largest absolute rule residual to be
    /// at most `1e-9 × (1 + max_abs(rhs))`. When false, report residuals
    /// at the least-squares choice even if the rule cannot be attained.
    pub exact: bool,
}

/// Quadratic loss applied to dated deviations from a fixed target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyLoss {
    /// One target per baseline entry in matching outcome units and date order. Defaults to zero.
    pub target: Option<Vec<f64>>,
    /// Symmetric positive semidefinite weight matrix on dated outcomes. Default identity.
    pub weights: Option<Vec<Vec<f64>>>,
    /// Per-period discount in `(0, 1]`. The first forecast period has unit
    /// weight regardless of the order in which dates are supplied.
    pub discount: f64,
}

/// Transform anticipation by discounting fake news then delaying information updates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyInformation {
    /// Weight on an additional period of anticipation in `[0, 1]`.
    pub cognition: f64,
    /// Probability of retaining old expectations in `[0, 1]`.
    pub sticky: f64,
}

/// One joint response and forecast observation, with positive probability mass.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyDraw {
    /// Probability before normalization within a model.
    pub weight: f64,
    /// Paired dated path in original outcome units. Omit to reuse the common baseline.
    pub baseline: Option<Vec<f64>>,
    /// Response matrix with the common dated outcome and instrument axes.
    pub responses: Vec<Vec<f64>>,
}

/// Rectangular uncertainty set for the unit responses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockInterval {
    /// Lower response endpoints, dated outcome by instrument.
    pub lower: Vec<Vec<f64>>,
    /// Upper response endpoints in the same units and order.
    pub upper: Vec<Vec<f64>>,
}

/// Reoptimization on the original calendar, holding implemented choices fixed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyRevision {
    /// Next decision date before the final forecast.
    pub decision: i32,
    /// Input vintage no earlier than the previous vintage and no later than
    /// this revision’s decision date.
    pub vintage: i32,
    /// Original forecast dates in original order, including elapsed dates.
    pub dates: Vec<i32>,
    /// Updated forecast net of these interventions. Elapsed observations are fixed.
    pub baseline: Vec<f64>,
    /// Updated causal responses. Elapsed rows are held fixed by the kernel.
    pub responses: Vec<Vec<f64>>,
}

/// Dated plan update, relative to the previous announced shifts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyPlan {
    /// Later decision date at which unimplemented choices are reconsidered.
    pub decision: i32,
    /// Information vintage at this decision.
    pub vintage: i32,
    /// New policy vector, retaining already implemented shifts.
    pub shifts: Vec<f64>,
    /// Changes since the last decision, by policy direction.
    pub revision: Vec<f64>,
    /// Updated outcomes in original date-block order, including the fixed elapsed rows.
    pub path: Vec<f64>,
    /// Whether no announced choice changed at numerical precision.
    pub consistent: bool,
}

/// Finite parameter support for one labelled economy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BankModel {
    /// Unique candidate identifier carried into the model probability report.
    pub name: String,
    /// Positive finite model mass before combining evidence and normalizing over candidates.
    pub prior: f64,
    /// Dated row blocks, identical to the reference decision.
    pub dates: Vec<i32>,
    /// Outcome order shared with other models.
    pub outcomes: Vec<String>,
    /// Policy column labels shared with other models.
    pub instruments: Vec<String>,
    /// Unit per policy column, matching the reference menu exactly.
    pub units: Vec<String>,
    /// Weighted conditional response support for this economy.
    pub draws: Vec<PolicyDraw>,
    /// Additive log marginal likelihood from an independent estimation sample.
    /// Omit for a zero log adjustment, avoiding reuse of the empirical target.
    pub log_evidence: Option<f64>,
}

/// Restricted minimum-distance estimation against stacked empirical responses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelBank {
    /// Nonempty set of candidate economies, each with nonempty weighted support.
    pub models: Vec<BankModel>,
    /// Unique zero-based outcome-path rows in the empirical target.
    pub rows: Vec<usize>,
    /// One estimated response to the identified unit shock per selected row, in `rows` order.
    pub target: Vec<f64>,
    /// Square positive semidefinite covariance in target order. Omit only
    /// when providing `target_draws`. The tapered matrix with ridge added
    /// must be positive definite for the restricted loading fit.
    #[serde(default)]
    pub covariance: Vec<Vec<f64>>,
    /// Nonempty list of distinct zero-based instrument columns allowed to
    /// load on the shock. Other loadings are zero. The selected design must
    /// have full column rank at every support point.
    pub loading_columns: Vec<usize>,
    /// At least two paired draws in empirical target order. Leave `covariance`
    /// empty when using these draws to estimate it.
    pub target_draws: Option<Vec<Vec<f64>>>,
    /// Positive horizon distance at which triangular tapering reaches zero.
    pub bandwidth: usize,
    /// Nonnegative diagonal covariance addition in squared response units.
    pub ridge: f64,
    /// Number of reproducible posterior support samples to return.
    pub samples: usize,
    /// PCG seed. Exact integration of posterior moments is independent of this seed.
    pub seed: u32,
}

/// Marginal and conditional probabilities of one model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BankWeight {
    /// Name of the candidate economy.
    pub name: String,
    /// Integrated log likelihood including optional independent evidence.
    pub log_evidence: f64,
    /// Normalized probability of this economy after integrating its parameter support.
    pub probability: f64,
    /// Conditional posterior probabilities of the supplied parameter points.
    pub probabilities: Vec<f64>,
    /// Restricted GLS shock loadings per support point, in loading-column order.
    pub loadings: Vec<Vec<f64>>,
}

/// Quasi-posterior integration and replay diagnostics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BankFit {
    /// Model probabilities, loadings and evidence in candidate order.
    pub models: Vec<BankWeight>,
    /// Square target covariance after horizon tapering and diagonal regularization.
    pub covariance: Vec<Vec<f64>>,
    /// Diagonal addition applied in squared response units.
    pub ridge: f64,
    /// Zero-based model and within-model draw indices, empty when no replay samples are requested.
    pub samples: Vec<[usize; 2]>,
}

/// Innovation responses and contemporaneous covariance under one posterior draw.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WoldDraw {
    /// Positive finite weight normalized across Wold draws before averaging moments.
    pub weight: f64,
    /// Matrix of dated outcome rows by innovation columns, with impact at the first forecast date.
    pub impulses: Vec<Vec<f64>>,
    /// Positive semidefinite innovation covariance in the same shock order.
    pub covariance: Vec<Vec<f64>>,
    /// Matched unit policy responses. Omit for the reference matrix.
    pub responses: Option<Vec<Vec<f64>>>,
}

/// Linear Wold analysis of deviations, before and after reoptimizing each innovation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WoldSpec {
    /// Positive-mass draws of impulses, innovation covariances and policy responses.
    pub draws: Vec<WoldDraw>,
    /// Nonempty date-by-innovation rows for optional history reconstruction. Omit to skip convolution.
    pub history: Option<Vec<Vec<f64>>>,
    /// One row per visible signal and one column per innovation. Omit to skip the sufficiency test.
    pub signals: Option<Vec<Vec<f64>>>,
}

/// Conditional convolution of recorded innovations with the fitted Wold responses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyHistory {
    /// Baseline deviations by date then outcome.
    pub baseline: Vec<Vec<f64>>,
    /// Alternative deviations by date then outcome.
    pub path: Vec<Vec<f64>>,
}

/// Finite-horizon Wold second moments integrated over paired posterior draws.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyMoments {
    /// Unconditional baseline covariance truncated at the last horizon.
    pub baseline: Vec<Vec<f64>>,
    /// Counterfactual covariance at the same truncation.
    pub covariance: Vec<Vec<f64>>,
    /// Largest projection residual across draws, absent without forecast signals.
    pub sufficiency_error: Option<f64>,
    /// Posterior-mean historical and conditional deviations, if supplied.
    pub history: Option<PolicyHistory>,
}

/// Weighted posterior dispersion at the common policy choice.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectionRisk {
    /// Expected squared loss at the common choice minus expected conditional minimum loss.
    pub regret: f64,
    /// Between-economy variance of conditional means, by date then outcome in squared
    /// outcome units.
    pub model_variance: Vec<f64>,
    /// Posterior average of the within-economy variance at the common shifts, by date
    /// then outcome in squared outcome units.
    pub parameter_variance: Vec<f64>,
    /// Optimal shifts if each posterior support point were known.
    pub conditional_shifts: Vec<Vec<f64>>,
}

/// Results for one dated decision, in the declared path and policy units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CounterfactualFit {
    /// As-of decision date.
    pub decision: i32,
    /// Latest input vintage.
    pub vintage: i32,
    /// Row block dates in caller order.
    pub dates: Vec<i32>,
    /// Outcome labels repeated in this order within each date block of the path and
    /// response rows.
    pub outcomes: Vec<String>,
    /// Instrument labels in response-column and shift-vector order.
    pub instruments: Vec<String>,
    /// Physical unit of each shift in the same order as the instrument names.
    pub units: Vec<String>,
    /// Optimal, rule-implied or conditionally fixed instrument shifts.
    pub shifts: Vec<f64>,
    /// Mean outcome path across support points, stacked by caller date then outcome.
    pub path: Vec<f64>,
    /// Reference unit responses after any anticipation transformation.
    pub responses: Vec<Vec<f64>>,
    /// Expected loss without the intervention.
    pub baseline_loss: f64,
    /// Expected quadratic loss under the chosen intervention.
    pub loss: f64,
    /// Numerical rank of the weighted implementation matrix.
    pub rank: usize,
    /// Signed equation discrepancies stacked by support point. Rule residuals
    /// use equation units. In the absence of a rule the entries are weighted
    /// deviations from target. Neither includes the support probability factor.
    pub errors: Vec<f64>,
    /// Whether all requested target equations are attained to numerical tolerance.
    pub exact: bool,
    /// Zero-based positions in `instruments` where the chosen shift meets its floor.
    /// Empty if no floor binds.
    pub active_lower: Vec<usize>,
    /// Zero-based positions in `instruments` where the chosen shift meets its cap. A
    /// fixed shift can appear in both active sets.
    pub active_upper: Vec<usize>,
    /// Maximum projection residual against the reference span, absent without comparison directions.
    pub spanning_error: Option<f64>,
    /// Lower endpoints in date then outcome order at the chosen shifts. Absent without
    /// a response interval.
    pub lower: Option<Vec<f64>>,
    /// Upper endpoint in the same path order, absent together with the lower endpoint.
    pub upper: Option<Vec<f64>>,
    /// Dispersion and regret when ordinary draws or a model bank were supplied.
    pub uncertainty: Option<ProjectionRisk>,
    /// Candidate weights and conditional diagnostics only for a supplied model bank.
    pub bank: Option<BankFit>,
    /// Wold second moments and forecast information diagnostics. Absent when the
    /// request omits `wold`.
    pub moments: Option<PolicyMoments>,
    /// One plan per requested revision in chronological order, empty without revisions.
    pub plans: Vec<PolicyPlan>,
}
