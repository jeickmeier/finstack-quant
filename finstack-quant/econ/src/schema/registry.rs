//! Schema registry for the econometrics crate.
//!
//! Root request and result types exchanged with hosts are registered here.
//! Nested types such as `BootstrapSpec` and `Covariance` are emitted as `$defs`.
//! The `gen_econ_schemas` binary writes one JSON Schema per entry.

use finstack_quant_core::schema::{SchemaArtifact, example};

use super::{causal, finance, forecast, macro_econ, regression, series};

use crate::LocalProjectionSpec;
use crate::{
    AdfSpec, AdfTest, ArchLmSpec, ArchLmTest, ArdlFit, ArdlPrediction, ArdlPredictionSpec,
    ArdlSimulation, ArdlSimulationSpec, ArdlSpec, ArimaFit, ArimaSpec, BalanceFit, BalanceSpec,
    BellmanFit, BellmanSpec, ChowTest, CombinationResult, CombinationSpec, ConditionalVarFit,
    ConditionalVarSpec, CorrelogramFit, CorrelogramSpec, Covariance, CusumTest, DecompositionFit,
    DecompositionSpec, DeflatedSharpe, DeflatedSharpeSpec, DidFit, DidSpec, DistributionFit,
    DistributionSpec, DriverSpliceSpec, EconomySpec, EngleGrangerSpec, EngleGrangerTest,
    EquilibriumFit, EventEvaluation, EventEvaluationSpec, ExplanationSpec, FamaMacBethFit,
    FamaMacBethSpec, FeFit, FeSpec, ForecastEvaluation, ForecastEvaluationSpec,
    ForecastExplanation, ForwardReturns, ForwardSpec, GarchFit, GarchSpec, GmmFit, GmmSpec,
    HalfLifeInterval, HalfLifeSpec, HurstFit, InstrumentTest, IoFit, IoSpec, IvFit, IvSpec,
    JohansenSpec, JohansenTest, JointMetricSpec, JointMetricTest, KalmanFit, KalmanSpec, KpssSpec,
    KpssTest, LagSelection, LinearFit, LinearSpec, LogitFit, LogitSpec, MeanReversion, MetricSpec,
    MetricTest, NowcastFit, NowcastSpec, OuFit, PanelDependence, PcaFit, PcaSpec, Prediction,
    QuantileFit, QuantilePrediction, QuantileSpec, RdFit, RdSpec, ReversionReport, ReversionSpec,
    RiskBacktest, RiskReplay, RiskReplaySpec, RiskSpec, RobustFit, RobustSpec, RollingFit,
    RollingSpec, Sample, SampleSpec, SelectionSpec, SelectionTest, SharpeSpec, SharpeTest,
    SignalSpec, SignalStudy, SpreadStudy, SpreadStudySpec, VarFit, VarSpec, VarianceRatioTest,
    VolatilityForecast, VolatilitySpec, WaldSpec, WaldTest, evaluation::events::event_example,
    evaluation::forecast::evaluation_example, forecast::attribution::explanation_example,
    panel::sample::sample_example,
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

macro_rules! econ_schema {
    ($ty:ident, $name:literal, $kind:ident, $doc:literal, $example:expr $(,)?) => {
        finstack_quant_core::schema_artifact!($ty, "econ", $name, $kind, $doc)
            .with_examples(|| example(&$example))
    };
}

/// The crate's complete schema registry.
pub const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        AdfSpec,
        "adf_spec",
        Input,
        "Lagged differences and deterministic terms for a Dickey–Fuller test.",
        series::adf_spec()
    ),
    econ_schema!(
        AdfTest,
        "adf_test",
        Output,
        "Unit-root statistic, asymptotic probability and finite-sample critical values.",
        crate::adf(&series::SPREAD, &series::adf_spec())?
    ),
    econ_schema!(
        ArchLmSpec,
        "arch_lm_spec",
        Input,
        "Lag count and fitted degrees of freedom for the ARCH diagnostic.",
        finance::arch_spec()
    ),
    econ_schema!(
        ArchLmTest,
        "arch_lm_test",
        Output,
        "Test for predictable conditional variance using lagged squared residuals.",
        crate::arch_lm(&finance::RESIDUALS, &finance::arch_spec())?
    ),
    econ_schema!(
        ArdlFit,
        "ardl_fit",
        Output,
        "Selected stationary ARDL equation, common-sample scores and residual history.",
        forecast::ardl_fit()?
    ),
    econ_schema!(
        ArdlPrediction,
        "ardl_prediction",
        Output,
        "Deterministic conditional mean path from a frozen ARDL equation.",
        forecast::ardl_prediction()?
    ),
    econ_schema!(
        ArdlPredictionSpec,
        "ardl_prediction_spec",
        Input,
        "Outcome history, projected driver rows and terminal fiscal quarter for ARDL recursion.",
        forecast::ardl_prediction_spec()
    ),
    econ_schema!(
        ArdlSimulation,
        "ardl_simulation",
        Output,
        "Simulated ARDL quantile summaries, failure diagnostics and residual dependence.",
        forecast::ardl_simulation()?
    ),
    econ_schema!(
        ArdlSimulationSpec,
        "ardl_simulation_spec",
        Input,
        "Frozen ARDL equation, joint macro path, historical drivers and Monte Carlo settings.",
        forecast::ardl_simulation_spec()?
    ),
    econ_schema!(
        ArdlSpec,
        "ardl_spec",
        Input,
        "Autoregressive distributed lag candidate grid, seasonality and estimation start.",
        forecast::ardl_spec()
    ),
    econ_schema!(
        ArimaFit,
        "arima_fit",
        Output,
        "Conditional estimates, root diagnostics and forecasts in original units.",
        series::arima_fit()?
    ),
    econ_schema!(
        ArimaSpec,
        "arima_spec",
        Input,
        "Orders, conditional fitting policy and prediction horizon for ARIMA.",
        series::arima_spec()
    ),
    econ_schema!(
        BalanceFit,
        "balance_fit",
        Output,
        "Balanced flows, scaling and convergence diagnostics.",
        crate::balance(&macro_econ::balance_spec())?
    ),
    econ_schema!(
        BalanceSpec,
        "balance_spec",
        Input,
        "Labelled transaction table, target margins and balancing method.",
        macro_econ::balance_spec()
    ),
    econ_schema!(
        BellmanFit,
        "bellman_fit",
        Output,
        "Discounted values, optimal decisions and a Bellman residual.",
        crate::bellman(&macro_econ::bellman_spec())?
    ),
    econ_schema!(
        BellmanSpec,
        "bellman_spec",
        Input,
        "State and action labels, transition probabilities, rewards and discount factor.",
        macro_econ::bellman_spec()
    ),
    econ_schema!(
        ChowTest,
        "chow_test",
        Output,
        "Classical test of regression stability across a specified split.",
        crate::chow_test(
            &finance::X,
            &finance::Y,
            4,
            &LinearSpec {
                covariance: Covariance::Classical,
                ..regression::linear_spec()
            },
        )?
    ),
    econ_schema!(
        CombinationResult,
        "combination_result",
        Output,
        "Estimated model weights together with combined point and mixture forecasts.",
        forecast::combination_result()?
    ),
    econ_schema!(
        CombinationSpec,
        "combination_spec",
        Input,
        "Combination weighting rule, matured history, current point predictions and draws.",
        forecast::combination_spec()
    ),
    econ_schema!(
        ConditionalVarFit,
        "conditional_var_fit",
        Output,
        "Baseline and scenario-conditioned joint quarterly VAR moment paths.",
        forecast::conditional_var_fit()?
    ),
    econ_schema!(
        ConditionalVarSpec,
        "conditional_var_spec",
        Input,
        "Released macro history, optional bridge moments and driver scenario restrictions.",
        forecast::conditional_var_spec()
    ),
    econ_schema!(
        CorrelogramFit,
        "correlogram_fit",
        Output,
        "Pair counts, autocorrelations, serial-dependence test and long-run covariance.",
        series::correlogram_fit()?
    ),
    econ_schema!(
        CorrelogramSpec,
        "correlogram_spec",
        Input,
        "Period alignment, dependence lags and long-run covariance options.",
        series::correlogram_spec()
    ),
    econ_schema!(
        CusumTest,
        "cusum_test",
        Output,
        "Stability test from cumulative regression residuals.",
        crate::cusum_test(&regression::linear_fit()?)?
    ),
    econ_schema!(
        DecompositionFit,
        "decomposition_fit",
        Output,
        "Contribution of technology and demand to the change in output.",
        crate::decompose(&macro_econ::decomposition_spec())?
    ),
    econ_schema!(
        DecompositionSpec,
        "decomposition_spec",
        Input,
        "Matched sector accounts and structural decomposition choices.",
        macro_econ::decomposition_spec()
    ),
    econ_schema!(
        DeflatedSharpe,
        "deflated_sharpe",
        Output,
        "Selection-adjusted evidence for a strategy’s Sharpe ratio.",
        crate::deflated_sharpe(&finance::RETURNS, &finance::deflated_spec())?
    ),
    econ_schema!(
        DeflatedSharpeSpec,
        "deflated_sharpe_spec",
        Input,
        "Effective independent trial count and dispersion of trial Sharpe ratios.",
        finance::deflated_spec()
    ),
    econ_schema!(
        DidFit,
        "did_fit",
        Output,
        "Cohort-time and event-time difference-in-differences estimates with support.",
        causal::did_fit()?
    ),
    econ_schema!(
        DidSpec,
        "did_spec",
        Input,
        "Staggered-adoption panel specification and support rules.",
        causal::did_spec()
    ),
    econ_schema!(
        DistributionFit,
        "distribution_fit",
        Output,
        "Estimated distribution, model selection criteria and fit diagnostics.",
        crate::distribution_fit(&finance::RESIDUALS, &finance::distribution_spec())?
    ),
    econ_schema!(
        DistributionSpec,
        "distribution_spec",
        Input,
        "Return distribution and simulation settings for fitted-distribution tests.",
        finance::distribution_spec()
    ),
    econ_schema!(
        DriverSpliceSpec,
        "driver_splice_spec",
        Input,
        "Released driver rows, one macro path and the last quarter to splice through.",
        forecast::driver_splice_spec()?
    ),
    econ_schema!(
        EconomySpec,
        "economy_spec",
        Input,
        "Structural economy model specification.",
        macro_econ::economy_spec()
    ),
    econ_schema!(
        EngleGrangerSpec,
        "engle_granger_spec",
        Input,
        "Deterministic terms and lag order for a two-series residual unit-root test.",
        finance::engle_granger_spec()
    ),
    econ_schema!(
        EngleGrangerTest,
        "engle_granger_test",
        Output,
        "Hedge coefficients, residuals and Engle–Granger cointegration test.",
        crate::engle_granger(
            &finance::LEG_A,
            &finance::LEG_B,
            &finance::engle_granger_spec(),
        )?
    ),
    econ_schema!(
        EquilibriumFit,
        "equilibrium_fit",
        Output,
        "Solved equilibrium values and convergence diagnostics.",
        crate::equilibrium(&macro_econ::economy_spec())?
    ),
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
    econ_schema!(
        EventEvaluation,
        "event_evaluation",
        Output,
        "Event calibration, ranking and decision outcomes on a frozen review sample.",
        crate::evaluate_events(&event_example())?
    ),
    econ_schema!(
        EventEvaluationSpec,
        "event_evaluation_spec",
        Input,
        "Dated probability forecasts, observed events, policy flags and review capacity.",
        event_example()
    ),
    econ_schema!(
        ExplanationSpec,
        "explanation_spec",
        Input,
        "Frozen component forecasts, update contributions, weights and realized releases.",
        explanation_example()
    ),
    econ_schema!(
        FamaMacBethFit,
        "fama_macbeth_fit",
        Output,
        "Cross-sectional coefficient histories, average risk premia and joint covariance.",
        crate::fama_macbeth(&finance::panel()?, &finance::fama_macbeth_spec())?
    ),
    econ_schema!(
        FamaMacBethSpec,
        "fama_macbeth_spec",
        Input,
        "Bandwidth and confidence level for two-pass cross-sectional inference.",
        finance::fama_macbeth_spec()
    ),
    econ_schema!(
        FeFit,
        "fe_fit",
        Output,
        "Fixed-effects estimates, covariance and panel support diagnostics.",
        causal::fe_fit()?
    ),
    econ_schema!(
        FeSpec,
        "fe_spec",
        Input,
        "Panel keys, fixed effects and inference choices for a within regression.",
        causal::fe_spec()
    ),
    econ_schema!(
        ForecastEvaluation,
        "forecast_evaluation",
        Output,
        "Matched forecasts, exclusions, point and distributional scores and paired accuracy tests.",
        crate::evaluate_forecasts(&evaluation_example())?
    ),
    econ_schema!(
        ForecastEvaluationSpec,
        "forecast_evaluation_spec",
        Input,
        "Expected forecast schedule, submissions, releases and scoring policy.",
        evaluation_example()
    ),
    econ_schema!(
        ForecastExplanation,
        "forecast_explanation",
        Output,
        "Reconciliation of forecast changes and errors against first and revised outcomes.",
        crate::explain_forecast(&explanation_example())?
    ),
    econ_schema!(
        ForwardReturns,
        "forward_returns",
        Output,
        "Aligned signal observations and realized forward returns by entity, period and delay.",
        finance::panel()?
    ),
    econ_schema!(
        ForwardSpec,
        "forward_spec",
        Input,
        "Dated signal vintages, returns, execution delays and holding horizon.",
        finance::forward_spec()
    ),
    econ_schema!(
        GarchFit,
        "garch_fit",
        Output,
        "Fitted conditional volatility model with residuals and estimation diagnostics.",
        finance::garch_fit()?
    ),
    econ_schema!(
        GarchSpec,
        "garch_spec",
        Input,
        "Conditional variance model, innovation distribution and mean specification.",
        GarchSpec::default()
    ),
    econ_schema!(
        GmmFit,
        "gmm_fit",
        Output,
        "Linear moment estimates with covariance and overidentification diagnostics.",
        causal::gmm_fit()?
    ),
    econ_schema!(
        GmmSpec,
        "gmm_spec",
        Input,
        "Regressor and instrument labels, intercept and moment weighting method.",
        causal::gmm_spec()
    ),
    econ_schema!(
        HalfLifeInterval,
        "half_life_interval",
        Output,
        "Persistence confidence set and estimated bounds on shock half-life.",
        crate::half_life_interval(&series::SPREAD, &finance::half_life_spec())?
    ),
    econ_schema!(
        HalfLifeSpec,
        "half_life_spec",
        Input,
        "Seed, replication count and coverage for autoregressive grid inference.",
        finance::half_life_spec()
    ),
    econ_schema!(
        HurstFit,
        "hurst_fit",
        Output,
        "Hurst exponent and dispersion of changes by lag.",
        crate::hurst(&series::SPREAD, 4)?
    ),
    econ_schema!(
        InstrumentTest,
        "instrument_test",
        Output,
        "Excluded-instrument Wald or F test for first-stage relevance or Anderson–Rubin inference.",
        causal::instrument_test()?
    ),
    econ_schema!(
        IoFit,
        "io_fit",
        Output,
        "Input-output quantities, prices and balance diagnostics.",
        crate::leontief(&macro_econ::io_spec())?
    ),
    econ_schema!(
        IoSpec,
        "io_spec",
        Input,
        "Input-output system, final-demand and price model specification.",
        macro_econ::io_spec()
    ),
    econ_schema!(
        IvFit,
        "iv_fit",
        Output,
        "Instrumental-variable estimates, covariance and first-stage diagnostics.",
        causal::iv_fit()?
    ),
    econ_schema!(
        IvSpec,
        "iv_spec",
        Input,
        "Instrumental-variable specification and inference choices.",
        causal::iv_spec()
    ),
    econ_schema!(
        JohansenSpec,
        "johansen_spec",
        Input,
        "Series labels, VAR order and deterministic terms for a cointegration rank test.",
        finance::johansen_spec()
    ),
    econ_schema!(
        JohansenTest,
        "johansen_test",
        Output,
        "Estimated cointegrating vectors and trace and maximum-eigenvalue rank tests.",
        finance::johansen_test()?
    ),
    econ_schema!(
        JointMetricSpec,
        "joint_metric_spec",
        Input,
        "Resampling controls, column labels and nulls for simultaneous metric inference.",
        finance::joint_spec()
    ),
    econ_schema!(
        JointMetricTest,
        "joint_metric_test",
        Output,
        "Joint metric estimates, adjusted probabilities, intervals and bootstrap covariance.",
        finance::joint_fit()?
    ),
    econ_schema!(
        KalmanFit,
        "kalman_fit",
        Output,
        "State-space filtered and smoothed estimates with likelihood diagnostics.",
        series::kalman_fit()?
    ),
    econ_schema!(
        KalmanSpec,
        "kalman_spec",
        Input,
        "Linear Gaussian state-space model specification.",
        series::kalman_spec()
    ),
    econ_schema!(
        KpssSpec,
        "kpss_spec",
        Input,
        "Deterministic terms and bandwidth for the stationarity null.",
        finance::kpss_spec()
    ),
    econ_schema!(
        KpssTest,
        "kpss_test",
        Output,
        "KPSS statistic and stationarity test with tabulated tail bounds.",
        crate::kpss(&series::SPREAD, &finance::kpss_spec())?
    ),
    econ_schema!(
        LagSelection,
        "lag_selection",
        Output,
        "VAR lag scores and selected orders on a common estimation window.",
        series::lag_selection()?
    ),
    econ_schema!(
        LinearFit,
        "linear_fit",
        Output,
        "Linear regression coefficients, uncertainty, diagnostics and retained sample.",
        regression::linear_fit()?
    ),
    econ_schema!(
        LinearSpec,
        "linear_spec",
        Input,
        "Names, intercept, covariance estimator, confidence level and optional observation weights or clusters.",
        regression::linear_spec()
    ),
    econ_schema!(
        LogitFit,
        "logit_fit",
        Output,
        "Log odds coefficients, event probabilities, log likelihood and optional standard errors.",
        crate::logit(
            &[0., 0., 0., 0., 1., 1., 1., 1.],
            &[0., 0., 0., 1., 0., 1., 1., 1.],
            &regression::logit_spec(),
        )?
    ),
    econ_schema!(
        LogitSpec,
        "logit_spec",
        Input,
        "Binary logit predictor labels, intercept and optional ridge penalty.",
        regression::logit_spec()
    ),
    econ_schema!(
        MeanReversion,
        "mean_reversion",
        Output,
        "AR(1) parameters with equilibrium and shock half-life for stable fits.",
        crate::mean_reversion(&series::SPREAD)?
    ),
    econ_schema!(
        MetricSpec,
        "metric_spec",
        Input,
        "Hypothesized value and circular block bootstrap settings for a scalar statistic.",
        series::metric_spec()
    ),
    econ_schema!(
        MetricTest,
        "metric_test",
        Output,
        "One-sample or paired metric estimate with bootstrap uncertainty and a two-sided test.",
        series::metric_comparison()?
    ),
    econ_schema!(
        NowcastFit,
        "nowcast_fit",
        Output,
        "Ragged quarterly estimates, bridge equations, update attribution and error covariance.",
        forecast::nowcast_fit()?
    ),
    econ_schema!(
        NowcastSpec,
        "nowcast_spec",
        Input,
        "Vintage-aligned quarterly and monthly releases, bridge rules and estimation cutoff.",
        forecast::nowcast_spec()
    ),
    econ_schema!(
        OuFit,
        "ou_fit",
        Output,
        "Ornstein–Uhlenbeck parameters calibrated from equally spaced observations.",
        crate::ou_fit(&series::SPREAD, 1.0)?
    ),
    econ_schema!(
        PanelDependence,
        "panel_dependence",
        Output,
        "Cross-sectional residual dependence with pairwise overlap and Pesaran CD diagnostics.",
        crate::panel_dependence(&causal::fe_fit()?)?
    ),
    econ_schema!(
        PcaFit,
        "pca_fit",
        Output,
        "Training means and scales, loadings, scores, residuals and retained variance.",
        regression::pca_fit()?
    ),
    econ_schema!(
        PcaSpec,
        "pca_spec",
        Input,
        "Series order, scaling and principal component selection.",
        regression::pca_spec()
    ),
    econ_schema!(
        Prediction,
        "prediction",
        Output,
        "Conditional means with pointwise confidence intervals for new linear design rows.",
        crate::predict(
            &regression::linear_fit()?,
            &[0., 2.],
            &regression::linear_spec().names,
        )?
    ),
    econ_schema!(
        QuantileFit,
        "quantile_fit",
        Output,
        "Conditional quantile coefficients, fitted values and solver diagnostics.",
        regression::quantile_fit()?
    ),
    econ_schema!(
        QuantilePrediction,
        "quantile_prediction",
        Output,
        "Predictions in quantile order with adjacent crossing count.",
        crate::predict_quantile(&regression::quantile_fit()?, &[], &[])?
    ),
    econ_schema!(
        QuantileSpec,
        "quantile_spec",
        Input,
        "Conditional quantiles, design labels and optional pairs bootstrap settings.",
        regression::quantile_spec()
    ),
    econ_schema!(
        RdFit,
        "rd_fit",
        Output,
        "Regression-discontinuity estimates, uncertainty and local sample diagnostics.",
        causal::rd_fit()?
    ),
    econ_schema!(
        RdSpec,
        "rd_spec",
        Input,
        "Regression-discontinuity cutoff, bandwidth and polynomial specification.",
        causal::rd_spec()
    ),
    econ_schema!(
        ReversionReport,
        "reversion_report",
        Output,
        "Stationarity evidence, shock decay, deviation from equilibrium and stability diagnostics.",
        crate::reversion_report(&series::SPREAD, &finance::reversion_spec())?
    ),
    econ_schema!(
        ReversionSpec,
        "reversion_spec",
        Input,
        "Lag choices, variance-ratio horizons and interval settings for a spread.",
        finance::reversion_spec()
    ),
    econ_schema!(
        RiskBacktest,
        "risk_backtest",
        Output,
        "Coverage, breach independence and joint expected-shortfall calibration diagnostics.",
        crate::risk_backtest(
            &finance::PNL,
            &[-0.03; 8],
            Some(&[-0.05; 8]),
            &finance::risk_spec(),
        )?
    ),
    econ_schema!(
        RiskReplay,
        "risk_replay",
        Output,
        "Dated risk forecasts, evaluation sample and coverage diagnostics.",
        crate::risk_replay(&finance::PNL, &finance::risk_replay_spec())?
    ),
    econ_schema!(
        RiskReplaySpec,
        "risk_replay_spec",
        Input,
        "Observation periods, forecast source, estimation window and risk confidence.",
        finance::risk_replay_spec()
    ),
    econ_schema!(
        RiskSpec,
        "risk_spec",
        Input,
        "Tail confidence and calibration bandwidth for frozen risk forecasts.",
        finance::risk_spec()
    ),
    econ_schema!(
        RobustFit,
        "robust_fit",
        Output,
        "Huber coefficients, final observation weights, residual scale and optional uncertainty.",
        regression::robust_fit()?
    ),
    econ_schema!(
        RobustSpec,
        "robust_spec",
        Input,
        "Huber regression design, iteration controls and optional pairs bootstrap settings.",
        regression::robust_spec()
    ),
    econ_schema!(
        RollingFit,
        "rolling_fit",
        Output,
        "Time-indexed coefficient estimates and pointwise intervals by regression window.",
        crate::rolling_linear(&finance::X, &finance::Y, &finance::rolling_spec())?
    ),
    econ_schema!(
        RollingSpec,
        "rolling_spec",
        Input,
        "Moving regression window, period codes and covariance options.",
        finance::rolling_spec()
    ),
    econ_schema!(
        Sample,
        "sample",
        Output,
        "Selected vintage with original source rows, cell masks, changes and exclusions.",
        crate::sample(&sample_example())?
    ),
    econ_schema!(
        SampleSpec,
        "sample_spec",
        Input,
        "Dated panel releases, membership, cutoffs and exact-period offsets.",
        sample_example()
    ),
    econ_schema!(
        SelectionSpec,
        "selection_spec",
        Input,
        "Candidate names and stationary bootstrap settings for a benchmark comparison.",
        finance::selection_spec()
    ),
    econ_schema!(
        SelectionTest,
        "selection_test",
        Output,
        "Loss differentials and a joint test of benchmark outperformance.",
        finance::selection_test()?
    ),
    econ_schema!(
        SharpeSpec,
        "sharpe_spec",
        Input,
        "Reporting frequency, Bartlett bandwidth and coverage for a paired Sharpe test.",
        series::sharpe_spec()
    ),
    econ_schema!(
        SharpeTest,
        "sharpe_test",
        Output,
        "Paired Sharpe ratios, their difference, confidence interval and test of equality.",
        series::sharpe_comparison()?
    ),
    econ_schema!(
        SignalSpec,
        "signal_spec",
        Input,
        "Signal name, quantile portfolio count and inference settings.",
        finance::signal_spec()
    ),
    econ_schema!(
        SignalStudy,
        "signal_study",
        Output,
        "Signal correlations, quantile performance and decay across execution delays.",
        crate::signal_study(&finance::panel()?, &finance::signal_spec())?
    ),
    econ_schema!(
        SpreadStudy,
        "spread_study",
        Output,
        "Training hedge, frozen weights and out-of-sample spread diagnostics.",
        finance::spread_study()?
    ),
    econ_schema!(
        SpreadStudySpec,
        "spread_study_spec",
        Input,
        "Dated training boundary, leg names and holdout diagnostic settings.",
        finance::spread_spec()
    ),
    econ_schema!(
        VarFit,
        "var_fit",
        Output,
        "Vector autoregression coefficients, covariance and stability diagnostics.",
        series::var_fit()?
    ),
    econ_schema!(
        VarSpec,
        "var_spec",
        Input,
        "Vector autoregression lag, deterministic terms and sample specification.",
        series::var_spec()
    ),
    econ_schema!(
        VarianceRatioTest,
        "variance_ratio_test",
        Output,
        "Overlapping variance ratios and multiplicity-adjusted tests across horizons.",
        crate::variance_ratio(&series::SPREAD, &[2, 4])?
    ),
    econ_schema!(
        VolatilityForecast,
        "volatility_forecast",
        Output,
        "Conditional variance and volatility predictions at each forecast horizon.",
        crate::volatility_forecast(&finance::garch_fit()?, &finance::volatility_spec())?
    ),
    econ_schema!(
        VolatilitySpec,
        "volatility_spec",
        Input,
        "Variance forecast horizon, simulation count and reproducibility seed.",
        finance::volatility_spec()
    ),
    econ_schema!(
        WaldSpec,
        "wald_spec",
        Input,
        "Linear restrictions and their target values in coefficient order.",
        finance::wald_spec()
    ),
    econ_schema!(
        WaldTest,
        "wald_test",
        Output,
        "Joint test of restrictions using the fitted coefficient covariance.",
        crate::wald_test(&regression::linear_fit()?, &finance::wald_spec())?
    ),
];
