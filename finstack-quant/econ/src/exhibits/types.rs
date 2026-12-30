//! An [`ExhibitSpec`] selects an [`ExhibitData`] block and supplies display
//! units and panel keys. Typed fits and explicit series share the same
//! [`ExhibitFit`] layout. See [`crate::exhibit()`] for an example that keeps
//! a missing coordinate and its missing confidence limits aligned.

use crate::{
    ArimaFit, BvarFit, ConditionalVarFit, CorrelogramFit, CountFit, CounterfactualFit, DidFit,
    DynamicsFit, FeFit, GarchFit, HpFit, IvFit, KalmanFit, LinearFit, LinearStateFit, LogitFit,
    NetworkFit, PcaFit, ProjectionFit, QuantileFit, RegimeFit, RobustFit, SarimaFit, SeasonalFit,
    SeasonalRevision, ShockFit, SpectrumFit, StaticFactorFit, SwitchingFit, VarFit,
    VolatilityForecast,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Meaning of supplied endpoints, preserved without recomputation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ExhibitInterval {
    /// Frequentist limits for individual estimates at the stored coverage.
    Confidence,
    /// Posterior mass between the reported lower and upper quantiles.
    Credible,
    /// Prediction interval for a future observation.
    Prediction,
    /// Joint confidence limits over the original family of estimates.
    Simultaneous,
    /// Deterministic scenario envelope, without a probability level.
    Sensitivity,
}

/// Full-precision limits, with one pair per coordinate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExhibitBand {
    /// Interpretation shared by all nonmissing endpoint pairs along this path.
    pub kind: ExhibitInterval,
    /// Stored central coverage in (0,1). Absent exactly for sensitivity envelopes.
    pub level: Option<f64>,
    /// Lower limits. Both endpoints are absent when inference is unavailable.
    pub lower: Vec<Option<f64>>,
    /// Upper limits, no smaller than the corresponding lower limits.
    pub upper: Vec<Option<f64>>,
}

/// One measured path, uniquely identified by variable, shock and group.
///
/// A missing ordinate breaks a line and its interval. Endpoints may be
/// unavailable for a reported estimate. Renderers must preserve those gaps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExhibitSeries {
    /// Exact outcome or statistic label used for selection and grouping.
    pub variable: String,
    /// Unit of y and its limits, without implicit conversion.
    pub unit: String,
    /// Impulse or intervention label, absent when the path has no shock axis.
    pub shock: Option<String>,
    /// Cohort, regime or scenario key, absent on ungrouped paths.
    pub group: Option<String>,
    /// Nonempty, finite and strictly increasing coordinates in the common
    /// horizontal unit. Keep the coordinate even when its estimate is absent.
    pub x: Vec<f64>,
    /// Optional distinct category names, one per coordinate. Paths sharing
    /// a categorical axis must agree on both coordinates and labels.
    pub x_labels: Option<Vec<String>>,
    /// One finite estimate or explicit gap per coordinate. A gap requires
    /// both corresponding interval endpoints to be absent.
    pub y: Vec<Option<f64>>,
    /// Optional stored limits. Selection never changes coverage.
    pub band: Option<ExhibitBand>,
}

/// Annotation on a horizontal coordinate, rendered by the consuming application.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExhibitAnnotation {
    /// Position on the x axis, within the displayed range of each receiving panel.
    pub x: f64,
    /// Plain Unicode. Escape for each rendering destination.
    pub text: String,
    /// Apply only to panels containing this variable. Omit to annotate all panels.
    pub variable: Option<String>,
}

/// Choice of panel partition after label selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ExhibitGrouping {
    /// One panel per variable, the default.
    #[default]
    Variable,
    /// One panel per shock. Every selected path needs a shock label.
    Shock,
    /// One panel per group. Every selected path needs a group label.
    Group,
    /// A panel for each distinct variable, shock and group combination.
    Series,
    /// All selected paths in one common unit.
    Overlay,
}

/// Views of an identified structural impulse model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ExhibitShockView {
    /// Structural responses including any requested accumulation, starting at zero.
    Response,
    /// Forecast variance shares in fractions, starting at one.
    Fevd,
    /// Generalized impulse responses including the impact at horizon zero.
    GeneralizedResponse,
    /// Generalized shares before normalization. A row need not sum to one.
    GeneralizedFevd,
    /// Generalized shares normalized across shocks within each response and horizon.
    NormalizedFevd,
    /// Dated contributions, initial and deterministic terms and observed series.
    History,
}

