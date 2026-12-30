//! Public identification inputs and results.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Conditions on structural paths with zero-based shock, series and horizon indices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ShockRestriction {
    /// Restrict a finite-horizon response to be strictly positive or strictly negative.
    Sign {
        /// Row of the response matrix.
        response: usize,
        /// Structural column.
        shock: usize,
        /// Lag from the impulse, zero for impact.
        horizon: usize,
        /// Require a positive response when true and negative otherwise.
        positive: bool,
    },
    /// Exact linear zero imposed in the rotation's nullspace.
    Zero {
        /// Row of the response matrix.
        response: usize,
        /// Structural column.
        shock: usize,
        /// Lag from the impulse, zero for impact.
        horizon: usize,
    },
    /// Zero cumulative effect over the infinite horizon of a stable model.
    LongRunZero {
        /// Row of the long-run multiplier.
        response: usize,
        /// Structural column.
        shock: usize,
    },
    /// Closed bounds on a signed response in series units.
    Magnitude {
        /// Response row.
        response: usize,
        /// Structural column.
        shock: usize,
        /// Lag from the impulse.
        horizon: usize,
        /// Inclusive lower response in series units.
        lower: f64,
        /// Inclusive upper response in series units.
        upper: f64,
    },
    /// Closed bounds on a ratio of responses to the same shock. Use log series for elasticities.
    Elasticity {
        /// Numerator response row.
        response: usize,
        /// Denominator response row. Zero denominator rejects the draw.
        denominator: usize,
        /// Structural column.
        shock: usize,
        /// Common response lag.
        horizon: usize,
        /// Inclusive lower ratio.
        lower: f64,
        /// Inclusive upper ratio.
        upper: f64,
    },
    /// Sign of a realized structural innovation.
    Narrative {
        /// Exact period label, or zero-based innovation row when periods are omitted.
        date: i32,
        /// Structural innovation column.
        shock: usize,
        /// Require positive when true, negative otherwise.
        positive: bool,
    },
    /// Historical contribution from the beginning of the sample through a given date.
    Contribution {
        /// Last included period label, or zero-based innovation row if periods are omitted.
        date: i32,
        /// Affected series.
        response: usize,
        /// Structural column.
        shock: usize,
        /// Required sign of the selected contribution, omitted for either sign.
        positive: Option<bool>,
        /// Require absolute dominance over the sum of other absolute contributions
        /// when true, or over each individual absolute contribution otherwise.
        dominant: bool,
    },
}

/// Identification strategy for the reduced-form covariance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum IdentificationMethod {
    /// Ordered lower triangular factor with positive diagonal.
    Cholesky,
    /// Blanchard–Quah lower triangular cumulative long-run responses.
    LongRun,
    /// A prespecified square factor reproducing the supplied covariance.
    Supplied {
        /// Row-major impact matrix, by response and structural shock.
        impact: Vec<f64>,
    },
    /// Solve A u = B e, with identity structural covariance and exact moment restrictions.
    System {
        /// Row-major A. Omit for identity. A null cell is a free coefficient.
        a: Option<Vec<Option<f64>>>,
        /// Row-major B. Omit for identity. A null cell is a free coefficient.
        b: Option<Vec<Option<f64>>>,
    },
    /// Gaussian nullspace rotations restricted by signs, magnitudes and observed shocks.
    Rotations {
        /// Joint linear, inequality and historical conditions, in reporting order.
        restrictions: Vec<ShockRestriction>,
        /// Positive number of admissible rotations to retain.
        draws: usize,
        /// Maximum number of candidate draws. Exhaustion returns a validation error.
        budget: usize,
        /// PCG64 stream-zero seed.
        seed: u32,
        /// Treat signs as soft Uhlig penalties and rank candidates across the full budget.
        /// Other constraints remain hard. False enforces strict signs and stops once filled.
        uhlig: bool,
    },
    /// A single excluded proxy for the structural shock in the target column.
    Proxy {
        /// Finite scalar instrument per innovation date, in the same order.
        instrument: Vec<f64>,
        /// Series whose impact normalizes the proxy and also the identified shock column.
        target: usize,
        /// Pointwise coverage in (0,1) for weak-proxy robust confidence sets.
        level: f64,
    },
    /// Maximize the average target forecast error share over a horizon interval.
    HorizonShare {
        /// Series and identified structural column.
        target: usize,
        /// First forecast horizon, at least one.
        start: usize,
        /// Last forecast horizon, no greater than the specification horizon.
        end: usize,
        /// Impose a zero impact on the target before maximizing.
        zero_impact: bool,
    },
    /// Maximize the target variance share integrated over an angular frequency band.
    FrequencyShare {
        /// Series and identified structural column.
        target: usize,
        /// Inclusive lower angular frequency in radians per observation, at least zero.
        lower: f64,
        /// Inclusive upper frequency in radians per observation, at most pi.
        upper: f64,
        /// Number of equal subintervals for trapezoidal quadrature, at least two.
        intervals: usize,
        /// Impose a zero impact on the target before maximizing.
        zero_impact: bool,
    },
}

