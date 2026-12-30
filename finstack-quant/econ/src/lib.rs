#![forbid(unsafe_code)]
#![warn(clippy::float_cmp)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unreachable)]
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::indexing_slicing,
        clippy::float_cmp,
    )
)]
// Allow expect() in doc tests (they are test code)
#![doc(test(attr(allow(clippy::expect_used))))]

//! Econometric estimation for labelled cross sections, panels and time series,
//! with point-in-time forecasting and evaluation.
//!
//! # Reading a fit
//!
//! The public functions and their specification and result types are available
//! directly at the crate root. Native Rust, Python and WASM share the Rust
//! validation and arithmetic. Start with the function for the research question,
//! then follow its input and output types for the data layout and units.
//!
//! * Matrices are observation-major unless the estimator specifies other axes.
//!   Source row indices are zero-based and refer to the original input. Use the
//!   returned indices to join fitted values after lag trimming or row selection.
//! * Check support and warnings before interpreting an estimate. A successful
//!   fit can contain a point estimate without enough support for inference.
//!   Preserve absent values when exporting a table or drawing intervals.
//! * A reference period identifies the observation. Its release date determines
//!   when it enters a vintage. Keep the decision cutoff with every forecast so
//!   that later revisions cannot enter the original information set.
//!
//! # Estimate effects and check identification
//!
//! Start with [`linear()`] and [`predict()`] for a cross section or
//! [`fixed_effects()`] for within-panel variation. [`iv()`] takes excluded
//! instruments separately from controls. [`gmm()`] needs the complete instrument
//! matrix including exogenous controls. For weak instruments see
//! [`anderson_rubin()`]. For changes around adoption or a cutoff, compare
//! the support requirements of [`did()`] and [`rd()`].
//!
//! Inspect numerical rank with [`matrix_diagnostics()`]. Use
//! [`bounded_regression()`] for linear exposures subject to floors or caps.
//!
//! # Forecast from dated information
//!
//! 1. Select observations with [`releases_as_of()`]. When transforming a sample
//!    with [`prepare_sample()`], check [`PreparationFit::usable`] for each cell.
//!    A repair may use a later release than the row's own publication date.
//! 2. Estimate the current quarter with [`nowcast()`]. For incomplete monthly
//!    panels, compare [`vintage_bridge()`] with [`factor_nowcast()`] and
//!    attribute a release with [`grouped_news()`].
//! 3. Fit [`ardl()`] and project a driver path with [`predict_ardl()`].
//!    Use [`conditional_var()`] for a conditioned joint scenario,
//!    [`simulate_ardl()`] for predictive paths and [`combine_forecasts()`]
//!    to pool predictions.
//! 4. Score frozen predictions against released outcomes with
//!    [`evaluate_forecasts()`]. Use [`explain_forecast()`] to reconcile updates
//!    or misses and [`forecast_accuracy()`] for matched releases.
//!
//! # Study dynamics and policy
//!
//! Compare lag orders with [`select_lags()`], then fit [`var_analysis()`] or
//! [`vecm_system()`]. For alternatives to the recursive shocks in [`var()`],
//! see [`identify()`]. Trace responses with [`shocks()`] or [`svec()`] and
//! compare direct [`structural_projection()`] forecasts. [`linear_states()`]
//! separates forecasts from estimates conditional on later releases.
//! [`simulation_smoother()`] draws joint conditional paths.
//!
//! For a declared economic system, use [`ModelSpec::builder`] to name variables
//! and enter equations, then [`ModelSpec::build`] to validate the declarations.
//! [`steady_state()`] solves for equilibrium levels. [`solve_policy()`] studies
//! local dynamics and [`estimate_model()`] fits parameters to observations.
//! For sector accounts, [`balance()`] reconciles margins before input-output
//! analysis with [`leontief()`].
//!
//! # Evaluate signals and credit risk
//!
//! * [`forward_returns()`] prepares dated outcomes for [`signal_study()`] and
//!   [`fama_macbeth()`]. Use [`reversion_report()`] for a supplied spread or
//!   [`spread_study()`] to estimate hedge weights before evaluation.
//! * Test a statistic with [`metric_test()`] or evaluate a family on aligned
//!   observations with [`joint_metric_test()`]. [`risk_replay()`] scores
//!   one-period risk forecasts.
//! * For rating transitions see [`migration()`]. For time to exit, [`survival()`]
//!   describes the observed cohort. Fit [`competing_risks()`] and supply future
//!   covariates to [`predict_survival()`]. [`evaluate_survival()`] scores
//!   predictions once the horizon has elapsed and follow-up is available.
//!
//! # Publish and replay
//!
//! [`report()`] produces model summaries. Export coefficients with
//! [`ReportFit::to_table`] and forecasts with [`ReportFit::to_prediction_table`].
//! [`exhibit()`] organizes labelled data and stored intervals into panels for
//! a renderer. [`schema`] lists the JSON contracts and examples.
//!
//! Consult the estimator's references for the original method and its notes
//! for implementation choices such as initialization and finite-sample
//! corrections. To build a bibliography for a supported [`CitationMethod`],
//! call [`citations()`]. Supplying a [`CitationSource`] instead lets the
//! resolver account for options recorded in the fit. Check [`CitationFit::unknown`]
//! before publishing the result.
//!
//! [`study_archive()`] works with portable archive bytes. An empty read selection
//! inspects the directory. Omitting the selection replays every member.
//! File staging and JLD2 container operations require a native target.

