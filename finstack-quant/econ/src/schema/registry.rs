//! Schema registry for the econometrics crate.
//!
//! Root request and result types exchanged with hosts are registered here.
//! Nested types such as `BootstrapSpec` and `Covariance` are emitted as `$defs`.
//! The `gen_econ_schemas` binary writes one JSON Schema per entry.

use finstack_quant_core::Result;
use finstack_quant_core::schema::{SchemaArtifact, example};

use super::{causal, finance, forecast, macro_econ, regression, series};

use crate::LocalProjectionSpec;
use crate::{
    ArchLmSpec, ArchLmTest, ChowTest, CusumTest, DeflatedSharpe, DeflatedSharpeSpec,
    DistributionFit, DistributionSpec, EngleGrangerSpec, EngleGrangerTest, FamaMacBethFit,
    FamaMacBethSpec, ForwardReturns, ForwardSpec, GarchFit, GarchSpec, HalfLifeInterval,
    HalfLifeSpec, JohansenSpec, JohansenTest, JointMetricSpec, JointMetricTest, KpssSpec, KpssTest,
    MarkovFit, OuFit, ReversionReport, ReversionSpec, RiskBacktest, RiskReplay, RiskReplaySpec,
    RiskSpec, RollingFit, RollingSpec, SelectionSpec, SelectionTest, SignalSpec, SignalStudy,
    SpreadStudy, SpreadStudySpec, VarianceRatioTest, VolatilityForecast, VolatilitySpec, WaldSpec,
    WaldTest,
};
use crate::{BreaksFit, BreaksSpec};
use crate::{BvarFit, BvarSpec};
use crate::{CompetingRisksFit, CompetingRisksSpec};
use crate::{DccFit, DccSpec};
use crate::{DynamicFactorFit, DynamicFactorSpec};
use crate::{DynamicPanelFit, DynamicPanelSpec};
use crate::{DynamicRegressionFit, DynamicRegressionSpec};
use crate::{EcmFit, EcmSpec};
use crate::{EncompassingFit, EncompassingSpec};
use crate::{EvaluateMigrationFit, EvaluateMigrationSpec};
use crate::{EvaluateSignalsFit, EvaluateSignalsSpec};
use crate::{EvaluateSurvivalFit, EvaluateSurvivalSpec};
use crate::{EventStudyFit, EventStudySpec};
use crate::{FacilityPathFit, FacilityPathSpec};
use crate::{FactorNowcastFit, FactorNowcastSpec};
use crate::{FoldsFit, FoldsSpec};
use crate::{MigrationFit, MigrationSpec};
use crate::{MixedEffectsFit, MixedEffectsSpec};
use crate::{ModelConfidenceSetFit, ModelConfidenceSetSpec};
use crate::{NardlFit, NardlSpec};
use crate::{NewsFit, NewsSpec};
use crate::{PanelProjectionSpec, ProjectionFit};
use crate::{PenalizedFit, PenalizedSpec};
use crate::{PredictMigrationFit, PredictMigrationSpec};
use crate::{PredictMixedFit, PredictMixedSpec};
use crate::{PredictPenalizedFit, PredictPenalizedSpec};
use crate::{PredictSurvivalFit, PredictSurvivalSpec};
use crate::{PredictiveFit, PredictiveSpec};
use crate::{RecalibrateFit, RecalibrateSpec};
use crate::{RegimeFit, RegimeSpec};
use crate::{SurvivalFit, SurvivalSpec};
use crate::{ThresholdFit, ThresholdSpec};
use crate::{VecmFit, VecmSpec};

use crate::{
    AdfSpec, AdfTest, HurstFit, MeanReversion, MetricSpec, MetricTest, SharpeSpec, SharpeTest,
};
use crate::{
    ArTest, ArimaFit, ArimaSpec, BalanceFit, BalanceSpec, BellmanFit, BellmanSpec, CorrelogramFit,
    CorrelogramSpec, Covariance, DecompositionFit, DecompositionSpec, DidFit, DidSpec, EconomySpec,
    EquilibriumFit, FeFit, FeSpec, GmmFit, GmmSpec, IoFit, IoSpec, IvFit, IvSpec, KalmanFit,
    KalmanSpec, LagSelection, LinearFit, LinearSpec, LogitFit, LogitSpec, PanelDependence, PcaFit,
    PcaSpec, Prediction, QuantileFit, QuantilePrediction, QuantileSpec, RdFit, RdSpec, RobustFit,
    RobustSpec, VarFit, VarSpec,
};
use crate::{
    EventEvaluation, EventEvaluationSpec, ExplanationSpec, ForecastEvaluation,
    ForecastEvaluationSpec, ForecastExplanation, ForecastRun, QuarterlyForecastSpec, Sample,
    SampleSpec, evaluation::events::event_example, evaluation::forecast::evaluation_example,
    forecast::attribution::explanation_example, panel::sample::sample_example,
};

fn logit_spec() -> LogitSpec {
    LogitSpec {
        names: vec!["signal".into()],
        intercept: true,
        ridge: 0.0,
    }
}

fn linear_spec() -> LinearSpec {
    LinearSpec {
        names: vec!["x".into()],
        intercept: true,
        covariance: Covariance::Hc0,
        level: 0.95,
        periods: None,
        weights: None,
        clusters: None,
        other_clusters: None,
    }
}

fn linear_fit() -> Result<LinearFit> {
    crate::linear(
        &[-2., -1., 0., 1., 2.],
        &[0., 0., 2., 3., 5.],
        &linear_spec(),
    )
}

fn bellman_spec() -> BellmanSpec {
    BellmanSpec {
        states: vec!["empty".into(), "stocked".into()],
        actions: vec!["hold".into(), "sell".into()],
        rewards: vec![0., 0., 0., 2.],
        feasible: vec![true, false, true, true],
        transitions: vec![0., 1., 0., 0., 0., 1., 1., 0.],
        discount: 0.5,
        method: crate::BellmanMethod::PolicyIteration,
        tolerance: 1e-12,
        max_iterations: 100,
    }
}

fn economy_spec() -> EconomySpec {
    EconomySpec {
        variables: vec!["output".into()],
        shocks: vec!["demand".into()],
        current: vec![1.],
        lagged: vec![0.5],
        constant: vec![2.],
        loadings: vec![0.25],
        initial: None,
        innovations: vec![1., 0., 0.],
        horizon: 3,
    }
}

