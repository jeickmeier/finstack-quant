//! Contracts for information experiments.
//!
//! [`crate::InformationSpec`] selects the decision or estimation problem. Match the
//! corresponding [`crate::InformationFit`] variant before interpreting gains,
//! likelihoods or response arrays.

use crate::{AttentionFit, AttentionSpec, KalmanSpec, LinearFit};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub(super) type Rows = Vec<Vec<f64>>;

/// Information constraint on one Gaussian signal experiment.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum InformationBudget {
    /// Nonnegative Shannon capacity in bits per period. Zero prohibits learning.
    Bits(f64),
    /// Nonnegative units of squared loss per nat. Zero permits perfect observation.
    Price(f64),
    /// Observe the state without error, including irrelevant coordinates.
    Full,
}

/// One regime of a deterministic sequence of attention opportunities.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InformationRegime {
    /// Innovation covariance entering this date's prior, except at the initial date.
    /// The last covariance also determines the stationary terminal regime.
    pub covariance: Rows,
    /// Information constraint for the current date.
    pub budget: InformationBudget,
}

/// A cohort observing all structural shocks at random update dates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InformationCohort {
    /// Independent probability of refreshing information this period in `[0, 1]`.
    pub probability: f64,
    /// Square loading of the cohort's average nowcast in the current equation.
    pub loading: Rows,
}

/// Local tracking problem for a household type.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InformationHousehold {
    /// Positive population probability for this type. The weights across all supplied
    /// types must sum to one.
    pub mass: f64,
    /// Strictly positive prior variance of the scalar announcement in squared input
    /// units.
    pub variance: f64,
    /// Marginal optimum response to a unit of news.
    pub exposure: f64,
    /// Positive utility loss per squared deviation from this optimum.
    pub curvature: f64,
    /// Signal constraint specific to this household.
    pub budget: InformationBudget,
    /// Nonempty square full-information Jacobian, with response dates in rows and
    /// announcement target dates in columns. All household types share the same date
    /// grid.
    pub jacobian: Rows,
    /// Optional finite-action environment with its own Shannon constraint in nats.
    pub choices: Option<AttentionSpec>,
}

