//! Public inputs and outputs for structural shock accounting.

use crate::{IdentificationMethod, VarSpec};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Reduced-form VAR to identify and propagate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ShockSource {
    /// Estimate a complete ordinary least-squares VAR with ML covariance divisor.
    Estimated {
        /// Flat chronological rows including the initial lag window, in series order.
        values: Vec<f64>,
        /// Consecutive integer ordinals for all rows, defaulting to zero-based positions.
        periods: Option<Vec<i32>>,
    },
    /// Use a known system or an externally estimated reduced form.
    Fixed {
        /// Equation rows, optional intercept first, then lag one through p in series order.
        coefficients: Vec<f64>,
        /// Positive definite innovation covariance in row-major series order.
        covariance: Vec<f64>,
        /// Optional past inputs for reconstruction and dated identification restrictions.
        history: Option<ShockHistory>,
    },
}

/// Chronological inputs to the historical decomposition of a specified VAR.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockHistory {
    /// Initial p observations flattened oldest first, with series varying fastest.
    pub initial: Vec<f64>,
    /// Consecutive integer ordinals of the subsequent innovation rows.
    pub periods: Vec<i32>,
    /// Flat date-by-series reduced-form innovations in original units.
    pub innovations: Vec<f64>,
    /// Optional date-by-series deterministic increments added alongside the intercept.
    pub deterministic: Option<Vec<f64>>,
}

/// Impact normalization applied to an entire structural impulse path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockScale {
    /// Unique zero-based structural shock column to rescale.
    pub shock: usize,
    /// Zero-based series measuring that shock at impact.
    pub response: usize,
    /// Nonzero desired instantaneous response in that series' original units.
    pub target: f64,
}

/// Resample full, centered innovation vectors across dates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ShockResampling {
    /// Independent dates sampled with replacement.
    Iid,
    /// Moving blocks sampled from uniformly chosen complete windows.
    Block {
        /// Consecutive observations per block, at least two and smaller than sample size.
        length: usize,
    },
    /// Independent Rademacher multipliers shared across each date's series and proxy.
    Wild,
}

/// Pointwise sampling intervals for structural shocks in an estimated system.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ShockInference {
    /// Gaussian VAR asymptotic delta method, available for stable ordered Cholesky fits.
    Theoretical {
        /// Central pointwise coverage probability strictly between zero and one.
        level: f64,
    },
    /// Refit and identify each synthetic history, conditioning on the first p rows.
    Bootstrap {
        /// Central pointwise coverage probability strictly between zero and one.
        level: f64,
        /// Number of bootstrap refits. At least two are required.
        draws: usize,
        /// Unsigned 32-bit seed for repeatable PCG streams.
        seed: u32,
        /// Policy for drawing aligned date vectors.
        resampling: ShockResampling,
        /// Optional residual pilot count for Kilian bias adjustment before resampling.
        kilian: Option<usize>,
    },
}

/// Configuration of structural and generalized responses and forecast-error accounting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockSpec {
    /// Variable order, lag convention, constant flag and positive horizon H.
    pub spec: VarSpec,
    /// Known equations or complete observations to estimate.
    pub source: ShockSource,
    /// Identification restrictions applied to the point estimate and every refit.
    pub method: IdentificationMethod,
    /// Optional structural normalizations. Unspecified shocks move by one standard deviation.
    #[serde(default)]
    pub scales: Vec<ShockScale>,
    /// Report structural and generalized impulse paths as running sums when true.
    #[serde(default)]
    pub cumulative: bool,
    /// Angular frequency ranges in radians per period, each inside [0, π].
    #[serde(default)]
    pub bands: Vec<[f64; 2]>,
    /// Innovation dates for which to isolate individual event contributions.
    #[serde(default)]
    pub events: Vec<i32>,
    /// Optional pointwise confidence intervals for estimated systems only.
    pub inference: Option<ShockInference>,
}

