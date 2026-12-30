//! Public identification inputs and results.
//!
//! Keep response rows and shock columns distinct. A dated condition uses
//! an innovation period, while a response restriction uses elapsed time
//! from a hypothetical impulse.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Conditions on structural paths with zero-based shock, series and horizon indices.
///
/// Combine conditions on one rotation. Narrative and contribution conditions
/// require innovations. Dated contributions include propagation of earlier
/// innovations, even when the date is beyond the requested response horizon.
///
/// # References
///
/// Antolín-Díaz and Rubio-Ramírez (2018), [Narrative Sign Restrictions for SVARs](https://doi.org/10.1257/aer.20161852),
/// motivate conditioning on historical innovations and their contributions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ShockRestriction {
    /// Restrict a finite-horizon response to be strictly positive or strictly negative.
    Sign {
        /// Zero-based series row in the response matrix.
        response: usize,
        /// Zero-based column of the structural impact factor.
        shock: usize,
        /// Lag from the impulse, zero for impact.
        horizon: usize,
        /// Require a positive response when true and negative otherwise.
        positive: bool,
    },
    /// Exact linear zero imposed in the rotation's nullspace.
    Zero {
        /// Zero-based series row in the response matrix.
        response: usize,
        /// Zero-based column of the structural impact factor.
        shock: usize,
        /// Lag from the impulse, zero for impact.
        horizon: usize,
    },
    /// Zero cumulative effect over the infinite horizon of a stable model.
    LongRunZero {
        /// Zero-based series row of the stable long-run multiplier.
        response: usize,
        /// Zero-based column of the structural impact factor.
        shock: usize,
    },
    /// Closed bounds on a signed response in series units.
    Magnitude {
        /// Zero-based index of the affected series.
        response: usize,
        /// Zero-based column of the structural impact factor.
        shock: usize,
        /// Response lag in observation periods, zero for impact.
        horizon: usize,
        /// Inclusive lower response in series units.
        lower: f64,
        /// Inclusive upper response in series units.
        upper: f64,
    },
    /// Closed bounds on a ratio of responses to the same shock. Use log series for elasticities.
    Elasticity {
        /// Zero-based series row supplying the ratio numerator.
        response: usize,
        /// Denominator response row. Zero denominator rejects the draw.
        denominator: usize,
        /// Zero-based column of the structural impact factor.
        shock: usize,
        /// Common numerator and denominator lag, zero for impact.
        horizon: usize,
        /// Inclusive lower bound on the signed response ratio.
        lower: f64,
        /// Inclusive upper bound on the signed response ratio.
        upper: f64,
    },
    /// Sign of a realized structural innovation.
    Narrative {
        /// Exact period label, or zero-based innovation row when periods are omitted.
        date: i32,
        /// Zero-based structural innovation column at the requested date.
        shock: usize,
        /// Require positive when true, negative otherwise.
        positive: bool,
    },
    /// Historical contribution from the beginning of the sample through a given date.
    Contribution {
        /// Last included period label, or zero-based innovation row if periods are omitted.
        date: i32,
        /// Zero-based index of the series receiving the contribution.
        response: usize,
        /// Zero-based column of the structural impact factor.
        shock: usize,
        /// Required sign of the selected contribution, omitted for either sign.
        positive: Option<bool>,
        /// Require absolute dominance over the sum of other absolute contributions
        /// when true, or over each individual absolute contribution otherwise.
        dominant: bool,
    },
}