/// Structural information experiment with row-major nested input matrices.
///
/// [`crate::information()`] returns the matching [`crate::InformationFit`] variant.
/// The Gaussian experiment can supply a stationary system for likelihood comparison.
/// Sticky and dispersed experiments approximate a history with finitely many
/// coefficients. Supply nonempty square, symmetric positive semidefinite
/// covariances and tracking loss matrices with a common state order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub enum InformationSpec {
    /// Quadratic Gaussian tracking for one decision or a stationary Markov system.
    Gaussian {
        /// Square positive semidefinite covariance in state order. It describes
        /// pre-signal uncertainty for a single decision or the innovation covariance
        /// for a Markov state.
        prior: Rows,
        /// Symmetric positive semidefinite tracking loss matrix with both axes in the
        /// state order of `prior`.
        loss: Rows,
        /// Capacity, information price or exact information.
        budget: InformationBudget,
        /// Stable one-period transition in state order. Omit for a single independent
        /// decision.
        transition: Option<Rows>,
        /// Discount on future error costs in [0,1), default zero.
        discount: Option<f64>,
        /// One loading per current state for the forecast used in the
        /// error-on-revision slope. Omit to forecast the first state coordinate.
        target: Option<Vec<f64>>,
    },
    /// Anticipated changes in uncertainty or information constraints with stationary continuation.
    Dynamic {
        /// Positive semidefinite covariance immediately before the first update.
        initial: Rows,
        /// Stable physical transition in state order.
        transition: Rows,
        /// Square tracking loss matrix in the same state order as `initial`, shared
        /// across regimes.
        loss: Rows,
        /// Per-period discount on future tracking losses in [0,1).
        discount: f64,
        /// Nonempty path of regimes in decision order. The final regime determines the
        /// stationary continuation beyond the supplied dates.
        regimes: Vec<InformationRegime>,
    },
    /// Blocks target a direct linear exposure plus other blocks' average actions.
    Strategic {
        /// Prior covariance indexed by the state columns of `exposures` on both axes,
        /// common to all decision blocks.
        prior: Rows,
        /// Direct target exposures, one row per decision block, columns in state order.
        exposures: Rows,
        /// Square strategic coefficients, responding block by source block.
        coupling: Rows,
        /// Positive quadratic loss weight for each block.
        weights: Vec<f64>,
        /// Shared bits or common price across the independent signal experiments.
        budget: InformationBudget,
    },
    /// Select an information regime by exact Gaussian likelihood over a finite grid.
    Estimate {
        /// One or more candidate systems with zero forecast horizon, such as those
        /// returned by Gaussian, sticky or dispersed solutions.
        /// Each must measure the same ordered variables in identical units.
        systems: Vec<KalmanSpec>,
        /// Rectangular sample in chronological rows and common measurement order. Use
        /// `None` for missing cells. At least one observation must be present.
        observations: Vec<Vec<Option<f64>>>,
    },
    /// Consensus error on revision regression, all entries matched to the same outturn.
    Revisions {
        /// Realizations for at least three consecutive target dates in the same units
        /// as the forecasts.
        realized: Vec<f64>,
        /// One later-origin consensus forecast per realized target. Its difference
        /// from `previous` is the revision.
        current: Vec<f64>,
        /// Earlier-origin consensus forecasts in the same order, units and target
        /// dates as `current`.
        previous: Vec<f64>,
        /// Bartlett HAC truncation lag in target periods, from zero through one less
        /// than the number of matched targets.
        bandwidth: usize,
    },
    /// Heterogeneous endogenous gains, sequence responses and finite-action choices.
    Household {
        /// Predictability of news one period ahead, in `[0, 1]`.
        persistence: f64,
        /// One or more household types sharing a common date grid.
        households: Vec<InformationHousehold>,
    },
    /// Backward Riccati recursion for a lag, expected lead and cohort nowcasts.
    Sticky {
        /// Square coefficient on the last realization.
        lag: Rows,
        /// Square coefficient on the full-information one-period-ahead expectation.
        lead: Rows,
        /// Square covariance of contemporaneous innovations, with both axes in the
        /// order of the lag equations.
        covariance: Rows,
        /// One or more cohorts with refresh probabilities and square loadings matching
        /// the equation dimension.
        cohorts: Vec<InformationCohort>,
        /// Positive count of moving-average coefficient blocks starting with the
        /// contemporaneous response.
        horizon: usize,
        /// At least two complete chronological rows in equation order for the Whittle
        /// likelihood. Omit to solve only the equilibrium and response moments.
        observations: Option<Rows>,
    },
    /// Dispersed forecasts from histories of a noisy public state with idiosyncratic errors.
    Dispersed {
        /// Stable transition with next-state rows and current-state columns in
        /// fundamental state order.
        transition: Rows,
        /// Innovation covariance in the state order of `transition`, before adding
        /// signal noise.
        covariance: Rows,
        /// Covariance of white signal noise shared across observers.
        common: Rows,
        /// Covariance of independent white signal noise averaged out of consensus.
        private: Rows,
        /// Square loading on consensus, with identity less this loading on fundamentals.
        feedback: Rows,
        /// Positive number of retained signal dates including today. This also
        /// sets the length of the response sequence.
        horizon: usize,
        /// At least two complete chronological rows of consensus observations in state
        /// order for the Whittle likelihood. Omit to skip likelihood evaluation.
        observations: Option<Rows>,
    },
}

