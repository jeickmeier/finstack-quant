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
    /// Pointwise frequentist confidence limits.
    Confidence,
    /// Posterior credible interval.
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
    /// Statistical meaning of these limits.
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
    /// Exact outcome or statistic name.
    pub variable: String,
    /// Unit of y and its limits, without implicit conversion.
    pub unit: String,
    /// Optional impulse or intervention label.
    pub shock: Option<String>,
    /// Optional cohort, regime or scenario.
    pub group: Option<String>,
    /// Strictly increasing horizontal coordinates in the exhibit's x unit.
    pub x: Vec<f64>,
    /// Optional category names aligned with x, for example industry labels.
    pub x_labels: Option<Vec<String>>,
    /// Original estimates aligned with x, preserving absent points.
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
    /// One panel per named shock.
    Shock,
    /// One panel per named group.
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
    /// Generalized responses starting at zero.
    GeneralizedResponse,
    /// Generalized shares before row normalization.
    GeneralizedFevd,
    /// Row-normalized generalized shares.
    NormalizedFevd,
    /// Dated contributions, initial and deterministic terms and observed series.
    History,
}

/// Output coordinate blocks shared by VARs and solved structural dynamics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ExhibitDynamicView {
    /// Impulse deviations, including impact.
    Response,
    /// Fractional variance shares.
    Fevd,
    /// Forecast levels, starting at one.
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
    /// State means given all observations.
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
    /// Cook's distance, preserving undefined values.
    Cook,
}

/// Network quantities with sector or factor labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ExhibitNetworkView {
    /// Relative prices in benchmark units.
    Prices,
    /// Gross sales by industry.
    Sales,
    /// Net profits in table units.
    Profits,
    /// Industry input-cost shares, with supplier and factor columns.
    CostShares,
    /// Gross production by sector at benchmark prices.
    Quantities,
    /// Gross industry markup ratios.
    Markups,
    /// Sector fractions of final household spending.
    HouseholdShares,
    /// Factor prices relative to benchmark wages.
    Wages,
    /// Factor payments aggregated across industries.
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
        /// Measurement units in model order.
        units: Vec<String>,
    },
    /// Predictive median and central 80% interval from a time-varying VAR.
    TvpVar {
        /// Posterior predictive summaries in lead-major order.
        fit: Box<crate::TvpVarFit>,
        /// Measurement units in model order.
        units: Vec<String>,
    },
    /// Effective sample sizes and scale reductions by named draw coordinate.
    DrawDiagnostics {
        /// Stored chain summaries, with gaps for unavailable estimates.
        fit: Box<crate::DrawSummary>,
        /// Unique labels in summary order.
        names: Vec<String>,
    },
    /// Predicted and filtered means and effective sample sizes by one-based sampling stage.
    Particle {
        /// Chronological or tempered filter output.
        fit: Box<crate::ParticleFit>,
        /// Observed scalar level unit.
        unit: String,
    },
    /// Fitted probabilities in category order by zero-based observation.
    Choice(Box<crate::ChoiceFit>),
    /// Expected observed outcomes after censoring or truncation.
    Censored {
        /// Stored values in training row order.
        fit: Box<crate::CensoredFit>,
        /// Observed outcome unit.
        unit: String,
    },
    /// Rolling coefficients with available pointwise HAC limits by window end.
    Rolling {
        /// Stored coefficients and confidence limits.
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
        /// Level units in variable order.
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
        /// Measurement units in variable order.
        units: Vec<String>,
        /// Result block to expose.
        view: ExhibitDynamicView,
    },
    /// Reduced-form VAR impulse, forecast or variance table.
    Var {
        /// Recursive VAR results.
        fit: Box<VarFit>,
        /// Measurement units in response order.
        units: Vec<String>,
        /// Result block to expose.
        view: ExhibitDynamicView,
    },
    /// Posterior predictive medians with central 80% prediction limits.
    Bvar {
        /// Stored horizons and pointwise predictive percentiles.
        fit: Box<BvarFit>,
        /// Measurement units in model order.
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
        /// Second stage fit.
        fit: Box<IvFit>,
        /// Selected diagnostic, subject to availability in the fit.
        view: ExhibitLinearView,
        /// Response or common coefficient unit.
        unit: String,
    },
    /// Within-estimator results on retained panel rows.
    FixedEffects {
        /// Fitted panel with absorbed effects.
        fit: Box<FeFit>,
        /// Selected diagnostic, subject to availability in the fit.
        view: ExhibitLinearView,
        /// Response or common coefficient unit.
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
        /// One measurement unit per supplied name.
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
        /// One measurement unit per supplied name.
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
        /// Measurement units in series order.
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
        /// Fitted linear model.
        fit: Box<LinearFit>,
        /// Selected diagnostic.
        view: ExhibitLinearView,
        /// Response or common coefficient unit. Influence measures use dimensionless units.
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
        /// Unit for input power, required for a two-series fit.
        other_power_unit: Option<String>,
        /// Unit of cross power, required for a two-series fit.
        cross_unit: Option<String>,
        /// Response unit divided by input unit, required for a two-series fit.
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
        /// Measurement units in outcome order.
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

/// Label-based selections and publication metadata for one figure.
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
    pub variables: Option<Vec<String>>,
    /// Distinct shock labels in requested display order, omitted for all shocks.
    pub shocks: Option<Vec<String>>,
    /// Distinct group labels in requested display order, omitted for all groups.
    pub groups: Option<Vec<String>>,
    /// Panel partition, default variable.
    #[serde(default)]
    pub panels: ExhibitGrouping,
    /// Share the union of x domains, default false.
    #[serde(default)]
    pub shared_x: bool,
    /// Share the union of y domains across like units, default false.
    #[serde(default)]
    pub shared_y: bool,
    /// Optional requested coverage. Every selected series must already have this level.
    pub level: Option<f64>,
    /// Optional text anchors. Variable-specific annotations follow their selected series.
    #[serde(default)]
    pub annotations: Vec<ExhibitAnnotation>,
}

/// A homogeneous vertical scale containing one or more labelled series.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExhibitPanel {
    /// Panel key in requested display order.
    pub label: String,
    /// Common unit of all ordinates.
    pub unit: String,
    /// Actual horizontal extent, equal endpoints for a single coordinate.
    pub x_range: [f64; 2],
    /// Extent of estimates and limits, equal endpoints for a constant panel.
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
    /// Horizontal quantity.
    pub x_label: String,
    /// Common horizontal unit.
    pub x_unit: String,
    /// Whether the horizontal extent was shared.
    pub shared_x: bool,
    /// Whether the vertical extent was shared.
    pub shared_y: bool,
    /// Ordered panels. Applications escape all text for the destination format.
    pub panels: Vec<ExhibitPanel>,
}