mod accuracy;
mod adoption;
mod archive;
mod baskets;
mod bayesian;
mod bayesian_var;
mod bubbles;
mod calendar;
mod calibration;
mod causal;
mod checks;
mod choice;
mod citations;
mod coint;
mod cointegration;
mod comparisons;
mod components;
mod conditional_covariance;
mod conditional_variance;
mod correction;
mod correlation;
mod custom;
mod datasets;
mod diagnostic;
mod diagnostics;
mod distributed;
mod dynamic_panel;
mod equilibrium;
mod evaluation;
mod exhibits;
mod expectations;
mod factor_models;
mod factor_var;
mod factors;
mod filters;
mod fit;
mod forecast;
mod fractional;
mod frequency;
mod generalized_factors;
mod generators;
mod hierarchical;
mod identification;
mod instruments;
mod joint;
mod limited;
mod linear_states;
mod macro_econ;
mod markov;
mod migration;
mod mixed_frequency;
mod model_search;
mod moments;
mod numerics;
mod optimize;
mod panel;
mod panel_ardl;
mod panel_choice;
mod panel_errors;
mod panel_roots;
mod panel_var;
mod persistence;
mod posterior;
mod preparation;
mod projection;
mod projections;
mod reduced;
mod regimes;
mod regression;
mod regularization;
mod reporting;
mod resistant;
mod returns;
mod risk;
mod roots;
mod sandwich;
mod scale;
pub mod schema;
mod seasonal;
mod seasonal_arima;
mod selection;
mod separation;
mod series;
mod shocks;
mod signal_evaluation;
mod signals;
mod smooth;
mod stability;
mod static_panel;
mod structural;
mod structural_change;
mod survival;
mod svarma;
mod switching;
mod system_gmm;
mod systems;
mod tables;
mod tvp_var;
mod vintages;
mod volatility;

pub(crate) use checks::{
    MAX_WORK, check_finite, check_level, check_names, check_work, check_workspace,
    ensure_finite_computation, map_core_numeric, max_abs, normal_critical, with_intercept_name,
};

#[cfg(not(target_arch = "wasm32"))]
pub use archive::{PendingStudy, StudyContainer};
pub use archive::{
    StudyArchiveFit, StudyArchiveSpec, StudyDependency, StudyDescriptor, StudyDifference,
    StudyEntry, StudyFingerprint, StudyInput, StudyManifest, StudyMember, StudyMethod,
    StudyRecipes, StudyRecord, StudyResult, StudySource, study_archive,
};
pub use citations::{
    CitationAuthor, CitationEntry, CitationFit, CitationFormat, CitationMethod, CitationSource,
    CitationSpec, CriticalReference, citations,
};
pub use datasets::{
    DatasetData, DatasetEntry, DatasetFile, DatasetFit, DatasetFrequency, DatasetKey, DatasetSpec,
    DatasetVariable, dataset,
};
pub use exhibits::{
    ExhibitAnnotation, ExhibitBand, ExhibitData, ExhibitDynamicView, ExhibitFit, ExhibitGrouping,
    ExhibitInterval, ExhibitLinearView, ExhibitNetworkView, ExhibitPanel, ExhibitSeries,
    ExhibitShockView, ExhibitSpec, ExhibitStateView, exhibit,
};
pub use expectations::{ExpectationFit, ExpectationSpec, ForecastLaw, ForecastMoment, expectation};
pub use generators::{
    CrossOutcome, FactorDesign, GeneratorBatchFit, GeneratorBatchSpec, GeneratorDesign,
    GeneratorFit, GeneratorOutcome, GeneratorSource, GeneratorSpec, TimeCycle, TimeDesign,
    TimePair, TimeTransition, TimeWeights, VariancePath, VectorDesign, VectorInnovation, VectorLaw,
    generate_batch, generate_sample,
};
pub use numerics::{
    BoundOptimizer, BoundedRegressionFit, BoundedRegressionSpec, CholeskyPolicy, InversePolicy,
    MatrixDiagnosticsFit, MatrixDiagnosticsSpec, bounded_regression, matrix_diagnostics,
};
pub use preparation::{
    PreparationColumn, PreparationFit, PreparationGroup, PreparationMissing, PreparationRepair,
    PreparationRow, PreparationSpec, PreparationSummary, PreparationValues, PreparedComponents,
    PreparedVariable, RestorationFit, RestorationPath, RestorationSpec, RestoredPath,
    prepare_sample, prepared_table, restore_sample,
};
pub use reporting::{
    ReportBand, ReportFit, ReportModel, ReportOptions, ReportSpec, ReportedCoefficient,
    ReportedPrediction, report,
};

