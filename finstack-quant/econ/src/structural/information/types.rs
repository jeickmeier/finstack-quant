//! Contracts for information experiments.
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
    /// Population fraction. Across households the fractions sum to one.
    pub mass: f64,
    /// Prior variance of the scalar news, in squared input units.
    pub variance: f64,
    /// Marginal optimum response to a unit of news.
    pub exposure: f64,
    /// Positive utility loss per squared deviation from this optimum.
    pub curvature: f64,
    /// Signal constraint specific to this household.
    pub budget: InformationBudget,
    /// Full-information sequence Jacobian by response date then announcement target date.
    pub jacobian: Rows,
    /// Optional finite-action environment with its own Shannon constraint in nats.
    pub choices: Option<AttentionSpec>,
}

/// Structural information experiment with row-major nested input matrices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub enum InformationSpec {
    /// Quadratic Gaussian tracking for one decision or a stationary Markov system.
    Gaussian {
        /// Prior covariance for one decision, or innovation covariance under a transition.
        prior: Rows,
        /// Positive semidefinite quadratic loss on tracking errors.
        loss: Rows,
        /// Capacity, information price or exact information.
        budget: InformationBudget,
        /// Stable state transition. Omit for a single independent decision.
        transition: Option<Rows>,
        /// Discount on future error costs in [0,1), default zero.
        discount: Option<f64>,
        /// Loadings of a target forecast on the current state, default first coordinate.
        target: Option<Vec<f64>>,
    },
    /// Anticipated changes in uncertainty or information constraints with stationary continuation.
    Dynamic {
        /// Positive semidefinite covariance immediately before the first update.
        initial: Rows,
        /// Stable physical transition in state order.
        transition: Rows,
        /// Current quadratic tracking loss.
        loss: Rows,
        /// Intertemporal discount in [0,1).
        discount: f64,
        /// Chronological regimes. The last one persists beyond the path.
        regimes: Vec<InformationRegime>,
    },
    /// Blocks target a direct linear exposure plus other blocks' average actions.
    Strategic {
        /// Common prior state covariance.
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
        /// Candidate systems returned by Gaussian, sticky or dispersed solutions.
        /// Each must measure the same ordered variables in identical units.
        systems: Vec<KalmanSpec>,
        /// Chronological observation rows, with missing cells represented by null.
        observations: Vec<Vec<Option<f64>>>,
    },
    /// Consensus error on revision regression, all entries matched to the same outturn.
    Revisions {
        /// Realized outcomes in consecutive target-date order.
        realized: Vec<f64>,
        /// Consensus forecasts made at the later origin.
        current: Vec<f64>,
        /// Previous consensus forecasts for the same targets.
        previous: Vec<f64>,
        /// Nonnegative Bartlett HAC truncation lag in target periods.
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
        /// Same-date structural innovation covariance.
        covariance: Rows,
        /// Cohort-specific refresh probabilities and equilibrium coefficients.
        cohorts: Vec<InformationCohort>,
        /// Number of moving-average coefficients including impact.
        horizon: usize,
        /// Optional complete chronological observations by variable for Whittle inference.
        observations: Option<Rows>,
    },
    /// Dispersed forecasts from histories of a noisy public state with idiosyncratic errors.
    Dispersed {
        /// Stable state transition.
        transition: Rows,
        /// Covariance of the fundamental innovations.
        covariance: Rows,
        /// Covariance of white signal noise shared across observers.
        common: Rows,
        /// Covariance of independent white signal noise averaged out of consensus.
        private: Rows,
        /// Square loading on consensus, with identity less this loading on fundamentals.
        feedback: Rows,
        /// Number of signal dates retained including today and number of response lags.
        horizon: usize,
        /// Optional complete chronological consensus observations for Whittle inference.
        observations: Option<Rows>,
    },
}

/// One certified allocation of Gaussian attention.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InformationAllocation {
    /// Pre-signal error covariance.
    pub prior: Rows,
    /// Individual posterior error covariance.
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
    /// Number of informative signal directions.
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
    /// Gaussian frequency-domain log likelihood, excluding the estimated mean.
    pub whittle: Option<f64>,
    /// Iterations in the tail or consensus fixed point.
    pub iterations: usize,
    /// Largest scaled equilibrium discrepancy.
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
    /// One-period or stationary tracking allocation.
    Gaussian(Box<InformationAllocation>),
    /// Forward and backward path under anticipated regimes.
    Dynamic {
        /// Allocations in chronological order.
        path: Vec<InformationAllocation>,
        /// Stationary allocation under the last regime.
        terminal: Box<InformationAllocation>,
    },
    /// Coupled independent signal experiments.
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
        /// Population-weighted news-adjusted sequence Jacobian.
        jacobian: Rows,
        /// Solved discrete menus when supplied, in household order.
        choices: Vec<Option<AttentionFit>>,
    },
    /// Sticky cohort responses.
    Sticky(Box<InformationMovingAverage>),
    /// Dispersed consensus responses.
    Dispersed(Box<InformationMovingAverage>),
}
