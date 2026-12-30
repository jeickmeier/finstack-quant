//! Public wire records for projection, inference and diagnostics.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A dated counterfactual. Paths stack outcomes within each date in caller order.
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
    /// Physical unit of a unit shift in each instrument.
    pub units: Vec<String>,
    /// Forecast under the old rule, date by outcome, in levels or deviations.
    pub baseline: Vec<f64>,
    /// Unit responses, one column per instrument. Omit when supplying a fitted source.
    #[serde(default)]
    pub responses: Vec<Vec<f64>>,
    /// Model or empirical adapter in place of explicit responses.
    pub source: Option<PolicySource>,
    /// Implementation periods in instrument order, default the first forecast date.
    pub implementation: Option<Vec<i32>>,
    /// Anticipation operators for a full date-by-date news menu.
    pub information: Option<PolicyInformation>,
    /// Discounted quadratic objective. Default sum of squared outcome levels.
    pub loss: Option<PolicyLoss>,
    /// Alternative rule. Omit to minimize expected loss.
    pub rule: Option<PolicyRule>,
    /// Instrument floors in the stated units. Omit for no lower bounds.
    pub lower: Option<Vec<f64>>,
    /// Instrument caps. Identical floors and caps impose fixed choices.
    pub upper: Option<Vec<f64>>,
    /// Optional posterior response draws, paired with forecasts or using the fixed baseline.
    #[serde(default)]
    pub draws: Vec<PolicyDraw>,
    /// Finite-support alternatives in place of ordinary posterior draws.
    pub bank: Option<ModelBank>,
    /// Response confidence endpoints for sign-aware propagation of the chosen shifts.
    pub interval: Option<ShockInterval>,
    /// Comparison policy directions to test against the response span, in path rows.
    pub comparison: Option<Vec<Vec<f64>>>,
    /// Innovation histories, second moments and observable forecast information.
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
        /// Solved graph in deviation units.
        fit: Box<crate::PolicyFit>,
        /// Named innovation for each column, repeated for different news tenors.
        shocks: Vec<String>,
    },
    /// Sequence-space consumption or asset responses from a household solution.
    Household {
        /// Solved household model with a Jacobian for each requested input.
        fit: Box<crate::HouseholdFit>,
        /// Household inputs in instrument order.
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

/// Policy equations A y + D u = b, with optional exact enforcement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyRule {
    /// Equation rows by dated outcome columns.
    pub outcomes: Vec<Vec<f64>>,
    /// Direct effects of choices on equations. Defaults to zero.
    pub direct: Option<Vec<Vec<f64>>>,
    /// Equation right-hand sides.
    pub rhs: Vec<f64>,
    /// Reject a nonzero residual instead of reporting the nearest attainable path.
    pub exact: bool,
}

/// Quadratic loss applied to dated deviations from a fixed target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyLoss {
    /// Date-by-outcome target path. Defaults to zero.
    pub target: Option<Vec<f64>>,
    /// Symmetric positive semidefinite weight matrix on dated outcomes. Default identity.
    pub weights: Option<Vec<Vec<f64>>>,
    /// Per-period discount in (0,1], applied from the first date.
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
    /// Paired baseline in the original outcome units or the common fixed baseline.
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
    /// Latest admissible input vintage for this revision.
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
    /// Reoptimization period.
    pub decision: i32,
    /// Information vintage at this decision.
    pub vintage: i32,
    /// New policy vector, retaining already implemented shifts.
    pub shifts: Vec<f64>,
    /// Changes since the last decision, by policy direction.
    pub revision: Vec<f64>,
    /// Updated path including realized outcomes.
    pub path: Vec<f64>,
    /// Whether no announced choice changed at numerical precision.
    pub consistent: bool,
}