/// The crate's complete schema registry.
pub const ARTIFACTS: &[SchemaArtifact] = &[
    finstack_quant_core::schema_artifact!(
        SampleSpec,
        "econ",
        "sample_spec",
        Input,
        "Dated panel releases, membership, cutoffs and exact-period offsets."
    )
    .with_examples(|| example(&sample_example())),
    finstack_quant_core::schema_artifact!(
        Sample,
        "econ",
        "sample",
        Output,
        "Selected vintage with original source rows, cell masks, changes and exclusions."
    )
    .with_examples(|| example(&crate::sample(&sample_example())?)),
    finstack_quant_core::schema_artifact!(
        QuarterlyForecastSpec,
        "econ",
        "quarterly_forecast_spec",
        Input,
        "Quarterly borrower decisions, dated releases, guidance, drivers and forecast models."
    )
    .with_examples(|| example(&forecast::quarterly_forecast_spec())),
    finstack_quant_core::schema_artifact!(
        ForecastRun,
        "econ",
        "forecast_run",
        Output,
        "Forecasts by issuer, decision and scenario with fit evidence and a scoring schedule."
    )
    .with_examples(|| example(&crate::forecast(&forecast::quarterly_forecast_spec())?)),
    finstack_quant_core::schema_artifact!(
        ExplanationSpec,
        "econ",
        "explanation_spec",
        Input,
        "Frozen component forecasts, update contributions, weights and realized releases."
    )
    .with_examples(|| example(&explanation_example())),
    finstack_quant_core::schema_artifact!(
        ForecastExplanation,
        "econ",
        "forecast_explanation",
        Output,
        "Reconciliation of forecast changes and errors against first and revised outcomes."
    )
    .with_examples(|| example(&crate::explain_forecast(&explanation_example())?)),
    finstack_quant_core::schema_artifact!(
        ForecastEvaluationSpec,
        "econ",
        "forecast_evaluation_spec",
        Input,
        "Expected forecast schedule, submissions, releases and scoring policy."
    )
    .with_examples(|| example(&evaluation_example())),
    finstack_quant_core::schema_artifact!(
        ForecastEvaluation,
        "econ",
        "forecast_evaluation",
        Output,
        "Matched forecasts, exclusions, point and distributional scores and paired accuracy tests."
    )
    .with_examples(|| example(&crate::evaluate_forecasts(&evaluation_example())?)),
    finstack_quant_core::schema_artifact!(
        EventEvaluationSpec,
        "econ",
        "event_evaluation_spec",
        Input,
        "Dated probability forecasts, observed events, policy flags and review capacity."
    )
    .with_examples(|| example(&event_example())),
    finstack_quant_core::schema_artifact!(
        EventEvaluation,
        "econ",
        "event_evaluation",
        Output,
        "Event calibration, ranking and decision outcomes on a frozen review sample."
    )
    .with_examples(|| example(&crate::evaluate_events(&event_example())?)),
    finstack_quant_core::schema_artifact!(
        AdfSpec,
        "econ",
        "adf_spec",
        Input,
        "Lagged differences and deterministic terms for a Dickey–Fuller test."
    )
    .with_examples(|| example(&series::adf_spec())),
    finstack_quant_core::schema_artifact!(
        AdfTest,
        "econ",
        "adf_test",
        Output,
        "Unit-root statistic, asymptotic probability and finite-sample critical values."
    )
    .with_examples(|| example(&crate::adf(&series::SPREAD, &series::adf_spec())?)),
    finstack_quant_core::schema_artifact!(
        HurstFit,
        "econ",
        "hurst_fit",
        Output,
        "Hurst exponent and dispersion of changes by lag."
    )
    .with_examples(|| example(&crate::hurst(&series::SPREAD, 4)?)),
    finstack_quant_core::schema_artifact!(
        MeanReversion,
        "econ",
        "mean_reversion",
        Output,
        "AR(1) parameters with equilibrium and shock half-life for stable fits."
    )
    .with_examples(|| example(&crate::mean_reversion(&series::SPREAD)?)),
    finstack_quant_core::schema_artifact!(
        MetricSpec,
        "econ",
        "metric_spec",
        Input,
        "Hypothesized value and circular block bootstrap settings for a scalar statistic."
    )
    .with_examples(|| example(&series::metric_spec())),
    finstack_quant_core::schema_artifact!(
        MetricTest,
        "econ",
        "metric_test",
        Output,
        "One-sample or paired metric estimate with bootstrap uncertainty and a two-sided test."
    )
    .with_examples(|| example(&series::metric_comparison()?)),
    finstack_quant_core::schema_artifact!(
        SharpeSpec,
        "econ",
        "sharpe_spec",
        Input,
        "Reporting frequency, Bartlett bandwidth and coverage for a paired Sharpe test."
    )
    .with_examples(|| example(&series::sharpe_spec())),
    finstack_quant_core::schema_artifact!(
        SharpeTest,
        "econ",
        "sharpe_test",
        Output,
        "Paired Sharpe ratios, their difference, confidence interval and test of equality."
    )
    .with_examples(|| example(&series::sharpe_comparison()?)),
    finstack_quant_core::schema_artifact!(
        JointMetricSpec,
        "econ",
        "joint_metric_spec",
        Input,
        "Resampling controls, column labels and nulls for simultaneous metric inference."
    )
    .with_examples(|| example(&finance::joint_spec())),
    finstack_quant_core::schema_artifact!(
        JointMetricTest,
        "econ",
        "joint_metric_test",
        Output,
        "Joint metric estimates, adjusted probabilities, intervals and bootstrap covariance."
    )
    .with_examples(|| example(&finance::joint_fit()?)),
    finstack_quant_core::schema_artifact!(
        WaldSpec,
        "econ",
        "wald_spec",
        Input,
        "Linear restrictions and their target values in coefficient order."
    )
    .with_examples(|| example(&finance::wald_spec())),
    finstack_quant_core::schema_artifact!(
        WaldTest,
        "econ",
        "wald_test",
        Output,
        "Joint test of restrictions using the fitted coefficient covariance."
    )
    .with_examples(|| example(&crate::wald_test(&linear_fit()?, &finance::wald_spec())?)),
    finstack_quant_core::schema_artifact!(
        RollingSpec,
        "econ",
        "rolling_spec",
        Input,
        "Moving regression window, period codes and covariance options."
    )
    .with_examples(|| example(&finance::rolling_spec())),
    finstack_quant_core::schema_artifact!(
        RollingFit,
        "econ",
        "rolling_fit",
        Output,
        "Time-indexed coefficient estimates and pointwise intervals by regression window."
    )
    .with_examples(|| example(&crate::rolling_linear(
        &finance::X,
        &finance::Y,
        &finance::rolling_spec(),
    )?)),
    finstack_quant_core::schema_artifact!(
        ChowTest,
        "econ",
        "chow_test",
        Output,
        "Classical test of regression stability across a specified split."
    )
    .with_examples(|| example(&crate::chow_test(
        &finance::X,
        &finance::Y,
        4,
        &LinearSpec { covariance: Covariance::Classical, ..linear_spec() },
    )?)),
    finstack_quant_core::schema_artifact!(
        CusumTest,
        "econ",
        "cusum_test",
        Output,
        "Stability test from cumulative regression residuals."
    )
    .with_examples(|| example(&crate::cusum_test(&linear_fit()?)?)),
    finstack_quant_core::schema_artifact!(
        DeflatedSharpeSpec,
        "econ",
        "deflated_sharpe_spec",
        Input,
        "Effective independent trial count and dispersion of trial Sharpe ratios."
    )
    .with_examples(|| example(&finance::deflated_spec())),
    finstack_quant_core::schema_artifact!(
        DeflatedSharpe,
        "econ",
        "deflated_sharpe",
        Output,
        "Selection-adjusted evidence for a strategy’s Sharpe ratio."
    )
    .with_examples(|| example(&crate::deflated_sharpe(
        &finance::RETURNS,
        &finance::deflated_spec(),
    )?)),
    finstack_quant_core::schema_artifact!(
        SelectionSpec,
        "econ",
        "selection_spec",
        Input,
        "Candidate names and stationary bootstrap settings for a benchmark comparison."
    )
    .with_examples(|| example(&finance::selection_spec())),
    finstack_quant_core::schema_artifact!(
        SelectionTest,
        "econ",
        "selection_test",
        Output,
        "Loss differentials and a joint test of benchmark outperformance."
    )
    .with_examples(|| example(&finance::selection_test()?)),
    finstack_quant_core::schema_artifact!(
        KpssSpec,
        "econ",
        "kpss_spec",
        Input,
        "Deterministic terms and bandwidth for the stationarity null."
    )
    .with_examples(|| example(&finance::kpss_spec())),
    finstack_quant_core::schema_artifact!(
        KpssTest,
        "econ",
        "kpss_test",
        Output,
        "KPSS statistic and stationarity test with tabulated tail bounds."
    )
    .with_examples(|| example(&crate::kpss(&series::SPREAD, &finance::kpss_spec())?)),
    finstack_quant_core::schema_artifact!(
        VarianceRatioTest,
        "econ",
        "variance_ratio_test",
        Output,
        "Overlapping variance ratios and multiplicity-adjusted tests across horizons."
    )
    .with_examples(|| example(&crate::variance_ratio(
        &series::SPREAD,
        &[2, 4],
    )?)),
    finstack_quant_core::schema_artifact!(
        HalfLifeSpec,
        "econ",
        "half_life_spec",
        Input,
        "Seed, replication count and coverage for autoregressive grid inference."
    )
    .with_examples(|| example(&finance::half_life_spec())),
    finstack_quant_core::schema_artifact!(
        HalfLifeInterval,
        "econ",
        "half_life_interval",
        Output,
        "Persistence confidence set and estimated bounds on shock half-life."
    )
    .with_examples(|| example(&crate::half_life_interval(
        &series::SPREAD,
        &finance::half_life_spec(),
    )?)),
    finstack_quant_core::schema_artifact!(
        OuFit,
        "econ",
        "ou_fit",
        Output,
        "Ornstein–Uhlenbeck parameters calibrated from equally spaced observations."
    )
    .with_examples(|| example(&crate::ou_fit(&series::SPREAD, 1.0)?)),
    finstack_quant_core::schema_artifact!(
        EngleGrangerSpec,
        "econ",
        "engle_granger_spec",
        Input,
        "Deterministic terms and lag order for a two-series residual unit-root test."
    )
    .with_examples(|| example(&finance::engle_granger_spec())),
    finstack_quant_core::schema_artifact!(
        EngleGrangerTest,
        "econ",
        "engle_granger_test",
        Output,
        "Hedge coefficients, residuals and Engle–Granger cointegration test."
    )
    .with_examples(|| example(&crate::engle_granger(
        &finance::LEG_A,
        &finance::LEG_B,
        &finance::engle_granger_spec(),
    )?)),
    finstack_quant_core::schema_artifact!(
        JohansenSpec,
        "econ",
        "johansen_spec",
        Input,
        "Series labels, VAR order and deterministic terms for a cointegration rank test."
    )
    .with_examples(|| example(&finance::johansen_spec())),
    finstack_quant_core::schema_artifact!(
        JohansenTest,
        "econ",
        "johansen_test",
        Output,
        "Estimated cointegrating vectors and trace and maximum-eigenvalue rank tests."
    )
    .with_examples(|| example(&finance::johansen_test()?)),
    finstack_quant_core::schema_artifact!(
        ReversionSpec,
        "econ",
        "reversion_spec",
        Input,
        "Lag choices, variance-ratio horizons and interval settings for a spread."
    )
    .with_examples(|| example(&finance::reversion_spec())),
    finstack_quant_core::schema_artifact!(
        ReversionReport,
        "econ",
        "reversion_report",
        Output,
        "Stationarity evidence, shock decay, deviation from equilibrium and stability diagnostics."
    )
    .with_examples(|| example(&crate::reversion_report(
        &series::SPREAD,
        &finance::reversion_spec(),
    )?)),
    finstack_quant_core::schema_artifact!(
        SpreadStudySpec,
        "econ",
        "spread_study_spec",
        Input,
        "Dated training boundary, leg names and holdout diagnostic settings."
    )
    .with_examples(|| example(&finance::spread_spec())),
    finstack_quant_core::schema_artifact!(
        SpreadStudy,
        "econ",
        "spread_study",
        Output,
        "Training hedge, frozen weights and out-of-sample spread diagnostics."
    )
    .with_examples(|| example(&finance::spread_study()?)),
    finstack_quant_core::schema_artifact!(
        ForwardSpec,
        "econ",
        "forward_spec",
        Input,
        "Dated signal vintages, returns, execution delays and holding horizon."
    )
    .with_examples(|| example(&finance::forward_spec())),
    finstack_quant_core::schema_artifact!(
        ForwardReturns,
        "econ",
        "forward_returns",
        Output,
        "Aligned signal observations and realized forward returns by entity, period and delay."
    )
    .with_examples(|| example(&finance::panel()?)),
    finstack_quant_core::schema_artifact!(
        SignalSpec,
        "econ",
        "signal_spec",
        Input,
        "Signal name, quantile portfolio count and inference settings."
    )
    .with_examples(|| example(&finance::signal_spec())),
    finstack_quant_core::schema_artifact!(
        SignalStudy,
        "econ",
        "signal_study",
        Output,
        "Signal correlations, quantile performance and decay across execution delays."
    )
    .with_examples(|| example(&crate::signal_study(&finance::panel()?, &finance::signal_spec())?)),
    finstack_quant_core::schema_artifact!(
        FamaMacBethSpec,
        "econ",
        "fama_mac_beth_spec",
        Input,
        "Bandwidth and confidence level for two-pass cross-sectional inference."
    )
    .with_examples(|| example(&finance::fama_macbeth_spec())),
    finstack_quant_core::schema_artifact!(
        FamaMacBethFit,
        "econ",
        "fama_mac_beth_fit",
        Output,
        "Cross-sectional coefficient histories, average risk premia and joint covariance."
    )
    .with_examples(|| example(&crate::fama_macbeth(
        &finance::panel()?,
        &finance::fama_macbeth_spec(),
    )?)),
    finstack_quant_core::schema_artifact!(
        ArchLmSpec,
        "econ",
        "arch_lm_spec",
        Input,
        "Lag count and fitted degrees of freedom for the ARCH diagnostic."
    )
    .with_examples(|| example(&finance::arch_spec())),
    finstack_quant_core::schema_artifact!(
        ArchLmTest,
        "econ",
        "arch_lm_test",
        Output,
        "Test for predictable conditional variance using lagged squared residuals."
    )
    .with_examples(|| example(&crate::arch_lm(&finance::RESIDUALS, &finance::arch_spec())?)),
    finstack_quant_core::schema_artifact!(
        DistributionSpec,
        "econ",
        "distribution_spec",
        Input,
        "Return distribution and simulation settings for fitted-distribution tests."
    )
    .with_examples(|| example(&finance::distribution_spec())),
    finstack_quant_core::schema_artifact!(
        DistributionFit,
        "econ",
        "distribution_fit",
        Output,
        "Estimated distribution, model selection criteria and fit diagnostics."
    )
    .with_examples(|| example(&crate::distribution_fit(
        &finance::RESIDUALS,
        &finance::distribution_spec(),
    )?)),
    finstack_quant_core::schema_artifact!(
        MarkovFit,
        "econ",
        "markov_fit",
        Output,
        "Regime parameters, transition probabilities and filtered and smoothed state probabilities."
    )
    .with_examples(|| example(&finance::markov_fit()?)),
    finstack_quant_core::schema_artifact!(
        GarchSpec,
        "econ",
        "garch_spec",
        Input,
        "Conditional variance model, innovation distribution and mean specification."
    )
    .with_examples(|| example(&GarchSpec::default())),
    finstack_quant_core::schema_artifact!(
        GarchFit,
        "econ",
        "garch_fit",
        Output,
        "Fitted conditional volatility model with residuals and estimation diagnostics."
    )
    .with_examples(|| example(&finance::garch_fit()?)),
    finstack_quant_core::schema_artifact!(
        VolatilitySpec,
        "econ",
        "volatility_spec",
        Input,
        "Variance forecast horizon, simulation count and reproducibility seed."
    )
    .with_examples(|| example(&finance::volatility_spec())),
    finstack_quant_core::schema_artifact!(
        VolatilityForecast,
        "econ",
        "volatility_forecast",
        Output,
        "Conditional variance and volatility predictions at each forecast horizon."
    )
    .with_examples(|| example(&crate::volatility_forecast(
        &finance::garch_fit()?,
        &finance::volatility_spec(),
    )?)),
    finstack_quant_core::schema_artifact!(
        RiskSpec,
        "econ",
        "risk_spec",
        Input,
        "Tail confidence and calibration bandwidth for frozen risk forecasts."
    )
    .with_examples(|| example(&finance::risk_spec())),
    finstack_quant_core::schema_artifact!(
        RiskBacktest,
        "econ",
        "risk_backtest",
        Output,
        "Coverage, breach independence and joint expected-shortfall calibration diagnostics."
    )
    .with_examples(|| example(&crate::risk_backtest(
        &finance::PNL,
        &[-0.03; 8],
        Some(&[-0.05; 8]),
        &finance::risk_spec(),
    )?)),
    finstack_quant_core::schema_artifact!(
        RiskReplaySpec,
        "econ",
        "risk_replay_spec",
        Input,
        "Observation periods, forecast source, estimation window and risk confidence."
    )
    .with_examples(|| example(&finance::risk_replay_spec())),
    finstack_quant_core::schema_artifact!(
        RiskReplay,
        "econ",
        "risk_replay",
        Output,
        "Dated risk forecasts, evaluation sample and coverage diagnostics."
    )
    .with_examples(|| example(&crate::risk_replay(&finance::PNL, &finance::risk_replay_spec())?)),
    finstack_quant_core::schema_artifact!(
        ArimaSpec,
        "econ",
        "arima_spec",
        Input,
        "Orders, conditional fitting policy and prediction horizon for ARIMA."
    )
    .with_examples(|| example(&series::arima_spec())),
    finstack_quant_core::schema_artifact!(
        ArimaFit,
        "econ",
        "arima_fit",
        Output,
        "Conditional estimates, root diagnostics and forecasts in original units."
    )
    .with_examples(|| example(&series::arima_fit()?)),
    finstack_quant_core::schema_artifact!(
        BalanceSpec,
        "econ",
        "balance_spec",
        Input,
        "Labelled transaction table, target margins and balancing method."
    )
    .with_examples(|| example(&macro_econ::balance_spec())),
    finstack_quant_core::schema_artifact!(
        BalanceFit,
        "econ",
        "balance_fit",
        Output,
        "Balanced flows, scaling and convergence diagnostics."
    )
    .with_examples(|| example(&crate::balance(&macro_econ::balance_spec())?)),
    finstack_quant_core::schema_artifact!(
        BellmanSpec,
        "econ",
        "bellman_spec",
        Input,
        "State and action labels, transition probabilities, rewards and discount factor."
    )
    .with_examples(|| example(&bellman_spec())),
    finstack_quant_core::schema_artifact!(
        BellmanFit,
        "econ",
        "bellman_fit",
        Output,
        "Discounted values, optimal decisions and a Bellman residual."
    )
    .with_examples(|| example(&crate::bellman(&bellman_spec())?)),
    finstack_quant_core::schema_artifact!(
        CorrelogramSpec,
        "econ",
        "correlogram_spec",
        Input,
        "Period alignment, dependence lags and long-run covariance options."
    )
    .with_examples(|| example(&series::correlogram_spec())),
    finstack_quant_core::schema_artifact!(
        CorrelogramFit,
        "econ",
        "correlogram_fit",
        Output,
        "Pair counts, autocorrelations, serial-dependence test and long-run covariance."
    )
    .with_examples(|| example(&series::correlogram_fit()?)),
    finstack_quant_core::schema_artifact!(
        DecompositionSpec,
        "econ",
        "decomposition_spec",
        Input,
        "Matched sector accounts and structural decomposition choices."
    )
    .with_examples(|| example(&macro_econ::decomposition_spec())),
    finstack_quant_core::schema_artifact!(
        DecompositionFit,
        "econ",
        "decomposition_fit",
        Output,
        "Contribution of technology and demand to the change in output."
    )
    .with_examples(|| example(&crate::decompose(&macro_econ::decomposition_spec())?)),
    finstack_quant_core::schema_artifact!(
        GmmSpec,
        "econ",
        "gmm_spec",
        Input,
        "Regressor and instrument labels, intercept and moment weighting method."
    )
    .with_examples(|| example(&causal::gmm_spec())),
    finstack_quant_core::schema_artifact!(
        GmmFit,
        "econ",
        "gmm_fit",
        Output,
        "Linear moment estimates with covariance and overidentification diagnostics."
    )
    .with_examples(|| example(&causal::gmm_fit()?)),
    finstack_quant_core::schema_artifact!(
        LagSelection,
        "econ",
        "lag_selection",
        Output,
        "VAR lag scores and selected orders on a common estimation window."
    )
    .with_examples(|| example(&series::lag_selection()?)),
    finstack_quant_core::schema_artifact!(
        LinearSpec,
        "econ",
        "linear_spec",
        Input,
        "Names, intercept, covariance estimator, confidence level and optional observation weights or clusters."
    )
    .with_examples(|| example(&linear_spec())),
    finstack_quant_core::schema_artifact!(
        LinearFit,
        "econ",
        "linear_fit",
        Output,
        "Linear regression coefficients, uncertainty, diagnostics and retained sample."
    )
    .with_examples(|| example(&linear_fit()?)),
    finstack_quant_core::schema_artifact!(
        LogitSpec,
        "econ",
        "logit_spec",
        Input,
        "Binary logit predictor labels, intercept and optional ridge penalty."
    )
    .with_examples(|| example(&logit_spec())),
    finstack_quant_core::schema_artifact!(
        LogitFit,
        "econ",
        "logit_fit",
        Output,
        "Log odds coefficients, event probabilities, log likelihood and optional standard errors."
    )
    .with_examples(|| example(&crate::logit(
        &[0., 0., 0., 0., 1., 1., 1., 1.],
        &[0., 0., 0., 1., 0., 1., 1., 1.],
        &logit_spec(),
    )?)),
    finstack_quant_core::schema_artifact!(
        Prediction,
        "econ",
        "prediction",
        Output,
        "Conditional means with pointwise confidence intervals for new linear design rows."
    )
    .with_examples(|| example(&crate::predict(&linear_fit()?, &[0., 2.], &linear_spec().names)?)),
    finstack_quant_core::schema_artifact!(
        PanelDependence,
        "econ",
        "panel_dependence",
        Output,
        "Cross-sectional residual dependence with pairwise overlap and Pesaran CD diagnostics."
    )
    .with_examples(|| example(&crate::panel_dependence(&causal::fe_fit()?)?)),
    finstack_quant_core::schema_artifact!(
        QuantileSpec,
        "econ",
        "quantile_spec",
        Input,
        "Conditional quantiles, design labels and optional pairs bootstrap settings."
    )
    .with_examples(|| example(&regression::quantile_spec())),
    finstack_quant_core::schema_artifact!(
        QuantileFit,
        "econ",
        "quantile_fit",
        Output,
        "Conditional quantile coefficients, fitted values and solver diagnostics."
    )
    .with_examples(|| example(&regression::quantile_fit()?)),
    finstack_quant_core::schema_artifact!(
        QuantilePrediction,
        "econ",
        "quantile_prediction",
        Output,
        "Predictions in quantile order with adjacent crossing count."
    )
    .with_examples(|| example(&crate::predict_quantile(&regression::quantile_fit()?, &[], &[])?)),
    finstack_quant_core::schema_artifact!(
        RobustSpec,
        "econ",
        "robust_spec",
        Input,
        "Huber regression design, iteration controls and optional pairs bootstrap settings."
    )
    .with_examples(|| example(&regression::robust_spec())),
    finstack_quant_core::schema_artifact!(
        RobustFit,
        "econ",
        "robust_fit",
        Output,
        "Huber coefficients, final observation weights, residual scale and optional uncertainty."
    )
    .with_examples(|| example(&regression::robust_fit()?)),
    finstack_quant_core::schema_artifact!(
        PcaSpec,
        "econ",
        "pca_spec",
        Input,
        "Series order, scaling and principal component selection."
    )
    .with_examples(|| example(&regression::pca_spec())),
    finstack_quant_core::schema_artifact!(
        PcaFit,
        "econ",
        "pca_fit",
        Output,
        "Training means and scales, loadings, scores, residuals and retained variance."
    )
    .with_examples(|| example(&regression::pca_fit()?)),
    finstack_quant_core::schema_artifact!(
        FeSpec,
        "econ",
        "fe_spec",
        Input,
        "Panel keys, fixed effects and inference choices for a within regression."
    )
    .with_examples(|| example(&causal::fe_spec())),
    finstack_quant_core::schema_artifact!(
        FeFit,
        "econ",
        "fe_fit",
        Output,
        "Fixed-effects estimates, covariance and panel support diagnostics."
    )
    .with_examples(|| example(&causal::fe_fit()?)),
    finstack_quant_core::schema_artifact!(
        IvSpec,
        "econ",
        "iv_spec",
        Input,
        "Instrumental-variable specification and inference choices."
    )
    .with_examples(|| example(&causal::iv_spec())),
    finstack_quant_core::schema_artifact!(
        IvFit,
        "econ",
        "iv_fit",
        Output,
        "Instrumental-variable estimates, covariance and first-stage diagnostics."
    )
    .with_examples(|| example(&causal::iv_fit()?)),
    finstack_quant_core::schema_artifact!(
        ArTest,
        "econ",
        "ar_test",
        Output,
        "Anderson-Rubin test result for a specified structural effect."
    )
    .with_examples(|| example(&causal::ar_test()?)),
    finstack_quant_core::schema_artifact!(
        DidSpec,
        "econ",
        "did_spec",
        Input,
        "Staggered-adoption panel specification and support rules."
    )
    .with_examples(|| example(&causal::did_spec())),
    finstack_quant_core::schema_artifact!(
        DidFit,
        "econ",
        "did_fit",
        Output,
        "Cohort-time and event-time difference-in-differences estimates with support."
    )
    .with_examples(|| example(&causal::did_fit()?)),
    finstack_quant_core::schema_artifact!(
        RdSpec,
        "econ",
        "rd_spec",
        Input,
        "Regression-discontinuity cutoff, bandwidth and polynomial specification."
    )
    .with_examples(|| example(&causal::rd_spec())),
    finstack_quant_core::schema_artifact!(
        RdFit,
        "econ",
        "rd_fit",
        Output,
        "Regression-discontinuity estimates, uncertainty and local sample diagnostics."
    )
    .with_examples(|| example(&causal::rd_fit()?)),
    finstack_quant_core::schema_artifact!(
        VarSpec,
        "econ",
        "var_spec",
        Input,
        "Vector autoregression lag, deterministic terms and sample specification."
    )
    .with_examples(|| example(&series::var_spec())),
    finstack_quant_core::schema_artifact!(
        VarFit,
        "econ",
        "var_fit",
        Output,
        "Vector autoregression coefficients, covariance and stability diagnostics."
    )
    .with_examples(|| example(&series::var_fit()?)),
    finstack_quant_core::schema_artifact!(
        KalmanSpec,
        "econ",
        "kalman_spec",
        Input,
        "Linear Gaussian state-space model specification."
    )
    .with_examples(|| example(&series::kalman_spec())),
    finstack_quant_core::schema_artifact!(
        KalmanFit,
        "econ",
        "kalman_fit",
        Output,
        "State-space filtered and smoothed estimates with likelihood diagnostics."
    )
    .with_examples(|| example(&series::kalman_fit()?)),
    finstack_quant_core::schema_artifact!(
        IoSpec,
        "econ",
        "io_spec",
        Input,
        "Input-output system, final-demand and price model specification."
    )
    .with_examples(|| example(&macro_econ::io_spec())),
    finstack_quant_core::schema_artifact!(
        IoFit,
        "econ",
        "io_fit",
        Output,
        "Input-output quantities, prices and balance diagnostics."
    )
    .with_examples(|| example(&crate::leontief(&macro_econ::io_spec())?)),
    finstack_quant_core::schema_artifact!(
        EconomySpec,
        "econ",
        "economy_spec",
        Input,
        "Structural economy model specification."
    )
    .with_examples(|| example(&economy_spec())),
    finstack_quant_core::schema_artifact!(
        EquilibriumFit,
        "econ",
        "equilibrium_fit",
        Output,
        "Solved equilibrium values and convergence diagnostics."
    )
    .with_examples(|| example(&crate::equilibrium(&economy_spec())?)),
    finstack_quant_core::schema_artifact!(
        FoldsSpec,
        "econ",
        "folds_spec",
        Input,
        "Observation periods, outcome ends and publication dates on one ordinal grid, validation origins, holdout names and gap in periods."
    )
    .with_examples(|| example(&crate::regularization::folds_example())),
    finstack_quant_core::schema_artifact!(
        FoldsFit,
        "econ",
        "folds_fit",
        Output,
        "Original training and validation row positions and exclusions for each cutoff."
    )
    .with_examples(|| example(&crate::folds(&crate::regularization::folds_example())?)),
    finstack_quant_core::schema_artifact!(
        PenalizedSpec,
        "econ",
        "penalized_spec",
        Input,
        "Row-aligned predictors and outcomes, fold settings, mixing fraction from zero for ridge to one for lasso, penalties and training-only imputation choice."
    )
    .with_examples(|| example(&crate::regularization::penalized_example())),
    finstack_quant_core::schema_artifact!(
        PenalizedFit,
        "econ",
        "penalized_fit",
        Output,
        "Validation errors and a refitted model with original-unit coefficients and training transformations."
    )
    .with_examples(|| example(&crate::penalized(&crate::regularization::penalized_example())?)),
    finstack_quant_core::schema_artifact!(
        PredictPenalizedSpec,
        "econ",
        "predict_penalized_spec",
        Input,
        "Saved model, matching column names and new rows in training units. Missing cells require fitted imputation."
    )
    .with_examples(|| example(&crate::regularization::predict_penalized_example())),
    finstack_quant_core::schema_artifact!(
        PredictPenalizedFit,
        "econ",
        "predict_penalized_fit",
        Output,
        "Predictions in response units in input order."
    )
    .with_examples(|| example(&crate::predict_penalized(&crate::regularization::predict_penalized_example())?)),
    finstack_quant_core::schema_artifact!(
        MixedEffectsSpec,
        "econ",
        "mixed_effects_spec",
        Input,
        "Aligned outcomes, predictor rows, issuer identities and sector labels. Keep each column in consistent units."
    )
    .with_examples(|| example(&crate::hierarchical::mixed_effects_example())),
    finstack_quant_core::schema_artifact!(
        MixedEffectsFit,
        "econ",
        "mixed_effects_fit",
        Output,
        "Fixed slopes, estimated variance components and shrunken issuer effects."
    )
    .with_examples(|| example(&crate::mixed_effects(&crate::hierarchical::mixed_effects_example())?)),
    finstack_quant_core::schema_artifact!(
        PredictMixedSpec,
        "econ",
        "predict_mixed_spec",
        Input,
        "Fitted mixed model, one predictor row in training order, issuer name and represented sector."
    )
    .with_examples(|| example(&crate::hierarchical::predict_mixed_example()?)),
    finstack_quant_core::schema_artifact!(
        PredictMixedFit,
        "econ",
        "predict_mixed_fit",
        Output,
        "Predicted levels in outcome units and evidence of the issuer effect used."
    )
    .with_examples(|| example(&crate::predict_mixed(&crate::hierarchical::predict_mixed_example()?)?)),
    finstack_quant_core::schema_artifact!(
        DynamicPanelSpec,
        "econ",
        "dynamic_panel_spec",
        Input,
        "Issuer and period keys, outcomes, regressors, instrument lag bounds and estimation settings. Gaps remain missing."
    )
    .with_examples(|| example(&crate::dynamic_panel::dynamic_panel_example())),
    finstack_quant_core::schema_artifact!(
        DynamicPanelFit,
        "econ",
        "dynamic_panel_fit",
        Output,
        "Lag and driver slopes, instrument counts, sampling covariance and specification tests."
    )
    .with_examples(|| example(&crate::dynamic_panel(&crate::dynamic_panel::dynamic_panel_example())?)),
    finstack_quant_core::schema_artifact!(
        EncompassingSpec,
        "econ",
        "encompassing_spec",
        Input,
        "Frozen forecasts, matched release history and named models on a common quarterly or monthly schedule."
    )
    .with_examples(|| example(&crate::calibration::encompassing_example())),
    finstack_quant_core::schema_artifact!(
        EncompassingFit,
        "econ",
        "encompassing_fit",
        Output,
        "Directional regression estimates and evidence for each matched sample. Unverified depths suppress inference."
    )
    .with_examples(|| example(&crate::encompassing(&crate::calibration::encompassing_example())?)),
    finstack_quant_core::schema_artifact!(
        ModelConfidenceSetSpec,
        "econ",
        "model_confidence_set_spec",
        Input,
        "Named forecasts, outcomes, confidence level and block bootstrap settings. Block lengths count consecutive origins."
    )
    .with_examples(|| example(&crate::calibration::model_confidence_set_example())),
    finstack_quant_core::schema_artifact!(
        ModelConfidenceSetFit,
        "econ",
        "model_confidence_set_fit",
        Output,
        "Model elimination sequence and retained competitors on matched dates, or reasons the test is unavailable."
    )
    .with_examples(|| example(&crate::model_confidence_set(&crate::calibration::model_confidence_set_example())?)),
    finstack_quant_core::schema_artifact!(
        RecalibrateSpec,
        "econ",
        "recalibrate_spec",
        Input,
        "A forecast archive for one model, current schedule identifier, comparable month masks and lags, window and minimum sample sizes."
    )
    .with_examples(|| example(&crate::calibration::recalibrate_example())),
    finstack_quant_core::schema_artifact!(
        RecalibrateFit,
        "econ",
        "recalibrate_fit",
        Output,
        "Original and calibrated intervals in outcome units with support counts and missing-result reasons."
    )
    .with_examples(|| example(&crate::recalibrate(&crate::calibration::recalibrate_example())?)),
    finstack_quant_core::schema_artifact!(
        LocalProjectionSpec,
        "econ",
        "local_projection_spec",
        Input,
        "Dated observations, shock and outcome units, lags, horizons and inference settings. Supply each current state. The estimator uses the preceding period."
    )
    .with_examples(|| example(&crate::projection::local_projection_example())),
    finstack_quant_core::schema_artifact!(
        PanelProjectionSpec,
        "econ",
        "panel_projection_spec",
        Input,
        "Labelled panel observations on a common period grid, shocks, controls and projection settings."
    )
    .with_examples(|| example(&crate::projection::panel_projection_example())),
    finstack_quant_core::schema_artifact!(
        ProjectionFit,
        "econ",
        "projection_fit",
        Output,
        "Responses in outcome units per shock unit and dependence-aware inference by horizon."
    )
    .with_examples(|| {
        let mut fits = example(&crate::local_projection(&crate::projection::local_projection_example())?)?;
        fits.extend(example(&crate::panel_projection(&crate::projection::panel_projection_example())?)?);
        Ok(fits)
    }),
    finstack_quant_core::schema_artifact!(
        EcmSpec,
        "econ",
        "ecm_spec",
        Input,
        "Aligned chronological levels, deterministic terms, lag settings and forecast inputs in original units."
    )
    .with_examples(|| example(&crate::correction::ecm_example())),
    finstack_quant_core::schema_artifact!(
        EcmFit,
        "econ",
        "ecm_fit",
        Output,
        "Equilibrium residuals, adjustment speed and short-run responses with forecast evidence."
    )
    .with_examples(|| example(&crate::ecm(&crate::correction::ecm_example())?)),
    finstack_quant_core::schema_artifact!(
        VecmSpec,
        "econ",
        "vecm_spec",
        Input,
        "Consecutive labelled series in levels, lag order, cointegrating rank and forecast horizon in periods."
    )
    .with_examples(|| example(&crate::correction::vecm_example())),
    finstack_quant_core::schema_artifact!(
        VecmFit,
        "econ",
        "vecm_fit",
        Output,
        "Cointegrating relations, adjustment coefficients, short-run dynamics and level forecasts."
    )
    .with_examples(|| example(&crate::vecm(&crate::correction::vecm_example())?)),
    finstack_quant_core::schema_artifact!(
        BvarSpec,
        "econ",
        "bvar_spec",
        Input,
        "Observation-major series, lag and prior settings, training scales, predictive horizon, seed and draw count."
    )
    .with_examples(|| example(&crate::bayesian::bvar_example())),
    finstack_quant_core::schema_artifact!(
        BvarFit,
        "econ",
        "bvar_fit",
        Output,
        "Posterior estimates, predictive draws and quantiles in series units, stability counts and optional holdout scores."
    )
    .with_examples(|| example(&crate::bvar(&crate::bayesian::bvar_example())?)),
    finstack_quant_core::schema_artifact!(
        EvaluateSignalsSpec,
        "econ",
        "evaluate_signals_spec",
        Input,
        "Dated security signals and decimal returns, benchmark and exit information, and holding horizons in periods."
    )
    .with_examples(|| example(&crate::signal_evaluation::evaluate_signals_example())),
    finstack_quant_core::schema_artifact!(
        EvaluateSignalsFit,
        "econ",
        "evaluate_signals_fit",
        Output,
        "Correlations, bucket returns and slopes by horizon. Terminal proceeds earn cash after exit. Arithmetic excess returns can fall below -1."
    )
    .with_examples(|| example(&crate::evaluate_signals(&crate::signal_evaluation::evaluate_signals_example())?)),
    finstack_quant_core::schema_artifact!(
        RegimeSpec,
        "econ",
        "regime_spec",
        Input,
        "Chronological response levels, explanatory rows and autoregressive settings on a common time grid."
    )
    .with_examples(|| example(&crate::switching::regime_example())),
    finstack_quant_core::schema_artifact!(
        RegimeFit,
        "econ",
        "regime_fit",
        Output,
        "State estimates, transition probabilities and separate filtered and retrospective probabilities."
    )
    .with_examples(|| example(&crate::regime(&crate::switching::regime_example())?)),
    finstack_quant_core::schema_artifact!(
        ThresholdSpec,
        "econ",
        "threshold_spec",
        Input,
        "Ordered outcomes and threshold design, with lag and trimming constraints to preserve regime support."
    )
    .with_examples(|| example(&crate::switching::threshold_example())),
    finstack_quant_core::schema_artifact!(
        ThresholdFit,
        "econ",
        "threshold_fit",
        Output,
        "Selected threshold, regime coefficients and fit diagnostics."
    )
    .with_examples(|| example(&crate::threshold(&crate::switching::threshold_example())?)),
    finstack_quant_core::schema_artifact!(
        DynamicRegressionSpec,
        "econ",
        "dynamic_regression_spec",
        Input,
        "Ordered responses and observation-specific predictor rows with state and variance settings."
    )
    .with_examples(|| {
        let mut specs = example(&crate::switching::dynamic_regression_example())?;
        specs.extend(example(&crate::switching::fitted_regression_example())?);
        Ok(specs)
    }),
    finstack_quant_core::schema_artifact!(
        DynamicRegressionFit,
        "econ",
        "dynamic_regression_fit",
        Output,
        "Filtered and smoothed exposure estimates and prediction uncertainty."
    )
    .with_examples(|| {
        let mut fits = example(&crate::dynamic_regression(&crate::switching::dynamic_regression_example())?)?;
        fits.extend(example(&crate::dynamic_regression(&crate::switching::fitted_regression_example())?)?);
        Ok(fits)
    }),
    finstack_quant_core::schema_artifact!(
        DynamicFactorSpec,
        "econ",
        "dynamic_factor_spec",
        Input,
        "Series names, measurement rules, release dates, month ordinals, cutoff, factor count and convergence controls."
    )
    .with_examples(|| example(&crate::factors::dynamic_factor_example())),
    finstack_quant_core::schema_artifact!(
        DynamicFactorFit,
        "econ",
        "dynamic_factor_fit",
        Output,
        "Fitted loadings, factor dynamics and states using the selected vintage."
    )
    .with_examples(|| example(&crate::dynamic_factor(&crate::factors::dynamic_factor_example())?)),
    finstack_quant_core::schema_artifact!(
        FactorNowcastSpec,
        "econ",
        "factor_nowcast_spec",
        Input,
        "Mixed-frequency factor specification, target series name and target month ordinal. Quarter ends use month three of the quarter."
    )
    .with_examples(|| example(&crate::factors::factor_nowcast_example())),
    finstack_quant_core::schema_artifact!(
        FactorNowcastFit,
        "econ",
        "factor_nowcast_fit",
        Output,
        "Target estimate and conditional variance in original and squared units with release evidence."
    )
    .with_examples(|| example(&crate::factor_nowcast(&crate::factors::factor_nowcast_example())?)),
    finstack_quant_core::schema_artifact!(
        NewsSpec,
        "econ",
        "news_spec",
        Input,
        "Target nowcast request and earlier information cutoff in the same release calendar."
    )
    .with_examples(|| example(&crate::factors::news_example())),
    finstack_quant_core::schema_artifact!(
        NewsFit,
        "econ",
        "news_fit",
        Output,
        "Changes attributable to historical revisions, incoming observations and model refitting in target units."
    )
    .with_examples(|| example(&crate::news(&crate::factors::news_example())?)),
    finstack_quant_core::schema_artifact!(
        DccSpec,
        "econ",
        "dcc_spec",
        Input,
        "Aligned decimal return series, marginal volatility specifications, correlation model and horizon in observation periods."
    )
    .with_examples(|| example(&crate::correlation::dcc_example())),
    finstack_quant_core::schema_artifact!(
        DccFit,
        "econ",
        "dcc_fit",
        Output,
        "Conditional correlations and covariance forecasts in squared return units with fit diagnostics."
    )
    .with_examples(|| example(&crate::dcc(&crate::correlation::dcc_example())?)),
    finstack_quant_core::schema_artifact!(
        BreaksSpec,
        "econ",
        "breaks_spec",
        Input,
        "Chronological responses and design rows, minimum segment support and bootstrap settings for the trimmed scan."
    )
    .with_examples(|| example(&crate::structural_change::breaks_example())),
    finstack_quant_core::schema_artifact!(
        BreaksFit,
        "econ",
        "breaks_fit",
        Output,
        "Estimated change locations, segment fits and search-adjusted evidence."
    )
    .with_examples(|| example(&crate::breaks(&crate::structural_change::breaks_example())?)),
    finstack_quant_core::schema_artifact!(
        NardlSpec,
        "econ",
        "nardl_spec",
        Input,
        "Ordered outcome and predictor levels with autoregressive and distributed lag orders measured in periods."
    )
    .with_examples(|| example(&crate::structural_change::nardl_example())),
    finstack_quant_core::schema_artifact!(
        NardlFit,
        "econ",
        "nardl_fit",
        Output,
        "Signed response paths, symmetry tests and supported long-run effects in outcome units per driver unit."
    )
    .with_examples(|| example(&crate::nardl(&crate::structural_change::nardl_example())?)),
    finstack_quant_core::schema_artifact!(
        SurvivalSpec,
        "econ",
        "survival_spec",
        Input,
        "Dated risk histories with observed exit causes and censoring. Use one time grid and one risk population."
    )
    .with_examples(|| example(&crate::survival::survival_example())),
    finstack_quant_core::schema_artifact!(
        SurvivalFit,
        "econ",
        "survival_fit",
        Output,
        "Risk counts, survival and cause-specific cumulative probabilities by period."
    )
    .with_examples(|| example(&crate::survival(&crate::survival::survival_example())?)),
    finstack_quant_core::schema_artifact!(
        CompetingRisksSpec,
        "econ",
        "competing_risks_spec",
        Input,
        "At-risk observations, outcome causes and predictors available at the start of each period. Keep borrower and facility histories separate."
    )
    .with_examples(|| example(&crate::survival::competing_risks_example())),
    finstack_quant_core::schema_artifact!(
        CompetingRisksFit,
        "econ",
        "competing_risks_fit",
        Output,
        "Multinomial hazard coefficients and estimation diagnostics relative to continued exposure."
    )
    .with_examples(|| example(&crate::competing_risks(&crate::survival::competing_risks_example())?)),
    finstack_quant_core::schema_artifact!(
        PredictSurvivalSpec,
        "econ",
        "predict_survival_spec",
        Input,
        "A fitted hazard model and ordered scenario predictors in training units for each projection period."
    )
    .with_examples(|| example(&crate::survival::predict_survival_example())),
    finstack_quant_core::schema_artifact!(
        PredictSurvivalFit,
        "econ",
        "predict_survival_fit",
        Output,
        "Conditional exit probabilities, survival and cumulative incidence for each cause."
    )
    .with_examples(|| example(&crate::predict_survival(&crate::survival::predict_survival_example())?)),
    finstack_quant_core::schema_artifact!(
        FacilityPathSpec,
        "econ",
        "facility_path_spec",
        Input,
        "Opening loan and matched borrower default and survivor-only loan exit paths in quarterly probabilities."
    )
    .with_examples(|| example(&crate::survival::facility_path_example())),
    finstack_quant_core::schema_artifact!(
        FacilityPathFit,
        "econ",
        "facility_path_fit",
        Output,
        "Joint facility survival and cumulative default, maturity, refinancing and prepayment probabilities."
    )
    .with_examples(|| example(&crate::facility_path(&crate::survival::facility_path_example())?)),
    finstack_quant_core::schema_artifact!(
        EvaluateSurvivalSpec,
        "econ",
        "evaluate_survival_spec",
        Input,
        "Dated probability forecasts and follow-up through the scoring cutoff with issuer identifiers for repeated observations."
    )
    .with_examples(|| example(&crate::survival::evaluate_survival_example())),
    finstack_quant_core::schema_artifact!(
        EvaluateSurvivalFit,
        "econ",
        "evaluate_survival_fit",
        Output,
        "Horizon-specific calibration and discrimination with censoring and support diagnostics."
    )
    .with_examples(|| example(&crate::evaluate_survival(&crate::survival::evaluate_survival_example())?)),
    finstack_quant_core::schema_artifact!(
        EventStudySpec,
        "econ",
        "event_study_spec",
        Input,
        "Ordered trading sessions, aligned decimal market and issuer returns, announcement dates and estimation and event windows in sessions."
    )
    .with_examples(|| example(&crate::returns::event_study_example())),
    finstack_quant_core::schema_artifact!(
        EventStudyFit,
        "econ",
        "event_study_fit",
        Output,
        "Event returns, cumulative abnormal returns and uncertainty with overlap diagnostics."
    )
    .with_examples(|| example(&crate::event_study(&crate::returns::event_study_example())?)),
    finstack_quant_core::schema_artifact!(
        PredictiveSpec,
        "econ",
        "predictive_spec",
        Input,
        "N additive decimal returns, N+1 consecutive predictor rows, holding horizon in periods and zero-based first_forecast origin. Use log returns for multi-period growth."
    )
    .with_examples(|| example(&crate::returns::predictive_example())),
    finstack_quant_core::schema_artifact!(
        PredictiveFit,
        "econ",
        "predictive_fit",
        Output,
        "IVX estimates and inference, rolling forecast errors and performance relative to the historical mean."
    )
    .with_examples(|| example(&crate::predictive(&crate::returns::predictive_example())?)),
    finstack_quant_core::schema_artifact!(
        MigrationSpec,
        "econ",
        "migration_spec",
        Input,
        "Borrower observations, surviving grades ordered best to worst, starting grades, predictors and training cutoff."
    )
    .with_examples(|| example(&crate::migration::migration_example())),
    finstack_quant_core::schema_artifact!(
        MigrationFit,
        "econ",
        "migration_fit",
        Output,
        "Ordered probit slopes, grade thresholds and estimation evidence."
    )
    .with_examples(|| example(&crate::migration(&crate::migration::migration_example())?)),
    finstack_quant_core::schema_artifact!(
        PredictMigrationSpec,
        "econ",
        "predict_migration_spec",
        Input,
        "Fitted grade model and future paths with matching borrower population and default probabilities in decimal units."
    )
    .with_examples(|| example(&crate::migration::predict_migration_example())),
    finstack_quant_core::schema_artifact!(
        PredictMigrationFit,
        "econ",
        "predict_migration_fit",
        Output,
        "Transition probabilities by horizon including default."
    )
    .with_examples(|| example(&crate::predict_migration(&crate::migration::predict_migration_example())?)),
    finstack_quant_core::schema_artifact!(
        EvaluateMigrationSpec,
        "econ",
        "evaluate_migration_spec",
        Input,
        "Grade distributions, observed transitions and issuer identifiers on the same ordered rating scale."
    )
    .with_examples(|| example(&crate::migration::evaluate_migration_example())),
    finstack_quant_core::schema_artifact!(
        EvaluateMigrationFit,
        "econ",
        "evaluate_migration_fit",
        Output,
        "Transition counts, probabilistic scores and calibration diagnostics."
    )
    .with_examples(|| example(&crate::evaluate_migration(&crate::migration::evaluate_migration_example())?)),
];