/// Output coordinate blocks shared by VARs and solved structural dynamics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ExhibitDynamicView {
    /// Response deviations in original variable units, starting on impact.
    Response,
    /// Forecast error variance shares by response and shock, beginning at lead one.
    Fevd,
    /// Forecast levels in the original measurement units from lead one.
    Forecast,
}

/// Conditional information set for state estimates or observation forecasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ExhibitStateView {
    /// State means before seeing the observation on each date.
    Predicted,
    /// State means conditioned through each date.
    Filtered,
    /// Full-sample state means that may condition on later observations.
    Smoothed,
    /// Observation means beyond the sample, starting at lead one.
    Forecast,
}

/// Linear estimates and observation diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ExhibitLinearView {
    /// Estimates across terms with pointwise confidence limits.
    Coefficients,
    /// Raw residuals at retained original row positions.
    Residuals,
    /// Diagonal of the whitened projection at retained rows.
    Leverage,
    /// Cook's distance by retained row. A missing diagnostic rejects the view,
    /// while undefined distances within a stored diagnostic remain gaps.
    Cook,
}

/// Network quantities with sector or factor labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ExhibitNetworkView {
    /// Sector output price ratios relative to the benchmark.
    Prices,
    /// Gross sales in table units, ordered by industry label.
    Sales,
    /// Industry net profits in the table’s monetary unit.
    Profits,
    /// Industry input-cost shares, with supplier and factor columns.
    CostShares,
    /// Gross production by sector at benchmark prices.
    Quantities,
    /// Gross markup for each industry as a dimensionless ratio.
    Markups,
    /// Sector fractions of final household spending.
    HouseholdShares,
    /// Factor prices relative to benchmark wages.
    Wages,
    /// Payments in table units aggregated over industries, ordered by factor.
    FactorPayments,
    /// Factor supplies measured at benchmark wages.
    Endowments,
}

