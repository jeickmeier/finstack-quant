//! Econometric estimation for labelled cross sections, panels and time series,
//! with point-in-time forecasting and evaluation.
//!
//! Matrices are observation-major unless an estimator documents a different
//! pair of axes. Source row indices are zero-based and refer to the original
//! input. Native Rust, Python and WASM use the same Rust validation and
//! arithmetic.
//!
//! Start with [`linear()`] for a cross section, [`fixed_effects()`] for a
//! panel, or [`forecast()`] to replay dated borrower decisions. Use
//! [`evaluate_forecasts()`] to score frozen predictions against released
//! outcomes and [`explain_forecast()`] to reconcile updates or misses.
//! Test a custom statistic with [`metric_test()`] or evaluate a family of
//! metrics on aligned observations with [`joint_metric_test()`]. Use
//! [`reversion_report()`] on a spread in levels or [`spread_study()`] to
//! estimate hedge weights before the evaluation period. For dated research,
//! [`forward_returns()`] prepares the sample for [`signal_study()`] and
//! [`fama_macbeth()`]. [`risk_replay()`] scores one-period risk forecasts.
#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::panic))]

mod causal;
mod checks;
mod cointegration;
mod diagnostic;
mod evaluation;
mod fit;
mod forecast;
mod joint;
mod macro_econ;
mod optimize;
mod panel;
mod persistence;
mod regression;
mod risk;
pub mod schema;
mod selection;
mod series;
mod signals;
mod volatility;

pub(crate) use checks::{check_level, check_names, check_workspace, normal_critical};
use series::correlogram as hac;