pub use bayesian_var::{
    BayesianVarCalibration, BayesianVarDraw, BayesianVarFit, BayesianVarMoments, BayesianVarPrior,
    BayesianVarSampler, BayesianVarSpec, BayesianVarStructural, BayesianVarSummary, MinnesotaPrior,
    bayesian_var,
};
pub use components::{
    ComponentData, ComponentMatrix, ComponentModel, ComponentParameter, ComponentTarget,
    ComponentsFit, ComponentsSpec, components,
};
pub use conditional_covariance::{
    BekkFit, BekkModel, BekkParameters, BekkSpec, GarchMidasFit, GarchMidasParameters,
    GarchMidasSpec, VarianceDriver, bekk, garch_midas,
};
pub use conditional_variance::{
    ConditionalVarianceFit, ConditionalVarianceSpec, VarianceEstimation, VarianceInference,
    VarianceLaw, VarianceModel, conditional_variance,
};
pub use factor_models::{
    FactorBlock, FactorForecast, FactorMethod, FactorPrediction, FactorRank, FactorResampling,
    FactorSystemFit, FactorSystemSpec, StaticFactorFit, StaticFactorSpec, factor_system,
    static_factors,
};
pub use factor_var::{
    FactorBlockTest, FactorGrowthFit, FactorGrowthSpec, FactorMeasurement, FactorPanelData,
    FactorQuantileSolver, FactorSmoothingKernel, FactorVarFit, FactorVarMethod, FactorVarPath,
    FactorVarSpec, LoadingSubspaceTest, QuantileFactorRank, QuantileFactorSlice,
    QuantileFactorsFit, QuantileFactorsSpec, factor_var, quantile_factors,
};
pub use fractional::{
    ArfimaFit, ArfimaFixed, ArfimaMethod, ArfimaSpec, MemoryMethod, MemoryTestFit, MemoryTestSpec,
    arfima, memory_test,
};
pub use generalized_factors::{
    DynamicRankFit, DynamicRankSpec, GeneralizedFactorsFit, GeneralizedFactorsSpec,
    GeneralizedSpectrum, SingularBlockVar, generalized_factors,
};
pub use linear_states::{
    LinearStateFit, LinearStateSpec, RiccatiFit, RiccatiSpec, StateInitialization, linear_states,
    riccati,
};
pub use markov::{
    SwitchingFit, SwitchingForecast, SwitchingParameters, SwitchingPrediction, SwitchingSpec,
    markov_switching,
};
pub use mixed_frequency::{
    MixedNowcast, MixedTarget, MixedVarDraw, MixedVarFit, MixedVarParameters, MixedVarSpec,
    mixed_var,
};
pub use posterior::{
    DrawSummary, SamplingChain, SamplingSpec, SimulationSmootherFit, SimulationSmootherSpec,
    StochasticVolatilityFit, StochasticVolatilitySpec, VolatilityPrior, simulation_smoother,
    stochastic_volatility,
};
pub use regimes::{
    RegimeForecast, RegimeForecastSpec, SmoothTransitionFit, SmoothTransitionSpec, ThresholdCell,
    ThresholdTestFit, ThresholdTestSpec, TransitionFamily, TransitionTest, smooth_transition,
    threshold_test,
};
pub use seasonal::{
    SeasonalCalendar, SeasonalChoice, SeasonalComponents, SeasonalDetection, SeasonalFit,
    SeasonalIntervention, SeasonalKind, SeasonalMethod, SeasonalReconstructionSpec,
    SeasonalRevision, SeasonalScale, SeasonalSpec, SeasonalTransform, X11Diagnostics, X11Spec,
    seasonal_adjustment, seasonal_reconstruction,
};
pub use seasonal_arima::{
    SarimaCandidate, SarimaCriterion, SarimaDifferencing, SarimaFit, SarimaFixed, SarimaMethod,
    SarimaOrder, SarimaSearch, SarimaSpec, SarimaTerm, sarima,
};
pub use tvp_var::{
    TvpDrift, TvpResponse, TvpStability, TvpVarDraw, TvpVarFit, TvpVarSpec, TvpVolatility, tvp_var,
};
pub use vintages::{
    GroupedNewsFit, GroupedNewsSpec, NewsGroup, PairwiseBridge, VintageBridgeFit,
    VintageBridgeSpec, grouped_news, vintage_bridge,
};