/// Typed model outputs or already labelled paths for additional estimators.
///
/// Supply one external tag. Every view copies stored values without
/// inference, coverage changes, percentage conversion or presentation rounding.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ExhibitData {
    /// Explicit paths from a labelled result table.
    Series(Vec<ExhibitSeries>),
    /// Analytical complex response and two-sided density on a nonnegative frequency grid.
    Transfer {
        /// Transfer result, including the response field of an AR or Burg spectrum.
        fit: Box<crate::TransferFit>,
        /// Output units per unit input for gain and both complex components.
        gain_unit: String,
        /// Squared output units per cycle per observation.
        density_unit: String,
    },
    /// Dimensionless analytical filter response with phase in radians.
    FilterResponse(Box<crate::FilterResponseFit>),
    /// Predictive median and central 80% interval from the selected Bayesian VAR draws.
    BayesianVar {
        /// Draw summaries by lead and variable, including future shocks.
        fit: Box<crate::BayesianVarFit>,
        /// One original measurement unit per forecast variable in model order.
        units: Vec<String>,
    },
    /// Predictive median and central 80% interval from a time-varying VAR.
    TvpVar {
        /// Posterior predictive summaries in lead-major order.
        fit: Box<crate::TvpVarFit>,
        /// One original measurement unit per forecast variable in model order.
        units: Vec<String>,
    },
    /// Effective sample sizes and scale reductions by named draw coordinate.
    DrawDiagnostics {
        /// Stored chain summaries, with gaps for unavailable estimates.
        fit: Box<crate::DrawSummary>,
        /// One unique label per draw coordinate, in the stored summary order.
        names: Vec<String>,
    },
    /// Predicted and filtered means and effective sample sizes by one-based sampling stage.
    Particle {
        /// Chronological or tempered filter output.
        fit: Box<crate::ParticleFit>,
        /// Level unit for the scalar estimates. Effective sample size is a count.
        unit: String,
    },
    /// Fitted probabilities in category order by zero-based observation.
    Choice(Box<crate::ChoiceFit>),
    /// Expected observed outcomes after censoring or truncation.
    Censored {
        /// Stored values in training row order.
        fit: Box<crate::CensoredFit>,
        /// Unit of expected outcomes on the observed measurement scale.
        unit: String,
    },
    /// Rolling coefficients with available pointwise HAC limits by window end.
    Rolling {
        /// Coefficients and stored limits aligned with the fitted window end periods.
        fit: Box<crate::RollingFit>,
        /// Coefficient units in term order, including any intercept.
        units: Vec<String>,
    },
    /// Filtered and smoothed factor scores by monthly ordinal.
    DynamicFactor(Box<crate::DynamicFactorFit>),
    /// Realized levels by solution date in a constrained transition.
    Transition {
        /// Structural path in solution order.
        fit: Box<crate::TransitionFit>,
        /// One level unit per structural variable in the solution’s variable order.
        units: Vec<String>,
    },
    /// Dated residuals from the selected distributed lag equation.
    Ardl {
        /// Stored quarterly estimation residuals.
        fit: Box<crate::ArdlFit>,
        /// Outcome measurement unit.
        unit: String,
    },
    /// Signed permanent-step multipliers from impact onward.
    ArdlBounds {
        /// Distributed lag results including asymmetric driver branches.
        fit: Box<crate::ArdlBoundsFit>,
        /// Response units per driver step in expanded driver order.
        units: Vec<String>,
    },
    /// Conditional mean by fiscal quarter.
    ArdlPrediction {
        /// Frozen-equation mean forecasts.
        fit: Box<crate::ArdlPrediction>,
        /// Target series name.
        variable: String,
        /// Target measurement unit.
        unit: String,
    },
    /// Simulated median and central 80% prediction limits by fiscal quarter.
    ArdlSimulation {
        /// Stored summaries, with gaps for failed replications.
        fit: Box<crate::ArdlSimulation>,
        /// Target series name.
        variable: String,
        /// Target measurement unit.
        unit: String,
    },
    /// Actual outcomes, VaR and available ES at scheduled target dates.
    RiskReplay {
        /// Signed tail forecasts including missing or failed submissions.
        fit: Box<crate::RiskReplay>,
        /// Decimal return or profit and loss unit shared by all paths.
        unit: String,
    },
    /// Policy instrument shifts by decision date including subsequent reoptimizations.
    PolicyShifts(Box<CounterfactualFit>),
    /// Output changes and their sources in base-period sector order.
    Decomposition {
        /// Matched additive or multiplicative decomposition.
        fit: Box<crate::DecompositionFit>,
        /// Output table unit for additive changes. Ratios use dimensionless units.
        unit: String,
    },
    /// Responses and decompositions from a structural shock analysis.
    Shocks {
        /// Stored result with variable and shock axes in model order.
        fit: Box<ShockFit>,
        /// One original measurement unit per response.
        units: Vec<String>,
        /// Result block to expose.
        view: ExhibitShockView,
    },
    /// Solved structural-model impulse, forecast or variance table.
    Dynamics {
        /// Structural result with named innovations.
        fit: Box<DynamicsFit>,
        /// One unit per structural variable in solution order. Variance
        /// shares use fractions regardless of the variable units.
        units: Vec<String>,
        /// Result block to expose.
        view: ExhibitDynamicView,
    },
    /// Reduced-form VAR impulse, forecast or variance table.
    Var {
        /// Recursive VAR results.
        fit: Box<VarFit>,
        /// One unit per response in fitted VAR series order. Variance
        /// shares use fractions regardless of the response units.
        units: Vec<String>,
        /// Result block to expose.
        view: ExhibitDynamicView,
    },
    /// Posterior predictive medians with central 80% prediction limits.
    Bvar {
        /// Stored horizons and pointwise predictive percentiles.
        fit: Box<BvarFit>,
        /// One original measurement unit per forecast variable in model order.
        units: Vec<String>,
    },
    /// Quarterly driver means grouped by scenario.
    ConditionalVar {
        /// Unrestricted and conditioned scenario paths.
        fit: Box<ConditionalVarFit>,
        /// Driver units in the order common to all scenarios.
        units: Vec<String>,
    },
    /// Coefficient paths across quantiles with any stored bootstrap limits.
    Quantile {
        /// Fitted conditional quantiles.
        fit: Box<QuantileFit>,
        /// One coefficient unit per term, including any intercept.
        units: Vec<String>,
    },
    /// Instrumental variable estimates and diagnostics.
    Iv {
        /// Instrumental variables fit with the retained second-stage equation.
        fit: Box<IvFit>,
        /// Requested coefficient or observation view. Diagnostics missing from
        /// the fit cause a validation error.
        view: ExhibitLinearView,
        /// Response unit for residuals or common coefficient unit for estimates.
        unit: String,
    },
    /// Within-estimator results on retained panel rows.
    FixedEffects {
        /// Fitted panel with absorbed effects.
        fit: Box<FeFit>,
        /// Requested coefficient or observation view. Diagnostics missing from
        /// the fit cause a validation error.
        view: ExhibitLinearView,
        /// Response unit for residuals or common coefficient unit for estimates.
        unit: String,
    },
    /// Fitted probabilities of outcome one, in training order.
    Logit(Box<LogitFit>),
    /// Fitted expected counts, including any exposure.
    Count(Box<CountFit>),
    /// Fitted outcomes, residuals and final observation weights.
    Robust {
        /// Fitted robust regression.
        fit: Box<RobustFit>,
        /// Original outcome unit.
        unit: String,
    },
    /// Dated trend and cycle grouped by component.
    Hp {
        /// Historical HP or boosted HP decomposition.
        fit: Box<HpFit>,
        /// Original series label.
        variable: String,
        /// Units shared by trend and cycle.
        unit: String,
    },
    /// Reconstructed seasonal components by observation index.
    Seasonal {
        /// Adjustment result with available components.
        fit: Box<SeasonalFit>,
        /// Unit for levels and additive effects. Multipliers use ratios.
        unit: String,
    },
    /// Conditional variances and standardized residuals in sample.
    Garch {
        /// GARCH-family fit including initialization.
        fit: Box<GarchFit>,
        /// Squared return unit, without annualization.
        variance_unit: String,
    },
    /// Expected variance and volatility at each future lead.
    VolatilityForecast {
        /// Forecast conditional on fitted coefficients.
        fit: Box<VolatilityForecast>,
        /// One-period return unit.
        unit: String,
        /// Corresponding squared return unit.
        variance_unit: String,
    },
    /// State paths or observation forecasts for a fixed Gaussian system.
    Kalman {
        /// Stored conditional means by date.
        fit: Box<KalmanFit>,
        /// Names in state order, or observation order for forecasts.
        names: Vec<String>,
        /// One unit per name, in state order for estimates or measurement order for forecasts.
        units: Vec<String>,
        /// Conditional means to expose.
        view: ExhibitStateView,
    },
    /// State paths or observation forecasts for a fitted linear system.
    LinearState {
        /// Fitted state space output including initialization.
        fit: Box<LinearStateFit>,
        /// Names in state order, or observation order for forecasts.
        names: Vec<String>,
        /// One unit per name, in state order for estimates or measurement order for forecasts.
        units: Vec<String>,
        /// Conditional means to expose.
        view: ExhibitStateView,
    },
    /// Predicted, filtered and smoothed probabilities by modeled row and regime.
    Regime(Box<RegimeFit>),
    /// Predicted, filtered and smoothed state probabilities by model date.
    Switching(Box<SwitchingFit>),
    /// Explained fractions of total variance by retained principal component.
    Pca(Box<PcaFit>),
    /// Training reconstructions and residuals grouped by component.
    StaticFactor {
        /// Original-unit results by row and series.
        fit: Box<StaticFactorFit>,
        /// One original unit per observed series in fitted column order,
        /// shared by its reconstruction and residual path.
        units: Vec<String>,
    },
    /// Seasonal ARIMA point forecasts at leads starting with one.
    Sarima {
        /// Fitted seasonal model. Coverage is not stored in this result.
        fit: Box<SarimaFit>,
        /// Original observation name.
        variable: String,
        /// Unit of the reported point forecasts.
        unit: String,
    },
    /// Event-time effects with actual stored confidence limits.
    Did {
        /// Difference-in-differences result.
        fit: Box<DidFit>,
        /// Outcome name.
        variable: String,
        /// Outcome unit.
        unit: String,
    },
    /// Local projection effects in increasing horizon order.
    Projection {
        /// Pooled or state-dependent results.
        fit: Box<ProjectionFit>,
        /// Outcome name.
        variable: String,
        /// Intervention label.
        shock: String,
        /// Outcome per unit of intervention.
        unit: String,
        /// Request joint limits. Defaults to stored pointwise limits.
        #[serde(default)]
        simultaneous: bool,
    },
    /// Linear coefficient or influence table.
    Linear {
        /// Fitted equation with term labels and original observation indices.
        fit: Box<LinearFit>,
        /// Coefficient series or observation-level diagnostic to extract.
        view: ExhibitLinearView,
        /// Response unit for residuals or common coefficient unit for estimates. Influence measures use dimensionless units.
        unit: String,
    },
    /// Autocorrelation, partial correlation and any stored cross-correlation.
    Correlogram(Box<CorrelogramFit>),
    /// Spectral power and available cross-series diagnostics.
    Spectrum {
        /// Fitted periodogram or averaged spectrum.
        fit: Box<SpectrumFit>,
        /// Unit for response power, for example squared percent per bin.
        power_unit: String,
        /// Input power unit on the same spectral scale as `power_unit`.
        /// Required for two series and omitted for a single series.
        other_power_unit: Option<String>,
        /// Unit shared by the real and imaginary cross-power components.
        /// Required for two series and omitted for a single series.
        cross_unit: Option<String>,
        /// Response unit divided by input unit. Required for two series
        /// and omitted for a single series. Phase remains in radians.
        gain_unit: Option<String>,
    },
    /// Seasonal endpoint differences and previous levels.
    Revision {
        /// Paired-vintage comparison in original units.
        fit: Box<SeasonalRevision>,
        /// Income, production or other measured variable.
        variable: String,
        /// Original level unit.
        unit: String,
    },
    /// Sector prices, flows or production input shares.
    Network {
        /// Network equilibrium with labelled sectors and factors.
        fit: Box<NetworkFit>,
        /// Monetary unit of the input table.
        unit: String,
        /// Result block to expose.
        view: ExhibitNetworkView,
    },
    /// Policy projection with any deterministic signed-response bounds.
    Policy {
        /// Stored dated policy scenario.
        fit: Box<CounterfactualFit>,
        /// One original unit per policy outcome in the order of `fit.outcomes`.
        units: Vec<String>,
    },
    /// Point forecasts at leads one through the requested horizon.
    Arima {
        /// ARIMA result in the original series unit.
        fit: Box<ArimaFit>,
        /// Series name.
        variable: String,
        /// Original unit of the forecast.
        unit: String,
    },
}

