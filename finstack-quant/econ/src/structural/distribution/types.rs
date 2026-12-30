use crate::HouseholdSpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Single-asset distribution studies and recursive forecast evaluation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub enum AggregateLawSpec {
    /// Winberry exponential density matching standardized wealth moments.
    Density {
        /// Finite lower and upper asset limits.
        bounds: [f64; 2],
        /// Mean followed by centered moments of orders two through six at most.
        moments: Vec<f64>,
        /// Positive count of equal panels, each integrated with eight Legendre nodes.
        segments: usize,
    },
    /// Project the Young histogram and jointly solve linearized household decisions.
    Reiter {
        /// Fixed-grid stationary endowment or production economy, without matching.
        household: Box<HouseholdSpec>,
        /// Positive number of independent distribution modes to keep.
        rank: usize,
        /// Number of response dates including the surprise date.
        horizon: usize,
        /// One-date common transfer in goods per household.
        transfer: f64,
        /// Optional number of stationary conditional moments to fit per income, two through six.
        moments: Option<usize>,
    },
    /// Iterate a log-capital forecast law against endogenous savings and histogram paths.
    KrusellSmith {
        /// Fixed-grid production household with firm and constant bond supply.
        household: Box<HouseholdSpec>,
        /// Increasing positive aggregate capital nodes bracketing the stationary and simulated economies.
        capital_grid: Vec<f64>,
        /// Distinct log productivity deviations from the stationary firm's productivity.
        productivity: Vec<f64>,
        /// Current-by-next aggregate regime probabilities, independent of household income transitions.
        transition: Vec<Vec<f64>>,
        /// Consecutive zero-based aggregate regimes for policy fitting.
        training: Vec<usize>,
        /// Separate zero-based regime path for the unanchored forecast test.
        audit: Vec<usize>,
        /// Number of initial training dates excluded from regression.
        burn_in: usize,
        /// Maximum absolute coefficient fixed-point residual, in (0, 0.001].
        tolerance: f64,
        /// Positive limit for outer policy and forecast iterations.
        max_iterations: usize,
    },
    /// Den Haan forecast accuracy from an externally estimated law.
    DenHaan {
        /// Starting aggregate capital, strictly positive.
        initial: f64,
        /// Positive realized levels following each productivity observation.
        reference: Vec<f64>,
        /// Consecutive log productivity deviations, starting with the initial date.
        productivity: Vec<f64>,
        /// Intercept, log capital slope and log productivity slope.
        coefficients: [f64; 3],
    },
}

/// Smooth density in standardized asset powers on the declared support.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WealthDensity {
    /// Multipliers of centered standardized powers in increasing order.
    pub coefficients: Vec<f64>,
    /// Log integral of the unnormalized centered exponential in level units.
    pub log_normalizer: f64,
    /// Recovered mean and centered moments in original asset units.
    pub recovered: Vec<f64>,
    /// Largest absolute standardized moment error.
    pub residual: f64,
    /// Accepted Newton steps.
    pub iterations: usize,
    /// Ordered asset quadrature nodes.
    pub nodes: Vec<f64>,
    /// Probability mass per node, including the quadrature weight.
    pub probabilities: Vec<f64>,
}

/// Out-of-sample recursive log-capital forecast errors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastAudit {
    /// Reference capital path after the starting date.
    pub reference: Vec<f64>,
    /// Capital predicted from the previous forecast at each step.
    pub forecast: Vec<f64>,
    /// Absolute log error times 100, by date.
    pub errors: Vec<f64>,
    /// Largest absolute log error times 100.
    pub maximum: f64,
    /// Average absolute log error times 100.
    pub mean: f64,
}

/// Distribution results for the selected study.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
pub enum AggregateLawFit {
    /// Continuous maximum entropy density and convergence diagnostics.
    Density(WealthDensity),
    /// First-order responses around the deterministic aggregate steady state.
    Reiter {
        /// Stationary probability by income then asset, flattened.
        stationary: Vec<f64>,
        /// Orthonormal basis by flattened cell then retained coordinate.
        basis: Vec<Vec<f64>>,
        /// Singular values retained from the mass-preserving histogram operator.
        singular_values: Vec<f64>,
        /// End-of-date mass deviations by date and flattened cell.
        distribution: Vec<Vec<f64>>,
        /// Changes in end-of-period aggregate assets in goods.
        assets: Vec<f64>,
        /// First-order changes in the wealth Gini, absent at nonpositive stationary mean.
        gini: Option<Vec<f64>>,
        /// Maximum absolute deviation in total mass across dates.
        mass_error: f64,
        /// Conditional smooth stationary wealth densities by income, when requested.
        densities: Vec<WealthDensity>,
        /// First-order changes in density multipliers using the stationary standardized
        /// basis. Rows are dates, columns are income then moment, absent without densities.
        density_changes: Option<Vec<Vec<f64>>>,
    },
    /// Fixed point of household decisions and the forecast regression.
    KrusellSmith {
        /// Intercept, log capital and log productivity coefficients used in household expectations.
        coefficients: [f64; 3],
        /// Post-burn-in coefficient of determination of the unrestricted regression.
        r_squared: f64,
        /// Maximum absolute difference between perceived and refitted coefficients.
        residual: f64,
        /// Number of outer iterations, including the convergence check.
        iterations: usize,
        /// Held-out capital comparisons, initialized at steady state only once.
        audit: ForecastAudit,
    },
    /// Standalone recursive forecast audit.
    DenHaan(ForecastAudit),
}