/// Structural and generalized finite-horizon variance shares for one frequency range.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockFrequency {
    /// Lower and upper angular frequencies in radians per period.
    pub band: [f64; 2],
    /// Band contributions divided by full-spectrum H-step variance, response by shock.
    pub structural: Vec<f64>,
    /// Structural shares renormalized within each response and band.
    pub within: Vec<f64>,
    /// Generalized contributions relative to full H-step variance, without normalization.
    pub generalized: Vec<f64>,
    /// Band contributions divided by each response's full-spectrum generalized sum.
    pub normalized: Vec<f64>,
    /// Generalized shares renormalized within this band.
    pub within_generalized: Vec<f64>,
}

/// Contributions at all response dates from one date's structural innovations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockEvent {
    /// Integer ordinal of the innovation, in the historical period convention.
    pub period: i32,
    /// Date by response by shock, zero before the event.
    pub contributions: Vec<f64>,
}

/// Historical paths after conditioning on the initial lag window.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockAccounting {
    /// Response dates in chronological order.
    pub periods: Vec<i32>,
    /// Observed or implied date-by-series levels in original units.
    pub observations: Vec<f64>,
    /// Recovered date-by-shock innovations in standard deviation units.
    pub shocks: Vec<f64>,
    /// Propagation of the initial lag window alone, date by response.
    pub initial: Vec<f64>,
    /// Contribution of the constant and deterministic increments, date by response.
    pub deterministic: Vec<f64>,
    /// Contributions of all past and current shocks, date by response by shock.
    pub contributions: Vec<f64>,
    /// Sum of the initial, deterministic and shock paths, date by response.
    pub reconstructed: Vec<f64>,
    /// Requested dated contributions in request order.
    pub events: Vec<ShockEvent>,
}

/// Pointwise structural IRF and variance share confidence bounds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockIntervals {
    /// Central coverage requested, not simultaneous across horizons.
    pub level: f64,
    /// Number of synthetic samples attempted, including rejected fits.
    pub attempts: usize,
    /// Number of rank-deficient or singular bootstrap refits.
    pub rejected_fits: usize,
    /// Number of refits rejected by identification restrictions.
    pub rejected_identifications: usize,
    /// Number of identified bootstrap refits, zero for theoretical bounds.
    pub refits: usize,
    /// Number of identified paths entering the empirical quantiles.
    pub paths: usize,
    /// Lower structural bounds in the reported response order and units.
    pub response_lower: Vec<f64>,
    /// Upper structural bounds in the reported response order and units.
    pub response_upper: Vec<f64>,
    /// Lower FEVD bounds. Gaussian bands are not clipped to the unit interval.
    pub fevd_lower: Vec<f64>,
    /// Upper FEVD bounds in horizon by response by shock order.
    pub fevd_upper: Vec<f64>,
}

/// Structural impulse paths, generalized shares, frequency and historical decompositions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShockFit {
    /// Series order, lag count, constant flag and horizon.
    pub spec: VarSpec,
    /// Standard-deviation impact matrix, response by shock before normalization.
    pub impact: Vec<f64>,
    /// Proxy relevance and conditional response-ratio sets, when an instrument identifies a column.
    pub proxy: Option<crate::ProxyDiagnostics>,
    /// Applied structural shock sizes in standard-deviation units.
    pub multipliers: Vec<f64>,
    /// Whether reported impulse responses are running sums.
    pub cumulative: bool,
    /// Structural responses, horizon 0 through H by response by shock.
    pub responses: Vec<f64>,
    /// Structural variance shares for horizons 1 through H by response by shock.
    pub fevd: Vec<f64>,
    /// Generalized one-standard-deviation responses, horizon 0 through H by response by innovation.
    pub generalized_responses: Vec<f64>,
    /// Raw generalized FEVD for horizons 1 through H by response by innovation.
    pub generalized: Vec<f64>,
    /// Generalized FEVD rescaled to unit row sums for each horizon and response.
    pub normalized: Vec<f64>,
    /// Exact H-step finite-spectrum shares, in requested band order.
    pub frequency: Vec<ShockFrequency>,
    /// Historical accounting in original units for the selected identification.
    pub history: Option<ShockAccounting>,
    /// Optional structural confidence bands.
    pub intervals: Option<ShockIntervals>,
}