pub use accuracy::{
    AccuracyFit, AccuracyGroup, AccuracyMetrics, AccuracySpec, ClarkWest, forecast_accuracy,
};
pub use adoption::{
    AdoptionCell, AdoptionEvent, AdoptionFit, AdoptionMethod, AdoptionSpec, BaconFit, BaconPair,
    BaconSpec, BaconWeight, CleanProjection, ExposureRule, TrendBounds, adoption, bacon,
};
pub use bubbles::{
    BubbleCalibration, BubbleEndpoint, BubbleEpisode, BubbleFit, BubbleSpec, SimulatedTail,
    VarianceHorizon, VarianceTestsFit, VarianceTestsSpec, VarianceWild, WrightRatio, WrightScore,
    bubble_scan, variance_tests,
};
pub use calendar::{CalendarFit, CalendarSpec, ShiftLoss, calendar_sample};
pub use choice::{ChoiceDiagnostic, ChoiceEffects, ChoiceFit, ChoiceModel, ChoiceSpec, choice};
pub use coint::{
    CointBootstrap, CointBreak, CointData, CointDiagnostic, CointEstimator, CointShift,
    CointegratingFit, CointegratingSpec, PanelCointFit, PanelCointMethod, PanelCointSpec,
    ResidualCointFit, ResidualCointSpec, cointegrating_regression, panel_cointegration,
    residual_cointegration,
};
pub use comparisons::{
    ComparisonFit, ComparisonLaw, ComparisonMethod, ComparisonSpec, MedianTies, compare_groups,
};
pub use custom::{
    CovarianceInput, CovarianceOutput, CustomCovarianceFit, CustomCovarianceSpec, custom_covariance,
};
pub use diagnostics::{
    DiagnosticFit, DiagnosticLaw, DiagnosticSpec, DiagnosticTest, GoodnessDistribution,
    GoodnessFit, GoodnessSpec, GoodnessTest, NormalityFit, NormalitySpec, NormalityTest,
    goodness_of_fit, normality, regression_diagnostic,
};
pub use distributed::{
    ArdlBoundTest, ArdlBoundsFit, ArdlBoundsSpec, ArdlCandidate, ArdlCase, ArdlCriterion,
    ArdlDecision, ArdlReference, ArdlSymmetry, DistributedOrder, MidasDriver, MidasFit,
    MidasLagFit, MidasPeriod, MidasRelease, MidasSpec, MidasWeight, ardl_bounds, midas,
};
pub use equilibrium::{
    JohansenCase, SvecFit, SvecMethod, SvecSpec, SvecZero, VecmGrangerTest, VecmRank, VecmRankTest,
    VecmRestrictionTest, VecmSystemFit, VecmSystemSpec, svec, vecm_system,
};
pub use filters::{
    BaxterKingFit, BaxterKingSpec, BeveridgeNelsonFit, BeveridgeNelsonSpec, BoostedHpFit,
    BoostedHpSpec, CorrelatedComponentsFit, CorrelatedComponentsSpec, HamiltonFit, HamiltonSpec,
    HpStopping, baxter_king, beveridge_nelson, boosted_hp, correlated_components, hamilton,
};
pub use frequency::{
    ArSpectrumFit, ArSpectrumSpec, BurgSpectrumFit, BurgSpectrumSpec, FilterResponseFit,
    FilterResponseSpec, FourierFilterFit, FourierFilterSpec, LongRunDivisor, LongRunFit,
    LongRunSpec, PeriodogramTestFit, PeriodogramTestSpec, ResponseFilter, TransferFit,
    TransferSpec, ar_spectrum, burg_spectrum, filter_response, fourier_filter, long_run_covariance,
    periodogram_test, transfer,
};
pub use identification::{
    IdentificationFit, IdentificationMethod, IdentificationSpec, ProxyDiagnostics, ShockDraw,
    ShockRestriction, ShockSummaryFit, ShockSummarySpec, identify, summarize_shocks,
};
pub use instruments::{
    AndersonRubinComponent, AndersonRubinSetFit, AndersonRubinSetSpec, IvRelevance, KClassFit,
    KClassMethod, KClassSpec, SarganTest, anderson_rubin_set, k_class,
};
pub use limited::{
    CensoredEffect, CensoredFit, CensoredModel, CensoredSpec, CountFit, CountModel, CountSpec,
    DispersionTest, HeckmanFit, HeckmanMethod, HeckmanSpec, censored, count_regression, heckman,
};
pub use model_search::{
    AdaptivePenalty, ModelSearchFit, ModelSearchSpec, PenaltyPathFit, PenaltyPathSpec,
    SearchCriterion, SearchMethod, SearchStep, model_search, penalty_path,
};
pub use moments::{
    AutocovarianceFit, AutocovarianceSpec, MomentFit, MomentSpec, MomentTest, MomentWeighting,
    ParameterBound, SmmSpec, WeightUpdate, autocovariances, nonlinear_gmm, smm,
};
pub use panel_ardl::{
    PanelArdlFit, PanelArdlHausman, PanelArdlMethod, PanelArdlRow, PanelArdlSpec, PanelArdlTrend,
    PanelArdlUnit, panel_ardl,
};
pub use panel_choice::{
    AttentionEnvironment, AttentionFit, AttentionLogitFit, AttentionLogitSpec, AttentionPolicy,
    AttentionSpec, PanelChoiceFit, PanelChoiceModel, PanelChoiceSpec, PanelLink, attention,
    attention_logit, panel_choice,
};
pub use panel_errors::{
    PanelAr, PanelCovariance, PanelErrorsFit, PanelErrorsSpec, PanelIvFit, PanelIvMethod,
    PanelIvSpec, panel_errors, panel_iv,
};
pub use panel_roots::{
    PanelRootCalibration, PanelRootFit, PanelRootMethod, PanelRootNull, PanelRootReference,
    PanelRootSpec, PanelRootTail, panel_roots,
};
pub use panel_var::{
    PanelCausalityFit, PanelCausalitySpec, PanelVarCriterion, PanelVarData, PanelVarFit,
    PanelVarModel, PanelVarScore, PanelVarSpec, PanelVarTransform, PanelVarWald, QuantileVarFit,
    QuantileVarPath, QuantileVarSpec, panel_causality, panel_var, quantile_var,
};
pub use projections::{
    ProjectionEstimate, ProjectionImpulse, ProjectionInference, ProjectionMethod,
    ProjectionStudyFit, ProjectionStudySpec, StructuralProjectionFit, StructuralProjectionSpec,
    projections, structural_projection,
};
pub use reduced::{
    VarAnalysisFit, VarAnalysisSpec, VarBootstrap, VarBootstrapSpec, VarConditionalPath,
    VarConditions, VarDiagnostic, VarRestriction, var_analysis,
};
pub use resistant::{
    QuantileInference, QuantileInferenceFit, QuantileInferenceSpec, QuantileSolver, ResistantFit,
    ResistantMethod, ResistantSpec, quantile_inference, resistant,
};
pub use roots::{
    RootFit, RootLagSearch, RootMethod, RootNull, RootShift, RootSpec, RootStatistic, RootTail,
    unit_root,
};
pub use sandwich::{Conley, DistanceMetric, SandwichFit, SandwichSpec, sandwich};
pub use separation::{
    SeparationCovariance, SeparationFit, SeparationMethod, SeparationSpec, SeparationStart,
    ShockPair, ShockStatistic, ShockTestsFit, ShockTestsSpec, VariancePair, VarianceShiftFit,
    VarianceShiftMethod, VarianceShiftSpec, separate, shock_tests, variance_shifts,
};
pub use shocks::{
    ShockAccounting, ShockEvent, ShockFit, ShockFrequency, ShockHistory, ShockInference,
    ShockIntervals, ShockResampling, ShockScale, ShockSource, ShockSpec, shocks,
};
pub use smooth::{
    BinscatterFit, BinscatterSpec, CutoffKernel, DensityBandwidth, DensityFit, DensityJumpFit,
    DensityJumpSpec, DensityKernel, DensitySpec, DiscontinuityFit, DiscontinuitySpec, LocalMethod,
    LocalSmoothFit, LocalSmoothSpec, SplineFit, SplinePenalty, SplineSpec, binscatter, density,
    density_jump, discontinuity, local_smooth, spline,
};
pub use stability::{
    BreakDateSet, BreakPartition, StabilityFit, StabilityScan, StabilitySpec, StabilityTest,
    stability,
};
pub use static_panel::{
    CategoricalAbsorption, PanelDiagnostic, PanelTestFit, PanelTestSpec, StaticPanelData,
    StaticPanelFit, StaticPanelMethod, StaticPanelSpec, SwamyArora, panel_test, static_panel,
};
pub use svarma::{
    FundamentalnessFit, FundamentalnessSpec, InformationTest, SvarmaClass, SvarmaFit, SvarmaMethod,
    SvarmaRegime, SvarmaSpec, fundamentalness, svarma,
};
pub use system_gmm::{PanelInstrument, SystemGmmFit, SystemGmmSpec, system_gmm};
pub use systems::{
    SystemEquation, SystemFit, SystemMethod, SystemRestriction, SystemSpec, systems,
};