/// One certified allocation of Gaussian attention.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InformationAllocation {
    /// State-by-state error covariance immediately before the current signal arrives.
    pub prior: Rows,
    /// State-by-state error covariance after one individual incorporates the signal.
    pub posterior: Rows,
    /// Consensus response to the true state innovation in original coordinates.
    pub gain: Rows,
    /// Covariance of individual forecast revisions, equal to prior minus posterior.
    pub innovation: Rows,
    /// Covariance in a revision due to private noise alone.
    pub private_noise: Rows,
    /// Marginal continuation loss per unit of prior uncertainty.
    pub shadow: Rows,
    /// Realized information in bits. Absent for exact revelation of a random state.
    pub bits: Option<f64>,
    /// Marginal loss saved per nat. At zero capacity this is the entry threshold.
    pub price: f64,
    /// Dimension of the subspace on which the optimal signal conveys information.
    pub rank: usize,
    /// Population error-on-revision slope for the requested stationary target.
    /// Absent on transition paths or when consensus revisions have zero variance.
    pub slope: Option<f64>,
    /// State and individual conditional mean stacked in that order, measuring the mean.
    /// Supplied for steady-state allocations only.
    pub system: Option<KalmanSpec>,
    /// Number of fixed point sweeps.
    pub iterations: usize,
    /// Maximum scaled covariance or marginal value discrepancy.
    pub residual: f64,
}

/// Finite moving-average equilibrium and spectral diagnostics.
///
/// Inspect `truncated` even when the fixed point converges. Autocovariances, the state
/// representation and any spectral likelihood describe the retained finite filter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InformationMovingAverage {
    /// Impact through the last requested lag. Response rows, innovation columns.
    /// Dispersed systems place common signal errors after fundamental shocks.
    pub coefficients: Vec<Rows>,
    /// E[y(t) y(t-k)'] of the reported finite filter starting at lag zero.
    pub autocovariance: Vec<Rows>,
    /// Cumulative information weights by cohort and lag for sticky systems.
    pub weights: Rows,
    /// Mean-zero shift-register representation of the reported finite filter.
    pub system: KalmanSpec,
    /// Gaussian frequency-domain log likelihood excluding the estimated mean. Absent
    /// when observations were omitted.
    pub whittle: Option<f64>,
    /// Iterations in the tail or consensus fixed point.
    pub iterations: usize,
    /// Largest scaled equation discrepancy in the retained finite system.
    pub residual: f64,
    /// Largest remaining cohort mass or boundary response relative to path scale.
    pub truncation: f64,
    /// True if the boundary diagnostic exceeds 1e-8.
    pub truncated: bool,
}

/// Results corresponding to each structural information experiment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub enum InformationFit {
    /// One-period or stationary tracking allocation with forecast gains and posterior
    /// uncertainty.
    Gaussian(Box<InformationAllocation>),
    /// Forward and backward path under anticipated regimes.
    Dynamic {
        /// One allocation per supplied regime in chronological order, excluding the
        /// stationary continuation.
        path: Vec<InformationAllocation>,
        /// Stationary allocation under the last regime.
        terminal: Box<InformationAllocation>,
    },
    /// Coupled decisions under independent signals, with information use and responses
    /// by block.
    Strategic {
        /// Consensus exposure to fundamentals by block.
        responses: Rows,
        /// Bits per block. Absent for unbounded revelation.
        bits: Vec<Option<f64>>,
        /// Common price per nat.
        price: f64,
        /// Best-response sweeps.
        iterations: usize,
        /// Maximum scaled exposure residual.
        residual: f64,
    },
    /// Finite-grid maximum likelihood with common data and masks across candidates.
    Estimate {
        /// Log likelihood of every system, in request order.
        log_likelihoods: Vec<f64>,
        /// Zero-based index of the first maximal likelihood.
        selected: usize,
    },
    /// Full HAC regression of consensus error on revision with intercept.
    Revisions {
        /// Regression diagnostics and coefficients in intercept, revision order.
        fit: Box<LinearFit>,
    },
    /// Announcement responses and optional discrete choices by household.
    Household {
        /// Endogenous updating gains in household order.
        gains: Vec<f64>,
        /// Population-weighted response after accounting for news, with response dates
        /// in rows and target dates in columns.
        jacobian: Rows,
        /// Solved discrete menus when supplied, in household order.
        choices: Vec<Option<AttentionFit>>,
    },
    /// Finite responses and cumulative updating weights for sticky-information
    /// cohorts.
    Sticky(Box<InformationMovingAverage>),
    /// Finite consensus responses to fundamentals and common signal errors under
    /// dispersed information.
    Dispersed(Box<InformationMovingAverage>),
}