/// Identification strategy for the reduced-form covariance.
///
/// Cholesky and LongRun use the supplied ordering. Rotations explore a
/// set of admissible factors. Proxy and share criteria identify only one
/// direction, so avoid assigning economic names to their completion columns.
///
/// # References
///
/// - Blanchard and Quah (1988), [The Dynamic Effects of Aggregate Demand and Supply Disturbances](https://doi.org/10.3386/w2737),
///   for exclusion restrictions on cumulative responses.
/// - Uhlig (2005), [What are the effects of monetary policy on output? Results from an agnostic identification procedure](https://doi.org/10.1016/j.jmoneco.2004.05.007),
///   for sign penalties. Here the penalty ranks a finite candidate set.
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
        /// Proposal cap, at least `draws`. Exhausting it before filling the requested
        /// number of admissible rotations returns a validation error.
        budget: usize,
        /// PCG64 stream-zero seed for reproducible candidate rotations.
        seed: u32,
        /// Treat response signs as soft Uhlig penalties and rank the entire budget.
        /// True requires at least one response sign restriction.
        /// Other constraints remain hard. False enforces strict signs and stops once filled.
        uhlig: bool,
    },
    /// A single excluded proxy for the structural shock in the target column.
    Proxy {
        /// One finite proxy per innovation date for at least three dates. The proxy
        /// must vary and have nonzero sample covariance with the target innovation.
        instrument: Vec<f64>,
        /// Zero-based target response for normalization, also the identified shock column.
        target: usize,
        /// Pointwise coverage in (0,1) for weak-proxy robust confidence sets.
        level: f64,
    },
    /// Maximize the average target forecast error share over a horizon interval.
    HorizonShare {
        /// Zero-based target series index, also the identified structural column.
        target: usize,
        /// First forecast horizon, at least one.
        start: usize,
        /// Last included forecast step, at least `start` and no greater than the model horizon.
        end: usize,
        /// Impose a zero impact on the target before maximizing. True requires at least two series.
        zero_impact: bool,
    },
    /// Maximize the target variance share integrated over an angular frequency band.
    FrequencyShare {
        /// Zero-based target series index, also the identified structural column.
        target: usize,
        /// Inclusive lower angular frequency in radians per observation, at least zero.
        lower: f64,
        /// Inclusive upper frequency in radians per observation, above `lower` and at most π.
        upper: f64,
        /// Number of equal subintervals for trapezoidal quadrature, at least two.
        intervals: usize,
        /// Impose a zero impact on the target before maximizing. True requires at least two series.
        zero_impact: bool,
    },
}

/// Reduced-form model and assumptions for structural identification.
///
/// For k series and p lags, supply k equation rows of k × p coefficients
/// plus one leading constant per equation if requested. Innovation rows
/// exclude the initial lag window. Periods require matching innovations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IdentificationSpec {
    /// Series order, positive lag count, intercept convention and final response horizon.
    /// Use at most 128 series and at most 1,024 lag coefficients per equation.
    pub spec: crate::VarSpec,
    /// Equation-major VAR coefficients, optional intercept then lag-major blocks.
    pub coefficients: Vec<f64>,
    /// Positive definite row-major innovation covariance in series order.
    pub covariance: Vec<f64>,
    /// Nonempty row-major residuals by date and series when supplied. Required for
    /// narratives, contribution restrictions, proxies and explicit period labels.
    pub innovations: Option<Vec<f64>>,
    /// Consecutive integer period ordinals aligned with innovation rows. Omit for zero-based dates.
    pub periods: Option<Vec<i32>>,
    /// Restriction system including any randomization policy.
    pub method: IdentificationMethod,
}

/// External-instrument relevance and weak-identification robust inference conditional on VAR lags.
///
/// Check the sets even when the relevance statistic is large. One
/// coordinate can have a disconnected or unbounded confidence set.
/// Instrument exclusion remains an assumption of the analysis.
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
    /// Pointwise coverage probability used for Fieller confidence set inversion.
    pub level: f64,
    /// Fieller sets per unit target impact, horizon then response, in ascending interval order.
    /// Missing endpoints denote infinite tails. Other structural columns remain unidentified.
    pub sets: Vec<Vec<crate::AndersonRubinComponent>>,
}

/// Structural impact estimates. Square arrays are row-major, response by shock.
///
/// The reported impact and response path belong to the same candidate.
/// The lower and upper envelopes can switch candidates between cells.
/// Only the chosen method's optional diagnostics are populated.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IdentificationFit {
    /// One label per series in response-row and shock-column order.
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
    /// Counts by first failed restriction in request order, empty outside rotations.
    pub rejections: Vec<usize>,
    /// Penalty per retained candidate under soft signs, empty otherwise.
    pub penalties: Vec<f64>,
    /// Solved contemporaneous equation matrix when a structural system was requested.
    pub a: Option<Vec<f64>>,
    /// Solved shock loading matrix when a structural system was requested.
    pub b: Option<Vec<f64>>,
    /// Maximized fraction of forecast or spectral variance, otherwise absent.
    pub share: Option<f64>,
    /// Instrument relevance and identification-robust sets, absent outside proxy identification.
    pub proxy: Option<ProxyDiagnostics>,
}