/// Finite parameter support for one labelled economy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BankModel {
    /// Unique model identifier.
    pub name: String,
    /// Strictly positive prior mass.
    pub prior: f64,
    /// Dated row blocks, identical to the reference decision.
    pub dates: Vec<i32>,
    /// Outcome order shared with other models.
    pub outcomes: Vec<String>,
    /// Policy column labels shared with other models.
    pub instruments: Vec<String>,
    /// Unit per policy column.
    pub units: Vec<String>,
    /// Weighted conditional response support for this economy.
    pub draws: Vec<PolicyDraw>,
    /// Log marginal likelihood from an independent estimation sample, e.g. bridge evidence.
    pub log_evidence: Option<f64>,
}

/// Restricted minimum-distance estimation against stacked empirical responses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelBank {
    /// Candidate economies in reporting order.
    pub models: Vec<BankModel>,
    /// Unique zero-based outcome-path rows in the empirical target.
    pub rows: Vec<usize>,
    /// Stacked estimated responses to one identified unit shock.
    pub target: Vec<f64>,
    /// Empirical covariance of the stacked estimates, before taper and ridge.
    #[serde(default)]
    pub covariance: Vec<Vec<f64>>,
    /// Permitted instrument columns of the shock loading. Excluded entries are fixed at zero.
    pub loading_columns: Vec<usize>,
    /// Optional paired empirical target draws in place of a supplied covariance.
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
    /// Posterior probability across economies.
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
    /// Model probabilities, loadings and evidence.
    pub models: Vec<BankWeight>,
    /// Tapered and regularized target covariance.
    pub covariance: Vec<Vec<f64>>,
    /// Applied diagonal regularization.
    pub ridge: f64,
    /// Sampled zero-based (model,parameter) pairs.
    pub samples: Vec<[usize; 2]>,
}

/// Innovation responses and contemporaneous covariance under one posterior draw.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WoldDraw {
    /// Unnormalized positive probability mass.
    pub weight: f64,
    /// Baseline response path per innovation, starting at impact.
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
    /// Chronological realized innovations, optionally including future conditional shocks.
    pub history: Option<Vec<Vec<f64>>>,
    /// Shock combinations visible in the forecast, one row per signal.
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
    /// Maximum residual when projecting required shifts on available forecast signals.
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
    /// Between-economy variance of the conditional mean outcome path.
    pub model_variance: Vec<f64>,
    /// Expected within-economy variance of outcomes.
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
    /// Outcome order per date.
    pub outcomes: Vec<String>,
    /// Column order.
    pub instruments: Vec<String>,
    /// Shift units per column.
    pub units: Vec<String>,
    /// Optimal, rule-implied or conditionally fixed instrument shifts.
    pub shifts: Vec<f64>,
    /// Probability-weighted counterfactual path.
    pub path: Vec<f64>,
    /// Reference unit responses after any anticipation transformation.
    pub responses: Vec<Vec<f64>>,
    /// Expected loss without the intervention.
    pub baseline_loss: f64,
    /// Expected quadratic loss under the chosen intervention.
    pub loss: f64,
    /// Numerical rank of the weighted implementation matrix.
    pub rank: usize,
    /// Signed equation discrepancies, stacked by posterior support point.
    pub errors: Vec<f64>,
    /// Whether all requested target equations are attained to numerical tolerance.
    pub exact: bool,
    /// Zero-based binding floor indices.
    pub active_lower: Vec<usize>,
    /// Zero-based binding cap indices.
    pub active_upper: Vec<usize>,
    /// Maximum residual of the supplied direction menu against the reference span.
    pub spanning_error: Option<f64>,
    /// Lower endpoint of the conditional path for the signed response box.
    pub lower: Option<Vec<f64>>,
    /// Corresponding upper endpoint.
    pub upper: Option<Vec<f64>>,
    /// Parameter and model uncertainty, if evaluated.
    pub uncertainty: Option<ProjectionRisk>,
    /// Model-selection diagnostics.
    pub bank: Option<BankFit>,
    /// Wold second moments and forecast information diagnostics.
    pub moments: Option<PolicyMoments>,
    /// Subsequent policy decisions.
    pub plans: Vec<PolicyPlan>,
}