/// Reduced-form model and assumptions for structural identification.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IdentificationSpec {
    /// Series labels, lag count, intercept convention and final response horizon.
    pub spec: crate::VarSpec,
    /// Equation-major VAR coefficients, optional intercept then lag-major blocks.
    pub coefficients: Vec<f64>,
    /// Positive definite row-major innovation covariance in series order.
    pub covariance: Vec<f64>,
    /// Optional row-major residuals by date and series, required for narratives and proxies.
    pub innovations: Option<Vec<f64>>,
    /// Consecutive integer period ordinals aligned with innovation rows. Omit for zero-based dates.
    pub periods: Option<Vec<i32>>,
    /// Restriction system including any randomization policy.
    pub method: IdentificationMethod,
}

/// External-instrument relevance and weak-identification robust inference conditional on VAR lags.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProxyDiagnostics {
    /// Identified impact column and normalizing response row.
    pub target: usize,
    /// Squared heteroskedasticity-robust t statistic of the target proxy covariance. Absent for zero sampling variance.
    pub relevance: Option<f64>,
    /// Upper chi-square probability with one degree of freedom. Absent for zero sampling variance.
    pub p_value: Option<f64>,
    /// True if zero relevance cannot be rejected at the supplied confidence level.
    pub weak: bool,
    /// Pointwise coverage used for inversion.
    pub level: f64,
    /// Fieller sets per unit target impact, horizon then response, in ascending interval order.
    /// Missing endpoints denote infinite tails. Other structural columns remain unidentified.
    pub sets: Vec<Vec<crate::AndersonRubinComponent>>,
}

/// Structural impact estimates. Square arrays are row-major, response by shock.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IdentificationFit {
    /// Ordered response and shock labels.
    pub names: Vec<String>,
    /// Exact identification settings, including restrictions and seed.
    pub method: IdentificationMethod,
    /// Selected impact for unit standard deviation structural innovations.
    pub impact: Vec<f64>,
    /// One structural standard deviation per impulse, before any rescaling.
    pub scales: Vec<f64>,
    /// All retained impact factors in candidate order or ascending penalty order.
    pub impacts: Vec<Vec<f64>>,
    /// Orthogonal matrices multiplying the ordered Cholesky factor on the right.
    pub rotations: Vec<Vec<f64>>,
    /// Selected impulse path, horizon zero through H, then response and shock.
    pub responses: Vec<f64>,
    /// Coordinatewise minimum response over retained rotations.
    pub lower: Vec<f64>,
    /// Coordinatewise maximum response over retained rotations.
    pub upper: Vec<f64>,
    /// Total proposals considered, including unsuccessful restrictions.
    pub attempts: usize,
    /// Counts by first failed restriction, in caller order.
    pub rejections: Vec<usize>,
    /// Uhlig penalty per retained candidate when requested.
    pub penalties: Vec<f64>,
    /// Solved contemporaneous equation matrix when a structural system was requested.
    pub a: Option<Vec<f64>>,
    /// Solved shock loading matrix when a structural system was requested.
    pub b: Option<Vec<f64>>,
    /// Maximized fraction of forecast or spectral variance, otherwise absent.
    pub share: Option<f64>,
    /// Instrument relevance and identification-robust sets for a proxy fit.
    pub proxy: Option<ProxyDiagnostics>,
}