pub use baskets::{
    BasketExposure, BasketFit, BasketSpec, BasketTurnover, ClusterFit, MixedVineFit, OuBands,
    PartialFit, SparseFit, SparseSearch, SparseSpec, VineEdge, VineFamily, VineFit, VineSelection,
    VineSpec, band_positions, basket_spread, constrained_basket, kernel_residuals,
    least_predictable_basket, mixed_vine, ou_passage, ou_thresholds, pair_clusters, pair_distances,
    partial_cointegration, rolling_spread_scores, sparse_basket, spread_scores, vine_scores,
};
pub use bayesian::{BvarDraw, BvarFit, BvarSpec, bvar};
pub use calibration::{
    CalibrationFeed, CalibrationVintage, ComparisonSample, ConfidenceGroup, EncompassingFit,
    EncompassingGroup, EncompassingSpec, EncompassingTest, ModelConfidenceSetFit,
    ModelConfidenceSetSpec, RangeTest, RecalibrateFit, RecalibrateSpec, encompassing,
    model_confidence_set, recalibrate,
};
pub use causal::did::{DidCell, DidEstimate, DidEvent, DidFit, DidSpec, did};
pub use causal::gmm::{GmmFit, GmmSpec, GmmWeighting, gmm};
pub use causal::iv::{InstrumentTest, IvFit, IvSpec, TestLaw, anderson_rubin, iv};
pub use causal::rd::{RdFit, RdSpec, rd};
pub use cointegration::{
    EngleGrangerSpec, EngleGrangerTest, JohansenRank, JohansenSpec, JohansenTest, engle_granger,
    johansen,
};
pub use correction::{EcmFit, EcmSpec, VecmFit, VecmSpec, ecm, vecm};
pub use correlation::{DccEvaluationSpec, DccFit, DccForecast, DccLoss, DccScores, DccSpec, dcc};
pub use diagnostic::{
    ReversionReport, ReversionSpec, SpreadStudy, SpreadStudySpec, StationarityEvidence,
    reversion_report, spread_study,
};
pub use dynamic_panel::{DynamicPanelFit, DynamicPanelSpec, SerialMomentTest, dynamic_panel};
pub use evaluation::cohorts::{ForecastBlockComparison, ForecastCohort};
pub use evaluation::events::{
    EventDecision, EventEvaluation, EventEvaluationSpec, EventMetrics, EventObservation,
    ReviewMetrics, evaluate_events,
};
pub use evaluation::{
    ForecastActual, ForecastAdjustment, ForecastBootstrap, ForecastCalibration, ForecastComparison,
    ForecastCounts, ForecastEvaluation, ForecastEvaluationSpec, ForecastExclusion,
    ForecastIntervalScore, ForecastLoss, ForecastMatch, ForecastPoint, ForecastQuantileScore,
    ForecastSchedule, ForecastScore, ForecastSummary, ReleasePolicy, evaluate_forecasts,
};
pub use factors::{
    DynamicFactorFit, DynamicFactorSpec, FactorAggregation, FactorNowcastFit, FactorNowcastSpec,
    FactorRelease, FactorSeries, NewsFit, NewsSpec, ReleaseContribution, dynamic_factor,
    factor_nowcast, news,
};
pub use fit::{
    ArchLmSpec, ArchLmTest, DistributionFamily, DistributionFit, DistributionSpec, arch_lm,
    distribution_fit,
};
pub use forecast::ardl::{
    ArdlFit, ArdlOrder, ArdlPrediction, ArdlPredictionSpec, ArdlScore, ArdlSpec, ardl, predict_ardl,
};
pub use forecast::attribution::{
    ExplanationSpec, ForecastComponent, ForecastContribution, ForecastErrorBreakdown,
    ForecastExplanation, ForecastOutcome, ForecastUpdate, ForecastUpdateBreakdown,
    FrozenProjection, ProjectionPath, UpdatePaths, UpdatedComponent, explain_forecast,
};
pub use forecast::combination::{
    Combination, CombinationFit, CombinationHistory, CombinationMethod, CombinationResult,
    CombinationSpec, combine_forecasts,
};
pub use forecast::nowcast::{
    Aggregation, BridgeEquation, BridgeEstimate, BridgeRule, BridgeUpdate, FiscalPeriod,
    MonthlyRelease, NowcastAttempt, NowcastFactors, NowcastFit, NowcastSpec, NowcastStatus,
    Release, ReleaseRow, ReleasesAsOfSpec, nowcast, releases_as_of,
};
pub use forecast::scenarios::{
    ConditionalVarFit, ConditionalVarSpec, DriverSpliceSpec, InitialMoments, MacroPath,
    Restriction, RestrictionResult, Scenario, conditional_var, splice_drivers,
};
pub use forecast::simulation::{
    ArdlSimulation, ArdlSimulationSpec, ArdlSimulationStep, PredictiveDistribution,
    ResidualDependence, SimulationSpec, simulate_ardl,
};
pub use hierarchical::{
    IssuerEffect, MixedAlternative, MixedEffectsFit, MixedEffectsSpec, MixedObservation,
    PredictMixedFit, PredictMixedSpec, RandomIntercepts, mixed_effects, predict_mixed,
};
pub use joint::{
    Alternative, JointMetric, JointMetricSpec, JointMetricTest, MetricValues, PValueAdjustment,
    adjust_p_values, joint_metric_test,
};
pub use macro_econ::accounts::{FinalUse, IoSector, RegionalTable};
pub use macro_econ::balance::{
    BalanceAccounts, BalanceFit, BalanceMethod, BalanceSpec, DecompositionFit, DecompositionSpec,
    DemandBreakdown, OutputDecomposition, OutputFactor, balance, decompose,
};
pub use macro_econ::bellman::{BellmanFit, BellmanMethod, BellmanSpec, bellman};
pub use macro_econ::equilibrium::{
    NetworkAdjustment, NetworkFactors, NetworkFit, NetworkIteration, NetworkSolver, NetworkSpec,
    network_equilibrium,
};
pub use macro_econ::footprint::{
    FootprintChange, FootprintFactor, FootprintFit, FootprintPeriod, FootprintSpec, Satellite,
    SatelliteFit, footprint,
};
pub use macro_econ::incidence::{IncidenceCurve, IncidenceFit, IncidenceSpec, incidence};
pub use macro_econ::input_output::{
    Extraction, ExtractionLoss, ExtractionMode, IoFit, IoMetadata, IoMultipliers, IoNetwork,
    IoSpec, Linkage, leontief,
};
pub use macro_econ::io_reader::{
    IoFormat, IoInspection, IoReadFit, IoReadSpec, IoReplacement, IoSheet, inspect_io, read_io,
};
pub use macro_econ::providers::{
    IoCatalogueFit, IoCatalogueSpec, IoFile, IoLayout, IoManifest, IoProvider, IoRelease,
    io_catalogue,
};
pub use macro_econ::regional::{
    RegionExtraction, RegionalBlock, RegionalFit, RegionalSpec, regional,
};
pub use macro_econ::sparse_io::{SparseIoEdge, SparseIoFit, SparseIoSpec, sparse_io};
pub use macro_econ::structural::{EconomySpec, EquilibriumFit, equilibrium};
pub use macro_econ::value_chain::{ValueChainFit, ValueChainSector, ValueChainSpec, value_chain};
pub use migration::{
    EvaluateMigrationFit, EvaluateMigrationSpec, MigrationFit, MigrationOutcome, MigrationRow,
    MigrationSpec, PredictMigrationFit, PredictMigrationSpec, evaluate_migration, migration,
    predict_migration,
};
pub use panel::dependence::{PanelDependence, PanelPair, panel_dependence};
pub use panel::sample::{Sample, SampleExclusion, SampleReason, SampleRow, SampleSpec, sample};
pub use panel::{FeFit, FeSpec, PanelIndex, PanelSummary, fixed_effects};
pub use persistence::{
    HalfLifeInterval, HalfLifeSpec, KpssBound, KpssRegression, KpssSpec, KpssTest, OuFit,
    VarianceRatio, VarianceRatioTest, half_life_interval, kpss, ou_fit, variance_ratio,
};
pub use projection::{
    LocalProjectionSpec, PanelProjectionSpec, ProjectionBand, ProjectionFit, ProjectionResponse,
    ProjectionRow, ProjectionSpec, local_projection, panel_projection,
};
pub use regression::bootstrap::{BootstrapFit, BootstrapSpec};
pub use regression::inference::{
    ChowTest, CusumTest, RollingFit, RollingSpec, WaldSpec, WaldTest, chow_test, cusum_test,
    rolling_linear, wald_test,
};
pub use regression::linear::{Covariance, LinearDesign, LinearFit, LinearSpec, linear};
pub use regression::logit::{LogitFit, LogitSpec, logit, predict_logit};
pub use regression::quantile::{
    QuantileFit, QuantilePrediction, QuantileSpec, predict_quantile, quantile,
};
pub use regression::report::{Prediction, coefficient_table, predict};
pub use regression::robust::{RobustFit, RobustSpec, predict_robust, robust};
pub use regression::wild::{WildClusterSpec, WildClusterTest, WildWeights, wild_cluster};
pub use regularization::{
    FoldRow, FoldsFit, FoldsSpec, PenalizedFit, PenalizedSpec, PenaltyCandidate, PenaltyModel,
    PredictPenalizedFit, PredictPenalizedSpec, TimeFold, folds, penalized, predict_penalized,
};
pub use returns::{
    AnnouncementEffect, EventAsset, EventStudyFit, EventStudySpec, PredictiveFit, PredictiveOrigin,
    PredictiveSpec, event_study, predictive,
};
pub use risk::{
    RiskAttempt, RiskBacktest, RiskForecast, RiskModel, RiskReplay, RiskReplaySpec, RiskSpec,
    RiskTest, risk_backtest, risk_replay,
};
pub use selection::{
    DeflatedSharpe, DeflatedSharpeSpec, SelectionSpec, SelectionTest, deflated_sharpe,
    reality_check, spa_test, trial_std_dev,
};
pub use series::adf::{AdfRegression, AdfSpec, AdfTest, adf};
pub use series::arima::{ArimaFit, ArimaSpec, arima};
pub use series::correlogram::{CorrelogramFit, CorrelogramSpec, HacKernel, correlogram};
pub use series::hp::{HpFit, HpSpec, hp};
pub use series::metric::{MetricSpec, MetricTest, metric_test};
pub use series::pca::{PcaFit, PcaSpec, pca, project_pca, reconstruct_pca};
pub use series::reversion::{HurstFit, MeanReversion, hurst, mean_reversion};
pub use series::sharpe::{SharpeSpec, SharpeTest, sharpe_test};
pub use series::spectrum::{SpectrumFit, SpectrumSpec, spectrum};
pub use series::state_space::{KalmanFit, KalmanSpec, kalman};
pub use series::transform::{inverse_transform, transform};
pub use series::var::{GrangerTest, LagScore, LagSelection, VarFit, VarSpec, select_lags, var};
pub use signal_evaluation::{
    EvaluateSignalsFit, EvaluateSignalsSpec, SignalExit, SignalExitKind, SignalHorizon,
    SignalOutcome, evaluate_signals,
};
pub use signals::{
    DateMean, FamaMacBethDate, FamaMacBethDelay, FamaMacBethFit, FamaMacBethSpec, ForwardReturns,
    ForwardRow, ForwardSpec, ReturnRelease, SignalDate, SignalDelay, SignalExclusion,
    SignalRelease, SignalSpec, SignalStudy, fama_macbeth, forward_returns, signal_study,
};
pub use structural::constraints::{
    MinimumBound, MinimumConstraint, MinimumFit, MinimumSpec, TransitionBound, TransitionFit,
    TransitionMethod, TransitionShock, TransitionSpec, constrained_minimum, transition_path,
};
pub use structural::counterfactual::{
    BankFit, BankModel, BankWeight, CounterfactualFit, CounterfactualSpec, ModelBank, PolicyDraw,
    PolicyHistory, PolicyInformation, PolicyLoss, PolicyMoments, PolicyPlan, PolicyRevision,
    PolicyRule, PolicySource, ProjectionRisk, ShockInterval, WoldDraw, WoldSpec, counterfactual,
};
pub use structural::defaults::{
    CollocationFit, CollocationImpulse, CollocationResponse, CollocationSpec, DefaultEvent,
    DefaultFit, DefaultMethod, DefaultSimulation, DefaultSpec, DefaultStudy, ProjectionGrid,
    ProjectionTerm, Refinement, collocation, sovereign_default,
};
pub use structural::distribution::{
    AggregateLawFit, AggregateLawSpec, ForecastAudit, WealthDensity, aggregate_law,
};
pub use structural::dynamics::{DynamicsFit, DynamicsSpec, dynamics};
pub use structural::estimation::{
    EstimatedParameter, EstimationFit, EstimationMethod, EstimationSpec, InnovationScale,
    ModelKernel, ModelObservation, ModelPosterior, ModelSampler, ModelTempering, ObservationTerm,
    PolicySensitivity, StructuralPrior, TemperedEstimate, estimate_model,
};
pub use structural::generations::{
    CohortDate, CohortFit, CohortSpec, ContinuousDate, ContinuousFit, ContinuousMarket,
    ContinuousSpec, IlliquidGrid, LifeCycleSpec, YouthDate, YouthSpec, cohorts, continuous_economy,
};
pub use structural::hank::{
    HankBank, HankFit, HankPath, HankPeriod, HankRule, HankShock, HankSpec, hank,
};
pub use structural::household::{
    HouseholdChoiceFit, HouseholdChoiceSpec, HouseholdExpansion, HouseholdFirm, HouseholdFit,
    HouseholdGrid, HouseholdInput, HouseholdJacobian, HouseholdJobs, HouseholdMarket,
    HouseholdMatching, HouseholdOption, HouseholdPeriod, HouseholdSearch, HouseholdShock,
    HouseholdSpec, Participation, household, household_choices,
};
pub use structural::information::{
    InformationAllocation, InformationBudget, InformationCohort, InformationFit,
    InformationHousehold, InformationMovingAverage, InformationRegime, InformationSpec,
    information,
};
pub use structural::matching::{
    DsgeVarFit, DsgeVarPoint, DsgeVarPosterior, DsgeVarSpec, MatchFit, MatchSpec, MatchTarget,
    dsge_var, match_model,
};
pub use structural::model::{
    ModelAgent, ModelBlock, ModelEquation, ModelGrid, ModelInformation, ModelOp, ModelParameter,
    ModelRole, ModelRow, ModelSpec, ModelVariable, SteadySolver, SteadyStateFit, steady_state,
};
pub use structural::particles::{
    ParticleFit, ParticleModel, ParticleSpec, ParticleStage, particle_filter, smc_squared,
    tempered_smc,
};
pub use structural::perturb::{PerturbationFit, PerturbationSpec, perturbation};
pub use structural::policy::{
    PolicyFit, PolicyMethod, PolicyRoot, PolicySpec, PolicyStatus, solve_policy,
};
pub use structural::realization::{
    RealizationData, RealizationFit, RealizationSource, RealizationSpec, realize,
};
pub use structural::recovery::{
    RecoveryFit, RecoverySpec, RecoverySubset, ResponseProjection, recoverability,
};
pub use structural::utility::{
    UtilityCurve, UtilityFit, UtilityKernel, UtilityMoments, UtilitySpec, UtilityVolatility,
    recursive_utility,
};
pub use structural_change::{
    BreakAlarm, BreaksFit, BreaksSpec, NardlFit, NardlResponse, NardlSpec, breaks, nardl,
};
pub use survival::{
    CompetingRisksFit, CompetingRisksSpec, EvaluateSurvivalFit, EvaluateSurvivalSpec, ExitCause,
    FacilityPathFit, FacilityPathSpec, PredictSurvivalFit, PredictSurvivalSpec, RiskPopulation,
    SurvivalFit, SurvivalForecast, SurvivalHistory, SurvivalPoint, SurvivalQuarter, SurvivalSpec,
    competing_risks, evaluate_survival, facility_path, predict_survival, survival,
};
pub use switching::{
    DynamicRegressionFit, DynamicRegressionSpec, RegimeFit, RegimeSpec, ThresholdFit,
    ThresholdSpec, dynamic_regression, regime, threshold,
};
pub use volatility::{
    GarchFit, GarchModel, GarchSpec, VolatilityDistribution, VolatilityForecast, VolatilityMean,
    VolatilitySpec, garch, volatility_forecast,
};

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
