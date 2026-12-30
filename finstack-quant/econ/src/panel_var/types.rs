//! Calendar inputs, model choices and response layouts for dynamic panel GMM.
//!
//! Series labels determine both coefficient blocks and the order of recursive
//! shocks. A candidate changes the instrument design and lag width while all
//! candidates share the retained entity–date sample.

use crate::DynamicPanelFit;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A panel of jointly endogenous series, with gaps represented by absent
/// dates.
///
/// Input row order is arbitrary. [`crate::panel_var()`] restarts history at
/// each gap, while [`crate::panel_causality()`] needs uninterrupted
/// observations within every entity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelVarData {
    /// At least two distinct series labels in equation and shock order.
    pub names: Vec<String>,
    /// One entity identifier per row of `values`, in the same input order.
    pub entities: Vec<i32>,
    /// Integer calendar periods, unique within entity.
    pub periods: Vec<i32>,
    /// One row per entity–period pair and one finite level per label in
    /// `names`. Keep each series in consistent units across observations.
    pub values: Vec<Vec<f64>>,
}

/// Transformation removing time-invariant entity effects.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PanelVarTransform {
    /// First differences with initial noise covariance DD′.
    Fd,
    /// Forward orthogonal deviations dated at the following period. The
    /// forward mean ends at the last consecutive date in that run.
    Fod,
}

/// A candidate lag order and moment window.
///
/// The outcome lag count sets the common width of each series block. The
/// inclusive instrument window determines the available level instruments for
/// the transformed equation. All distances count calendar periods.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelVarModel {
    /// Positive number of lags per endogenous series.
    pub lags: usize,
    /// Earliest level instrument, at least two periods back.
    pub min_lag: usize,
    /// Last instrument lag, at least `min_lag` and supported by a consecutive run.
    pub max_lag: usize,
}

/// Andrews–Lu moment and model selection rule, minimized across candidates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PanelVarCriterion {
    /// Subtract twice the degrees of overidentification.
    Aic,
    /// Multiply degrees of overidentification by log of the entity count.
    Bic,
    /// Use 2.01 times log log of the entity count.
    Hq,
}

/// Dynamic panel VAR specification with explicit entity bootstrap schedules.
///
/// The common sample requires the largest `max(lags + 1, min_lag)` history
/// in the candidate list. Each design needs at least as many instruments as
/// slopes per equation and fewer instruments than contributing entities.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelVarSpec {
    /// Endogenous series, panel keys and recursive identification order.
    pub panel: PanelVarData,
    /// First differences or forward orthogonal deviations.
    pub transform: PanelVarTransform,
    /// Add level equations using one-period lagged changes as instruments.
    pub system: bool,
    /// Pool transformed and level moments separately across dates for each
    /// lag. False creates distinct date-specific instruments.
    pub collapse: bool,
    /// Estimate efficient issuer weights after one-step estimation.
    pub two_step: bool,
    /// Apply the Windmeijer covariance correction. Requires `two_step`.
    pub windmeijer: bool,
    /// Nonempty candidate list. Comparing multiple models requires two steps.
    pub models: Vec<PanelVarModel>,
    /// Criterion minimized across models on a common sample. Ties select the
    /// earliest candidate. A single one-step fit reports no objective.
    pub selection: PanelVarCriterion,
    /// Positive final response horizon, measured in calendar periods.
    pub horizon: usize,
    /// Draw by sampled entity ID, one ID per original entity with replacement.
    /// Each copy is a separate entity. Empty disables resampling.
    pub bootstrap: Vec<Vec<i32>>,
}

/// Equation-wise overidentification scores summed over responses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelVarScore {
    /// Lag and instrument window for this candidate score.
    pub model: PanelVarModel,
    /// Number of moment columns in each equation.
    pub instruments: usize,
    /// Sum of overidentifying restrictions across equations, zero for exact identification.
    pub df: usize,
    /// Summed efficient criteria, null for one step. This is a selection
    /// objective with correlated equations, without a joint chi-square claim.
    pub objective: Option<f64>,
    /// Andrews–Lu AIC, absent for one step.
    pub aic: Option<f64>,
    /// Andrews–Lu BIC, absent for one step.
    pub bic: Option<f64>,
    /// Andrews–Lu HQ, absent for one step.
    pub hq: Option<f64>,
}

/// Robust conditional exclusion test on all lags of one series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelVarWald {
    /// Label of the predictor being excluded.
    pub cause: String,
    /// Series whose conditional equation contains the tested lag block.
    pub response: String,
    /// Chi-square degrees of freedom, one restriction per fitted lag.
    pub df: usize,
    /// Wald statistic, absent for unsupported or singular restrictions.
    pub statistic: Option<f64>,
    /// Upper-tail chi-square probability, absent whenever the statistic is unresolved.
    pub p_value: Option<f64>,
}

/// Dynamic estimates, diagnostics and Cholesky impulse responses.
///
/// For K series and final horizon H, response arrays contain `(H + 1) × K × K`
/// entries and variance shares contain `H × K × K`. Shock varies fastest.
/// Bootstrap paths use these same layouts and are empty without draws.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PanelVarFit {
    /// Labels in equation and shock order.
    pub names: Vec<String>,
    /// Retained transformed dates over all entities.
    pub n_obs: usize,
    /// Zero-based selected model index, earliest on a tie.
    pub selected: usize,
    /// Selection measures for each candidate in supplied order.
    pub scores: Vec<PanelVarScore>,
    /// Equation fits in series order. Slopes are lag-major, then series.
    /// Residuals and AR diagnostics use first differences for both transforms.
    pub equations: Vec<DynamicPanelFit>,
    /// Raw instruments by equation row and moment column. Within each entity
    /// the transformed block precedes the corresponding optional level block.
    pub instrument_matrix: Vec<Vec<f64>>,
    /// Level innovation covariance in series order on both axes, estimated
    /// from differenced residuals under serial independence.
    pub covariance: Vec<Vec<f64>>,
    /// Largest modulus of the companion eigenvalues.
    pub spectral_radius: f64,
    /// True when all companion roots are resolved inside the unit circle.
    pub stable: bool,
    /// Joint tests that all lag coefficients vanish, by response then distinct predictor.
    pub granger: Vec<PanelVarWald>,
    /// Orthogonal responses from impact through horizon, then response and shock.
    pub irf: Vec<f64>,
    /// One-standard-deviation generalized responses with the same axes as irf.
    pub generalized: Vec<f64>,
    /// Variance shares at steps one through horizon, then response and shock.
    pub fevd: Vec<f64>,
    /// Orthogonal response paths by draw in supplied order, conditional on model choice.
    pub bootstrap_irf: Vec<Vec<f64>>,
    /// Variance share paths by draw in supplied order.
    pub bootstrap_fevd: Vec<Vec<f64>>,
}
