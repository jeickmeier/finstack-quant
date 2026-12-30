use crate::PolicySpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Measurement and truncation choices for a policy in unit structural shocks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
// The cross-crate wire registry reserves RecoverySpec for credit recovery.
#[schemars(rename = "ShockRecoverySpec")]
pub struct RecoverySpec {
    /// Structural policy. Stationarity is required for innovations and population projections.
    pub policy: PolicySpec,
    /// Distinct policy variable names in measurement order. Empty requests a loss diagnostic.
    pub observables: Vec<String>,
    /// Measure first differences of levels, with measurement noise added after differencing.
    #[serde(default)]
    pub differences: bool,
    /// Independent observation noise variances in squared measurement units. Default zero.
    pub measurement_variance: Option<Vec<f64>>,
    /// Optionally rank all subsets of this cardinality. Excessive searches are rejected.
    pub subset_size: Option<usize>,
    /// Number of leads, including contemporaneous observations at lead zero.
    pub horizon: usize,
    /// Positive finite population VAR lag count.
    pub lags: usize,
}

/// Subset quality at the requested information horizon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoverySubset {
    /// Measurement labels retained in input order.
    pub observables: Vec<String>,
    /// Rank of contemporaneous structural impact.
    pub impact_rank: usize,
    /// Share of each innovation explained by the history through the last requested lead.
    pub explained: Vec<f64>,
    /// Mean of the shock shares, descending in the ranking.
    pub score: f64,
}

/// Finite-order projection of stationary observables.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResponseProjection {
    /// Lag-by-input rows and outcome columns, flat row-major.
    pub coefficients: Vec<f64>,
    /// Row-major residual covariance in measurement units squared.
    pub covariance: Vec<f64>,
    /// Finite-lag responses with true contemporaneous structural impacts.
    pub responses: Vec<f64>,
    /// Responses minus the exact responses in horizon, observable, shock order.
    pub truncation: Vec<f64>,
    /// Recursive Cholesky responses in horizon, observable, observable innovation order.
    pub recursive: Vec<f64>,
}

/// Minimal ABCD system and tests of structural recovery from observations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoveryFit {
    /// Measurement order in C and D.
    pub observables: Vec<String>,
    /// Structural shock order in B and D.
    pub shocks: Vec<String>,
    /// Dimension after controllability and observability reduction.
    pub order: usize,
    /// State transition in reduced coordinates, flat row-major.
    pub a: Vec<f64>,
    /// State loading by structural shock, flat row-major.
    pub b: Vec<f64>,
    /// Measurement loading on the previous state, flat row-major.
    pub c: Vec<f64>,
    /// Impact by structural shock, flat row-major.
    pub d: Vec<f64>,
    /// Numerical rank of D.
    pub impact_rank: usize,
    /// Finite transmission-zero moduli for full-column-rank D. Absent otherwise.
    pub zero_moduli: Option<Vec<f64>>,
    /// True if the noiseless measurements alone admit a strictly stable causal left inverse.
    pub recoverable: bool,
    /// Steady one-step prediction error covariance of measurements, flat row-major.
    pub innovations: Vec<f64>,
    /// Prediction gain from current observation innovations to next state, flat row-major.
    pub gain: Vec<f64>,
    /// Fractions of shock variance explained by the information set through each lead.
    pub explained: Vec<Vec<f64>>,
    /// Exact measurement responses in horizon, observable, shock order.
    pub responses: Vec<f64>,
    /// Finite-lag comparison. Absent if measurements or joint lag moments lack rank.
    pub projection: Option<ResponseProjection>,
    /// Requested subsets sorted by final mean information share, then by labels.
    pub ranking: Vec<RecoverySubset>,
}