pub use causal::did::{DidCell, DidEstimate, DidEvent, DidFit, DidSpec, did};
pub use causal::gmm::{GmmFit, GmmSpec, GmmWeighting, gmm};
pub use causal::iv::{ArTest, IvFit, IvSpec, TestLaw, anderson_rubin, iv, panel_iv};
pub use causal::rd::{RdFit, RdSpec, rd};
pub use cointegration::{
    EngleGrangerSpec, EngleGrangerTest, JohansenRank, JohansenSpec, JohansenTest, engle_granger,
    johansen,
};
pub use diagnostic::{
    ReversionReport, ReversionSpec, SpreadStudy, SpreadStudySpec, StationarityEvidence,
    reversion_report, spread_study,
};
pub use evaluation::cohorts::{ForecastBlockComparison, ForecastCohort};
pub use evaluation::events::{
    EventDecision, EventEvaluation, EventEvaluationSpec, EventMetrics, EventObservation,
    ReviewMetrics, evaluate_events,
};
pub use evaluation::forecast::{
    ForecastActual, ForecastAdjustment, ForecastBootstrap, ForecastCalibration, ForecastComparison,
    ForecastCounts, ForecastEvaluation, ForecastEvaluationSpec, ForecastExclusion,
    ForecastFrequency, ForecastIntervalScore, ForecastLoss, ForecastMatch, ForecastPoint,
    ForecastQuantileScore, ForecastSchedule, ForecastScore, ForecastSummary, ReleasePolicy,
    evaluate_forecasts,
};
pub use fit::{
    ArchLmSpec, ArchLmTest, DistributionFamily, DistributionFit, DistributionSpec, MarkovFit,
    arch_lm, distribution_fit, markov_switching,
};
pub use forecast::ardl::{ArdlFit, ArdlOrder, ArdlScore, ArdlSpec};
pub use forecast::attribution::{
    ExplanationSpec, ForecastComponent, ForecastContribution, ForecastExplanation, ForecastOutcome,
    ForecastUpdate, FrozenProjection, ProjectionPath, UpdatePaths, UpdatedComponent,
    explain_forecast,
};
pub use forecast::combination::{Combination, CombinationFit, CombinationMethod};
pub use forecast::direct::{DirectEvidence, DirectExclusion};
pub use forecast::nowcast::{
    Aggregation, BridgeEquation, BridgeEstimate, BridgeRule, BridgeUpdate, MonthlyRelease,
    NowcastFit, NowcastSpec,
};
pub use forecast::peers::PeerComparison;
pub use forecast::scenarios::{MacroPath, Restriction, RestrictionResult, Scenario};
pub use forecast::simulation::{PredictiveDistribution, ResidualDependence, SimulationSpec};
pub use forecast::{
    ArchivedForecast, Blend, Decision, DecisionResult, Driver, FiscalPeriod, ForecastFit,
    ForecastRow, ForecastRun, Guidance, Membership, QuarterlyForecastSpec, Release, Target,
    forecast,
};
pub use joint::{
    Alternative, JointMetric, JointMetricSpec, JointMetricTest, MetricValues, PValueAdjustment,
    adjust_p_values, joint_metric_test,
};
pub use macro_econ::balance::{
    BalanceAccounts, BalanceFit, BalanceMethod, BalanceSpec, DecompositionFit, DecompositionSpec,
    DemandBreakdown, OutputDecomposition, OutputFactor, balance, decompose,
};
pub use macro_econ::bellman::{BellmanFit, BellmanMethod, BellmanSpec, bellman};
pub use macro_econ::input_output::{
    Extraction, ExtractionLoss, ExtractionMode, IoFit, IoMetadata, IoMultipliers, IoNetwork,
    IoSpec, Linkage, leontief,
};
pub use macro_econ::structural::{EconomySpec, EquilibriumFit, equilibrium};
pub use panel::dependence::{PanelDependence, PanelPair, panel_dependence};
pub use panel::sample::{Sample, SampleReason, SampleRow, SampleSpec, sample};
pub use panel::{FeFit, FeSpec, PanelIndex, PanelSummary, fixed_effects};
pub use persistence::{
    HalfLifeInterval, HalfLifeSpec, KpssBound, KpssRegression, KpssSpec, KpssTest, OuFit,
    VarianceRatio, VarianceRatioTest, half_life_interval, kpss, ou_fit, variance_ratio,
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
pub use risk::{
    RiskAttempt, RiskBacktest, RiskForecast, RiskModel, RiskReplay, RiskReplaySpec, RiskSpec,
    RiskTest, risk_backtest, risk_replay,
};
pub use selection::{
    DeflatedSharpe, DeflatedSharpeSpec, SelectionSpec, SelectionTest, deflated_sharpe,
    reality_check, spa_test,
};
pub use series::adf::{AdfRegression, AdfSpec, AdfTest, adf};
pub use series::arima::{ArimaFit, ArimaSpec, arima};
pub use series::correlogram::{CorrelogramFit, CorrelogramSpec, HacKernel, correlogram};
pub use series::metric::{MetricSpec, MetricTest, metric_test};
pub use series::pca::{PcaFit, PcaSpec, pca, project_pca, reconstruct_pca};
pub use series::reversion::{HurstFit, MeanReversion, hurst, mean_reversion};
pub use series::sharpe::{SharpeSpec, SharpeTest, sharpe_test};
pub use series::state_space::{KalmanFit, KalmanSpec, kalman};
pub use series::transform::{inverse_transform, transform};
pub use series::var::{GrangerTest, LagScore, LagSelection, VarFit, VarSpec, select_lags, var};
pub use signals::{
    DateMean, FamaMacBethDate, FamaMacBethDelay, FamaMacBethFit, FamaMacBethSpec, ForwardReturns,
    ForwardRow, ForwardSpec, ReturnRelease, SignalDate, SignalDelay, SignalExclusion,
    SignalRelease, SignalSpec, SignalStudy, fama_macbeth, forward_returns, signal_study,
};
pub use volatility::{
    GarchFit, GarchModel, GarchSpec, VolatilityDistribution, VolatilityForecast, VolatilityMean,
    VolatilitySpec, garch, volatility_forecast,
};

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;