/// Select paths, group panels and set axis conventions for [`crate::exhibit()`].
///
/// Text must be nonblank and free of embedded NULs. Selection uses exact
/// label matches. Each supplied selector must contain distinct labels and
/// every label must match after all filters have been applied. Omitting
/// all selectors preserves source order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExhibitSpec {
    /// Plain figure title, never interpreted as markup.
    pub title: String,
    /// Source and vintage or a reproducible study identifier.
    pub source: String,
    /// Horizontal quantity, for example horizon or event time.
    pub x_label: String,
    /// Common horizontal unit, such as calendar quarters or cycles per sample.
    pub x_unit: String,
    /// Full-precision result coordinates or typed fit.
    pub data: ExhibitData,
    /// Distinct variable labels in requested display order, omitted for source order.
    /// An explicit selector must be nonempty. Every requested label must
    /// occur in the intersection of the variable, shock and group selections.
    pub variables: Option<Vec<String>>,
    /// Shock labels in requested order. An explicit list excludes paths
    /// with no shock. Omit to include named and unlabelled paths.
    pub shocks: Option<Vec<String>>,
    /// Group labels in requested order. An explicit list excludes paths
    /// with no group. Omit to include grouped and ungrouped paths.
    pub groups: Option<Vec<String>>,
    /// Partition after selection. Omission groups paths by variable.
    #[serde(default)]
    pub panels: ExhibitGrouping,
    /// Share the union of horizontal ranges across compatible category axes, default false.
    #[serde(default)]
    pub shared_x: bool,
    /// Share one vertical range across all panels, default false. Requires identical units.
    #[serde(default)]
    pub shared_y: bool,
    /// Optional coverage probability strictly between zero and one. Every selected
    /// band must already have exactly this level. Omit to preserve mixed coverage.
    pub level: Option<f64>,
    /// Text anchors in display order, empty by default. A variable-specific
    /// annotation follows that variable into each selected panel. An
    /// unscoped annotation must fall inside every displayed horizontal range.
    #[serde(default)]
    pub annotations: Vec<ExhibitAnnotation>,
}

