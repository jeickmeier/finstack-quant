//! Scheduled fiscal forecasts and their evidence as of each decision.

use crate::{
    ArdlSpec, BootstrapSpec, Combination, CombinationFit, ForecastActual, ForecastPoint,
    ForecastSchedule, MacroPath, NowcastFit, NowcastSpec, PeerComparison, PredictiveDistribution,
    ReleasePolicy, ResidualDependence, Scenario, SimulationSpec,
};
use finstack_quant_core::Result;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Fiscal period with an explicit closing day. Consecutive quarters differ by one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FiscalPeriod {
    /// Fiscal quarter ordinal, with Q1 divisible by four.
    pub period: i32,
    /// Final day of this quarter in days since 1970-01-01.
    pub period_end: i32,
}

/// One observed scalar, possibly revising an earlier release of the same series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Release {
    /// Unique source ID, stable under input reordering.
    pub id: String,
    /// Issuer key, or `macro` for a common economic series.
    pub entity: String,
    /// Series name. Keep one unit and accounting basis per name.
    pub name: String,
    /// Fiscal quarter being measured.
    pub period: i32,
    /// Final day covered, in days since 1970-01-01.
    pub period_end: i32,
    /// First publication day of this version, in days since 1970-01-01.
    pub available: i32,
    /// Observation in the declared series units, with genuine zeros retained.
    pub value: f64,
}

/// External guidance as originally issued, including later updates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Guidance {
    /// Stable source key.
    pub id: String,
    /// Borrower identifier.
    pub entity: String,
    /// Name of the forecast measure.
    pub name: String,
    /// Fiscal quarter covered by this forecast.
    pub period: i32,
    /// Publication day in days since 1970-01-01.
    pub available: i32,
    /// External model name, for example `management`.
    pub model: String,
    /// Published value in original target units.
    pub value: f64,
}

/// Point-in-time eligibility and classification of a peer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Membership {
    /// Source key of this membership record.
    pub id: String,
    /// Issuer identifier.
    pub entity: String,
    /// Sector used for estimation and comparison.
    pub sector: String,
    /// Size and currency bucket for comparable dollar measures.
    pub comparable: String,
    /// First effective publication day in days since 1970-01-01.
    pub available: i32,
    /// False removes the issuer from this date forward.
    pub active: bool,
    /// Reserve this name for evaluation and exclude it from panel estimation.
    #[serde(default)]
    pub holdout: bool,
}

/// A decision and the information available to it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    /// Unique decision ID.
    pub id: String,
    /// Fiscal quarter of the decision, or the closed quarter for pre-release estimates.
    pub origin: i32,
    /// Closing day of the origin quarter, measured since 1970-01-01.
    pub period_end: i32,
    /// Decision day since 1970-01-01.
    pub decision: i32,
    /// Inclusive information cutoff, strictly before the decision day.
    pub cutoff: i32,
    /// Earlier snapshot of this origin to attribute nowcast revisions against.
    pub previous_cutoff: Option<i32>,
    /// Recurring decision slot. Compare only matching slots across quarters.
    pub slot: String,
    /// Unique offsets from the origin. Zero means a nowcast or post-close estimate.
    pub horizons: Vec<u32>,
}

/// A common quarterly economic driver, in VAR column order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Driver {
    /// Series key for releases under the entity `macro`.
    pub name: String,
    /// Original units, for example `decimal` for an annual rate.
    pub unit: String,
}

/// Target and predictor selection for one borrower equation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Target {
    /// Series name on actuals and external forecasts.
    pub name: String,
    /// Reporting units, e.g. `USD` or `decimal`.
    pub unit: String,
    /// True to rank larger peer values first.
    pub higher_better: bool,
    /// Lag candidates. Names outside the macro list are lagged borrower exposures.
    pub dynamics: Option<ArdlSpec>,
    /// Predictors with separate sector slopes in the pooled model.
    #[serde(default)]
    pub interactions: Vec<String>,
    /// Positive level series for compounding arithmetic quarterly growth.
    pub growth_of: Option<String>,
}

/// A named combination evaluated after the constituent models.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Blend {
    /// Output model key distinct from every input model.
    pub name: String,
    /// Components, weighting scheme and estimation window.
    pub spec: Combination,
}

fn one() -> usize {
    1
}

/// Prior out-of-sample predictions for single-date combination weighting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArchivedForecast {
    /// Fiscal decision that originally produced the forecasts.
    pub schedule: ForecastSchedule,
    /// Frozen predictions for these models without later realized outcomes.
    pub forecasts: Vec<ForecastPoint>,
}

