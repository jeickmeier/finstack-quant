//! Targets and prior support for structural estimation. Minimum distance reports
//! estimates in the requested parameter order. DSGE-VAR returns one posterior record
//! per support point.

use crate::ModelSpec;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One coefficient to match in the original units of the target series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MatchTarget {
    /// A structural VAR or local-projection response to a labelled innovation.
    Impulse {
        /// Declared variable whose level deviation is measured at the requested
        /// horizon.
        variable: String,
        /// Model innovation corresponding to the identified shock.
        shock: String,
        /// Periods since impact, starting at zero.
        horizon: usize,
        /// Positive size of the empirical impulse in model innovation standard deviations.
        scale: f64,
        /// Observed response in level deviations for this shock size.
        value: f64,
    },
    /// Exact population covariance between the current and a lagged series.
    Autocovariance {
        /// Declared model variable measured at the current date.
        variable: String,
        /// Declared model variable measured the specified number of periods earlier.
        other: String,
        /// Nonnegative number of periods separating the two observations.
        lag: usize,
        /// Empirical covariance in product units.
        value: f64,
    },
    /// Raw moment of a simulated deviation from steady state.
    SimulatedMoment {
        /// Model variable whose simulated deviations enter the raw moment.
        variable: String,
        /// Integer exponent from one through four.
        power: usize,
        /// Empirical mean of the specified power.
        value: f64,
    },
    /// Demeaned sample cross product, divided by the number of overlapping dates.
    SimulatedCovariance {
        /// Model variable on the current side of each overlapping pair.
        variable: String,
        /// Model variable on the earlier side of each overlapping pair.
        other: String,
        /// Lag in periods leaving at least two overlapping observations.
        lag: usize,
        /// Empirical covariance in product units.
        value: f64,
    },
}

/// Minimum-distance problem evaluated on a unique stationary linear policy.
///
/// Use [`crate::match_model()`] with one weight row and column per target. Only
/// simulated targets need draws. Reusing the same draws throughout fitting keeps the
/// loss and its derivatives comparable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MatchSpec {
    /// Declared model. Starting parameter values and strict bounds come from the declarations.
    pub model: ModelSpec,
    /// Unique names to vary in estimation order, at most 32.
    pub parameters: Vec<String>,
    /// Ordered response, covariance or simulation targets. Supply at least as many
    /// targets as parameters with independent local sensitivity to each coefficient.
    pub targets: Vec<MatchTarget>,
    /// Symmetric positive definite loss weights, square in target order.
    pub weight: Vec<Vec<f64>>,
    /// Required only for simulated targets. Common innovations in unit standard
    /// deviations by date and declared shock. Initial deviations are zero.
    pub draws: Option<Vec<Vec<f64>>>,
    /// Initial draw rows discarded from sample moments, default zero. Use zero without
    /// simulation. Leave at least one row after burn-in and two overlapping rows for
    /// every simulated covariance.
    #[serde(default)]
    pub burn: usize,
}

/// Weighted least-squares fit with local sensitivity diagnostics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MatchFit {
    /// Requested names indexing estimates and columns of the sensitivity matrix.
    pub parameters: Vec<String>,
    /// Estimated parameter values in declaration units.
    pub estimates: Vec<f64>,
    /// Model-implied moments or responses in the units and order of the supplied
    /// targets.
    pub fitted: Vec<f64>,
    /// One signed discrepancy per target, fitted minus empirical, before weighting.
    pub residuals: Vec<f64>,
    /// Weighted residual sum of squares.
    pub loss: f64,
    /// Raw target derivatives, one row per target and column per varied parameter.
    pub sensitivity: Vec<Vec<f64>>,
    /// Singular values of the weighted sensitivity, largest first.
    pub singular_values: Vec<f64>,
    /// Numerical column rank of the weighted sensitivity.
    pub rank: usize,
    /// Completed quasi-Newton steps.
    pub iterations: usize,
}