/// A homogeneous vertical scale containing one or more labelled series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExhibitPanel {
    /// Panel key in requested display order.
    pub label: String,
    /// Unit shared by all displayed estimates and bounds in the panel.
    pub unit: String,
    /// Displayed horizontal minimum and maximum, using the union for a shared axis.
    pub x_range: [f64; 2],
    /// Displayed extent including all nonmissing bounds and any shared vertical range.
    pub y_range: [f64; 2],
    /// Ordered full-precision paths including their original grouping keys.
    pub series: Vec<ExhibitSeries>,
    /// Selected annotation anchors in caller order.
    pub annotations: Vec<ExhibitAnnotation>,
}

/// Renderer-neutral labelled coordinates with no executable markup or I/O.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExhibitFit {
    /// Plain title copied from the request.
    pub title: String,
    /// Origin and provenance copied from the request.
    pub source: String,
    /// Source model family or series for supplied coordinates.
    pub model: String,
    /// Actual selected result block, including any accumulation.
    pub view: String,
    /// Quantity named on the horizontal axis, copied from the request.
    pub x_label: String,
    /// Unit shared by every panel’s horizontal coordinates.
    pub x_unit: String,
    /// Whether the horizontal extent was shared.
    pub shared_x: bool,
    /// Whether the vertical extent was shared.
    pub shared_y: bool,
    /// Ordered panels. Applications escape all text for the destination format.
    pub panels: Vec<ExhibitPanel>,
}