/// Quarterly forecast schedule, dated inputs and model choices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuarterlyForecastSpec {
    /// Earlier forecasts preceding this replay. Outcomes come from dated releases.
    #[serde(default)]
    pub archive: Vec<ArchivedForecast>,
    /// Issuers to predict. Other supplied issuers can contribute to estimation.
    pub issuers: Vec<String>,
    /// All expected decisions, including those for which inputs may be missing.
    pub decisions: Vec<Decision>,
    /// Fiscal ends required for forward horizons and historical slot matching.
    #[serde(default)]
    pub calendar: Vec<FiscalPeriod>,
    /// Named outcomes and driver sets.
    pub targets: Vec<Target>,
    /// Quarterly releases including earlier versions of revised values.
    pub releases: Vec<Release>,
    /// External forecasts including budgets and revisions.
    #[serde(default)]
    pub guidance: Vec<Guidance>,
    /// Point-in-time panel membership changes.
    #[serde(default)]
    pub membership: Vec<Membership>,
    /// Common macroeconomic series in path order.
    #[serde(default)]
    pub drivers: Vec<Driver>,
    /// Named external models or seasonal, arima, dynamic, nardl, pooled, within, mixed and quantile.
    pub models: Vec<String>,
    /// Additional forecasts with weights frozen at each decision.
    #[serde(default)]
    pub combinations: Vec<Blend>,
    /// Monthly releases and bridge equations for the unfinished macro history.
    pub nowcast: Option<NowcastSpec>,
    /// Additional driver restrictions relative to the baseline.
    #[serde(default)]
    pub scenarios: Vec<Scenario>,
    /// Maximum VAR lag order in quarterly periods. Defaults to one.
    #[serde(default = "one")]
    pub max_lags: usize,
    /// Fixed length of the training window in fiscal quarters. Omit to expand.
    pub window: Option<usize>,
    /// Use issuer and period clustering for panel fits instead of issuer clustering.
    #[serde(default)]
    pub two_way: bool,
    /// Propagate economic and borrower shocks with fixed fitted coefficients.
    pub simulation: Option<SimulationSpec>,
    /// Optional coefficient bootstrap in the direct quantile models.
    pub bootstrap: Option<BootstrapSpec>,
    /// Actual vintage permitted when estimating combination weights.
    #[serde(default)]
    pub policy: ReleasePolicy,
}

pub(super) fn supports_scenario(model: &str) -> bool {
    matches!(model, "dynamic" | "nardl" | "pooled" | "within" | "mixed")
}

impl QuarterlyForecastSpec {
    // Driver positions are shared by historical fit and projection. Interactions
    // can only use names already present in this target's equation.
    pub(super) fn macro_index(&self, name: &str) -> Option<usize> {
        self.drivers.iter().position(|d| d.name == name)
    }

    pub(super) fn needs_macro(&self, target: &Target) -> bool {
        target
            .dynamics
            .as_ref()
            .is_some_and(|d| d.names.iter().any(|n| self.macro_index(n).is_some()))
    }

    pub(super) fn needs_var(&self) -> bool {
        !self.scenarios.is_empty()
            || (self.models.iter().any(|m| supports_scenario(m))
                && self.targets.iter().any(|t| self.needs_macro(t)))
    }
}

/// Reproducible fit evidence shared across forecast horizons and scenarios.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastFit {
    /// Name of the modeled series.
    pub target: String,
    /// Estimator producing the terms.
    pub model: String,
    /// Focal name for individual fits, absent for a panel sample.
    pub issuer: Option<String>,
    /// Number of retained estimation records.
    pub observations: usize,
    /// Diagnostic messages from the fit.
    pub warnings: Vec<String>,
    /// Fitted equation, panel estimates or direct quantile evidence, tagged by kind.
    pub evidence: ForecastEvidence,
}

/// Estimator-specific evidence with a single authoritative coefficient vector.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ForecastEvidence {
    /// Frozen symmetric or signed-lag equation used for scenario and attribution reruns.
    Dynamic {
        /// Coefficients, lag selection, diagnostics and dated residuals.
        equation: crate::ArdlFit,
    },
    /// Sector pooling, issuer fixed effects or issuer random intercepts.
    Panel {
        /// Distinct retained issuers.
        issuer_count: usize,
        /// Distinct retained fiscal quarters.
        period_count: usize,
        /// Recovered static intercepts for retained issuers only.
        intercepts: std::collections::BTreeMap<String, f64>,
        /// REML variances and issuer shrinkage estimates for a mixed fit.
        random: Option<crate::RandomIntercepts>,
        /// Coefficient names in fitted order.
        terms: Vec<String>,
        /// Point estimates in term order.
        coefficients: Vec<f64>,
        /// Standard errors in term order, null for unresolved terms and empty if unavailable.
        std_errors: Vec<Option<f64>>,
    },
    /// One direct forecast horizon with predictors reconstructed at historical cutoffs.
    Direct {
        /// Forecast horizon in quarters.
        horizon: u32,
        /// Historical feature vintages, origins, exclusions and release positions.
        lineage: crate::DirectEvidence,
        /// Coefficient names in fitted order.
        terms: Vec<String>,
        /// Estimates in quantile-major order and then term order.
        coefficients: Vec<f64>,
        /// Bootstrap standard errors in coefficient order. Empty when unavailable.
        std_errors: Vec<f64>,
    },
}