/// One point of a discrete joint prior on structural parameters and VAR shrinkage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DsgeVarPoint {
    /// Positive shrinkage strength λ multiplied by the sample size after initial lags
    /// to set prior sample weight. Omit to impose the structural population projection
    /// exactly.
    pub strength: Option<f64>,
    /// Named changes to declared model coefficients. Omitted parameters keep their values.
    #[serde(default)]
    pub parameters: BTreeMap<String, f64>,
    /// Finite, strictly positive prior mass for this joint calibration and strength.
    /// Masses are normalized over all supplied points.
    pub mass: f64,
}

/// Del Negro and Schorfheide conditional likelihood with an explicit finite hierarchy.
///
/// [`crate::dsge_var()`] conditions on the initial lag rows. Each prior point combines
/// parameter values with a shrinkage setting. The point order is preserved in the
/// posterior, including exact-restriction points.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DsgeVarSpec {
    /// Structural equations with independent unit-variance innovations.
    pub model: ModelSpec,
    /// Distinct endogenous variable names in VAR order. Their number must equal the
    /// number of structural shocks.
    pub variables: Vec<String>,
    /// Complete equally spaced observations in steady-state deviations by date then variable.
    pub data: Vec<Vec<f64>>,
    /// Positive lag count strictly below the number of rows in `data`. The initial lag
    /// observations condition the likelihood.
    pub lags: usize,
    /// Include a constant before the lag terms, with prior mean zero.
    #[serde(default)]
    pub intercept: bool,
    /// Nonempty joint prior over calibrations and shrinkage strengths.
    pub prior: Vec<DsgeVarPoint>,
    /// Last included response horizon in model periods. Set to zero for impact only.
    pub horizons: usize,
}

/// Conditional posterior at one joint calibration and strength.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DsgeVarPosterior {
    /// Input support point, including its unnormalized mass.
    pub point: DsgeVarPoint,
    /// Log marginal likelihood conditional on the point and presample lags.
    pub log_evidence: f64,
    /// Posterior probability of this point after normalizing over the entire joint
    /// prior.
    pub probability: f64,
    /// Stationary covariance blocks E[y(t)y(t−h)ᵀ] from zero through lag order, row-major within lag.
    pub autocovariances: Vec<Vec<f64>>,
    /// Population coefficients by equation, optional constant then lag-major slopes.
    pub population_coefficients: Vec<f64>,
    /// Population prediction-error covariance in row-major order.
    pub population_covariance: Vec<f64>,
    /// Posterior inverse-Wishart degrees of freedom, absent under exact restrictions.
    pub df: Option<f64>,
    /// Conditional mean coefficients in population coefficient order.
    pub coefficients: Vec<f64>,
    /// Conditional mean innovation covariance in row-major order.
    pub covariance: Vec<f64>,
    /// Maximum absolute companion root of the conditional mean coefficients.
    pub spectral_radius: f64,
    /// Orthogonal impact rotation in observed variable by structural shock order, row-major.
    pub rotation: Vec<f64>,
    /// Responses at conditional mean parameters, flattened by horizon, variable and shock.
    pub responses: Vec<f64>,
}

/// Conditional evidence and Bayesian averaging over the supplied support.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DsgeVarFit {
    /// Observed series in the order shared by equations and response rows.
    pub variables: Vec<String>,
    /// Shock labels in equation declaration order.
    pub shocks: Vec<String>,
    /// Number of usable observations after conditioning on initial lags.
    pub n_obs: usize,
    /// Marginal log density integrated over both VAR parameters and the joint prior.
    pub log_evidence: f64,
    /// Index of the highest posterior mass, first in a tie.
    pub map_index: usize,
    /// One conditional posterior per input support point in the original prior order.
    pub points: Vec<DsgeVarPosterior>,
    /// Posterior mean coefficients in equation-major order.
    pub coefficients: Vec<f64>,
    /// Posterior mass average of conditional plug-in responses in horizon, variable and shock order.
    pub responses: Vec<f64>,
}
