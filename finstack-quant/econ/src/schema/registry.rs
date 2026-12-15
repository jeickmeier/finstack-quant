//! Schema registry for the econometrics crate.
//!
//! Root request and result types exchanged with hosts are registered here.
//! Nested types such as `BootstrapSpec` and `Covariance` are emitted as `$defs`.
//! The `gen_econ_schemas` binary writes one JSON Schema per entry.

use finstack_quant_core::Result;
use finstack_quant_core::schema::{SchemaArtifact, example};

use super::{causal, forecast, macro_econ, regression, series};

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
];