/// Evidence shared by forecasts made at one decision.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DecisionResult {
    /// Original decision ID.
    pub id: String,
    /// Start quarter of the estimation window before lag losses.
    pub start: i32,
    /// Selected original quarterly release indices in stable series order.
    pub source_rows: Vec<usize>,
    /// Stable IDs of the latest visible snapshot. Historical versions used by
    /// direct fits are recorded separately in `evidence.lineage.release_ids`.
    pub source_ids: Vec<String>,
    /// IDs of the membership records active at this cutoff.
    pub membership_ids: Vec<String>,
    /// Conditional estimates for incomplete macro quarters.
    pub nowcast: Option<NowcastFit>,
    /// Baseline and restricted paths used for projection.
    pub paths: Vec<MacroPath>,
    /// Estimation evidence for successful models.
    pub fits: Vec<ForecastFit>,
    /// Empirical association between aligned macro and borrower innovations.
    pub dependence: Option<ResidualDependence>,
    /// Missing inputs or model failures that limited the forecast.
    pub warnings: Vec<String>,
}

/// One requested prediction, retaining unavailable cases and their causes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastRow {
    /// Frozen driver and outcome lags for a subsequent explanation with the saved fit.
    pub projection: Option<crate::ProjectionPath>,
    /// Canonical scoring and archive submission, including the schedule ID.
    pub point: ForecastPoint,
    /// Forecasted issuer.
    pub issuer: String,
    /// Forecast target name.
    pub target: String,
    /// Economic path name.
    pub scenario: String,
    /// Decision day since 1970-01-01.
    pub decision: i32,
    /// Target fiscal quarter.
    pub period: i32,
    /// Fiscal steps after the decision quarter.
    pub horizon: u32,
    /// Most recently reported target period visible to this decision.
    pub last_reported: Option<i32>,
    /// Compounded forecast in the underlying level units, if requested.
    pub level: Option<f64>,
    /// Forecast less latest management guidance, in target units.
    pub guidance_gap: Option<f64>,
    /// Forecast less the same model's base case, in target units.
    pub base_delta: Option<f64>,
    /// Source ID for external or seasonal estimates.
    pub source: Option<String>,
    /// Source publication day since 1970-01-01. It can precede issuance.
    pub source_available: Option<i32>,
    /// Draw diagnostics for simulated forecasts. Predictive levels live on the point.
    pub distribution: Option<PredictiveDistribution>,
    /// Weight and history evidence for a combination.
    pub combination: Option<CombinationFit>,
    /// Relative position in the frozen peer group.
    pub comparison: Option<PeerComparison>,
}

/// Replay results. Use each row’s point with the schedule and actuals for evaluation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastRun {
    /// Ordered decision snapshots.
    pub decisions: Vec<DecisionResult>,
    /// Forecasts in schedule and model order.
    pub rows: Vec<ForecastRow>,
    /// Expected cases, including those where every model failed.
    pub schedule: Vec<ForecastSchedule>,
    /// All target vintages for scoring and the specific historical releases
    /// named by forecast bases, even outside the scheduled target periods.
    pub actuals: Vec<ForecastActual>,
}

/// Replay borrower forecasts at one or more scheduled decisions.
///
/// # Arguments
///
/// * `spec` - Fiscal calendar, expected decisions, observed quarterly and monthly
///   vintages, external guidance and named estimators. Use days since 1970-01-01,
///   consecutive quarter ordinals and one consistent unit per series. The inclusive
///   information cutoff must precede the decision. Missing inputs or unsupported
///   fits retain the requested case with a diagnostic. Select `mixed` for sector
///   slopes with shrunken issuer intercepts and `nardl` for separate cumulative
///   increases and decreases of each driver. Both support conditional scenarios.
///   The simulation option applies to `dynamic` and `pooled` only.
///
/// # Errors
///
/// Rejects invalid schedules, ambiguous releases, inconsistent model definitions,
/// post-publication forecasts and excessive work or storage.
pub fn forecast(spec: &QuarterlyForecastSpec) -> Result<ForecastRun> {
    let calendar = crate::forecast::validation::validate(spec)?;
    crate::forecast::replay::run(spec, calendar)
}
