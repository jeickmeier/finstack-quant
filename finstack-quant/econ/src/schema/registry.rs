//! Schema registry for the econometrics crate.
//!
//! Root request and result types exchanged with hosts are registered here.
//! Nested types such as `BootstrapSpec` and `Covariance` are emitted as `$defs`.
//! The `gen_econ_schemas` binary writes one JSON Schema per entry.

use finstack_quant_core::schema::{SchemaArtifact, example};

use super::{causal, credit, evaluation, finance, forecast, macro_econ, regression, series};

use crate::{
    AdfSpec, AdfTest, AdoptionFit, AdoptionSpec, AndersonRubinSetFit, AndersonRubinSetSpec,
    ArchLmSpec, ArchLmTest, ArdlFit, ArdlPrediction, ArdlPredictionSpec, ArdlSimulation,
    ArdlSimulationSpec, ArdlSpec, ArimaFit, ArimaSpec, AttentionFit, AttentionLogitFit,
    AttentionLogitSpec, AttentionSpec, AutocovarianceFit, AutocovarianceSpec, BaconFit, BaconSpec,
    BalanceFit, BalanceSpec, BasketFit, BasketSpec, BellmanFit, BellmanSpec, BinscatterFit,
    BinscatterSpec, BreaksFit, BreaksSpec, BvarFit, BvarSpec, CensoredFit, CensoredSpec, ChoiceFit,
    ChoiceSpec, ChowTest, ClusterFit, CombinationResult, CombinationSpec, ComparisonFit,
    ComparisonSpec, CompetingRisksFit, CompetingRisksSpec, ConditionalVarFit, ConditionalVarSpec,
    CorrelogramFit, CorrelogramSpec, CountFit, CountSpec, Covariance, CustomCovarianceFit,
    CustomCovarianceSpec, CusumTest, DccFit, DccSpec, DecompositionFit, DecompositionSpec,
    DeflatedSharpe, DeflatedSharpeSpec, DensityFit, DensityJumpFit, DensityJumpSpec, DensitySpec,
    DiagnosticFit, DiagnosticSpec, DidFit, DidSpec, DiscontinuityFit, DiscontinuitySpec,
    DistributionFit, DistributionSpec, DriverSpliceSpec, DynamicFactorFit, DynamicFactorSpec,
    DynamicPanelFit, DynamicPanelSpec, DynamicRegressionFit, DynamicRegressionSpec, EcmFit,
    EcmSpec, EconomySpec, EncompassingFit, EncompassingSpec, EngleGrangerSpec, EngleGrangerTest,
    EquilibriumFit, EvaluateMigrationFit, EvaluateMigrationSpec, EvaluateSignalsFit,
    EvaluateSignalsSpec, EvaluateSurvivalFit, EvaluateSurvivalSpec, EventEvaluation,
    EventEvaluationSpec, EventStudyFit, EventStudySpec, ExplanationSpec, FacilityPathFit,
    FacilityPathSpec, FactorNowcastFit, FactorNowcastSpec, FamaMacBethFit, FamaMacBethSpec, FeFit,
    FeSpec, FoldsFit, FoldsSpec, ForecastEvaluation, ForecastEvaluationSpec, ForecastExplanation,
    ForwardReturns, ForwardSpec, GarchFit, GarchSpec, GmmFit, GmmSpec, GoodnessFit, GoodnessSpec,
    HalfLifeInterval, HalfLifeSpec, HeckmanFit, HeckmanSpec, HpFit, HpSpec, HurstFit,
    InstrumentTest, IoFit, IoSpec, IvFit, IvSpec, JohansenSpec, JohansenTest, JointMetricSpec,
    JointMetricTest, KClassFit, KClassSpec, KalmanFit, KalmanSpec, KpssSpec, KpssTest,
    LagSelection, LinearFit, LinearSpec, LocalProjectionSpec, LocalSmoothFit, LocalSmoothSpec,
    LogitFit, LogitSpec, MeanReversion, MetricSpec, MetricTest, MigrationFit, MigrationSpec,
    MixedEffectsFit, MixedEffectsSpec, ModelConfidenceSetFit, ModelConfidenceSetSpec,
    ModelSearchFit, ModelSearchSpec, MomentFit, MomentSpec, NardlFit, NardlSpec, NewsFit, NewsSpec,
    NormalityFit, NormalitySpec, NowcastFit, NowcastSpec, OuBands, OuFit, PanelArdlFit,
    PanelArdlSpec, PanelChoiceFit, PanelChoiceSpec, PanelDependence, PanelErrorsFit,
    PanelErrorsSpec, PanelIvFit, PanelIvSpec, PanelProjectionSpec, PanelTestFit, PanelTestSpec,
    PartialFit, PcaFit, PcaSpec, PenalizedFit, PenalizedSpec, PenaltyPathFit, PenaltyPathSpec,
    PredictMigrationFit, PredictMigrationSpec, PredictMixedFit, PredictMixedSpec,
    PredictPenalizedFit, PredictPenalizedSpec, PredictSurvivalFit, PredictSurvivalSpec, Prediction,
    PredictiveFit, PredictiveSpec, ProjectionFit, QuantileFit, QuantileInferenceFit,
    QuantileInferenceSpec, QuantilePrediction, QuantileSpec, RdFit, RdSpec, RecalibrateFit,
    RecalibrateSpec, RegimeFit, RegimeSpec, ReleaseRow, ReleasesAsOfSpec, ResistantFit,
    ResistantSpec, ReversionReport, ReversionSpec, RiskBacktest, RiskReplay, RiskReplaySpec,
    RiskSpec, RobustFit, RobustSpec, RollingFit, RollingSpec, Sample, SampleSpec, SandwichFit,
    SandwichSpec, SelectionSpec, SelectionTest, SharpeSpec, SharpeTest, SignalSpec, SignalStudy,
    SmmSpec, SparseFit, SpectrumFit, SpectrumSpec, SplineFit, SplineSpec, SpreadStudy,
    SpreadStudySpec, StaticPanelFit, StaticPanelSpec, SurvivalFit, SurvivalSpec, SystemFit,
    SystemGmmFit, SystemGmmSpec, SystemSpec, ThresholdFit, ThresholdSpec, VarFit, VarSpec,
    VarianceRatioTest, VecmFit, VecmSpec, VineFit, VolatilityForecast, VolatilitySpec, WaldSpec,
    WaldTest, WildClusterSpec, WildClusterTest,
};

macro_rules! econ_schema {
    ($ty:ident, $name:literal, $kind:ident, $doc:literal, $example:expr $(,)?) => {
        finstack_quant_core::schema_artifact!($ty, "econ", $name, $kind, $doc)
            .with_examples(|| finstack_quant_core::schema::example(&$example))
    };
}

pub(super) use econ_schema;

const BASE: &[SchemaArtifact] = &[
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
        AdoptionFit,
        "adoption_fit",
        Output,
        "Effects, retained input rows for local contrasts, cluster counts and covariance, equal-horizon pooled post effect, pretrend test, optional bands and conservative sensitivity intervals in outcome units. Missing support or insufficient clusters can withhold inference.",
        crate::adoption(&super::adoption::adoption())?
    ),
    econ_schema!(
        AdoptionSpec,
        "adoption_spec",
        Input,
        "Estimate an event-time path for staggered adoption or reversible exposure.",
        super::adoption::adoption()
    ),
    econ_schema!(
        AndersonRubinSetFit,
        "anderson_rubin_set_fit",
        Output,
        "Accepted components in outcome units per treatment unit, retained row numbers and candidate tests. Missing endpoints denote proven infinite tails. Truncated components stop at a grid boundary. Grid runs describe only the tested points.",
        crate::anderson_rubin_set(&super::instruments::anderson_rubin_set())?
    ),
    econ_schema!(
        AndersonRubinSetSpec,
        "anderson_rubin_set_spec",
        Input,
        "Invert a scalar Anderson–Rubin test on a finite grid or analytically under classical covariance.",
        super::instruments::anderson_rubin_set()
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
        AttentionFit,
        "attention_fit",
        Output,
        "Baseline policy with state probabilities, marginal shares, active choices, fixed-point diagnostics, price, information in nats and expected utility. Optional changed policy and largest absolute log-odds shift for jointly active alternatives quantify departures from IIA.",
        crate::attention(&super::panel_choice::attention())?
    ),
    econ_schema!(
        AttentionLogitFit,
        "attention_logit_fit",
        Output,
        "Maximum-likelihood coefficients, local observed-information standard errors, log likelihood, iterations and one policy per environment in input order. Price fixes the utility scale.",
        crate::attention_logit(&super::panel_choice::attention_logit())?
    ),
    econ_schema!(
        AttentionLogitSpec,
        "attention_logit_spec",
        Input,
        "Estimate common linear utility slopes for rational inattention across environments.",
        super::panel_choice::attention_logit()
    ),
    econ_schema!(
        AttentionSpec,
        "attention_spec",
        Input,
        "Solve finite rational inattention with Shannon costs and optional menu deletion.",
        super::panel_choice::attention()
    ),
    econ_schema!(
        AutocovarianceFit,
        "autocovariance_fit",
        Output,
        "Mean in input units, values from lag zero through max_lag using the full sample divisor, and an observation-by-lag influence matrix. Values and influences are in squared input units for raw estimates or unitless for standardized estimates.",
        crate::autocovariances(&super::moments::autocovariances())?
    ),
    econ_schema!(
        AutocovarianceSpec,
        "autocovariance_spec",
        Input,
        "Estimate consecutive autocovariances and their observation-level influence contributions.",
        super::moments::autocovariances()
    ),
    econ_schema!(
        BaconFit,
        "bacon_fit",
        Output,
        "Static effect in outcome units, pair contrasts and shares and signed observation weights for treated rows, including total negative weight.",
        crate::bacon(&super::adoption::bacon())?
    ),
    econ_schema!(
        BaconSpec,
        "bacon_spec",
        Input,
        "Decompose the static two-way fixed effect into weighted two-by-two differences.",
        super::adoption::bacon()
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
        BasketFit,
        "basket_fit",
        Output,
        "Best feasible unit-gross grid basket with attained limits, predictability and unrestricted lower bound.",
        crate::constrained_basket(&finance::BASKET_LEVELS, &finance::basket_spec())?
    ),
    econ_schema!(
        BasketSpec,
        "basket_spec",
        Input,
        "Ordered legs, signed integer weight grid, gross, net, cardinality, dispersion, exposure and turnover limits.",
        finance::basket_spec()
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
        BinscatterFit,
        "binscatter_fit",
        Output,
        "Mean x and y per occupied bin in increasing adjusted x order, observations per bin and zero-based bin membership in original row order.",
        crate::binscatter(&super::smooth::binscatter())?
    ),
    econ_schema!(
        BinscatterSpec,
        "binscatter_spec",
        Input,
        "Bin two series after optional controls and one-way fixed-effect adjustment.",
        super::smooth::binscatter()
    ),
    econ_schema!(
        BreaksFit,
        "breaks_fit",
        Output,
        "Estimated change locations, segment fits and search-adjusted evidence.",
        crate::breaks(&series::breaks_example())?
    ),
    econ_schema!(
        BreaksSpec,
        "breaks_spec",
        Input,
        "Chronological responses and design rows, minimum segment support and bootstrap settings for the trimmed scan.",
        series::breaks_example()
    ),
    econ_schema!(
        BvarFit,
        "bvar_fit",
        Output,
        "Posterior estimates, predictive draws and quantiles in series units, stability counts and optional holdout scores.",
        crate::bvar(&series::bvar_example())?
    ),
    econ_schema!(
        BvarSpec,
        "bvar_spec",
        Input,
        "Observation-major series, lag and prior settings, training scales, predictive horizon, seed and draw count.",
        series::bvar_example()
    ),
    econ_schema!(
        CensoredFit,
        "censored_fit",
        Output,
        "Latent coefficients, error scale, observed-information coefficient covariance, log likelihood, fitted means and average McDonald–Moffitt derivatives in slope order. Truncated means condition on inclusion.",
        crate::censored(&super::limited::censored())?
    ),
    econ_schema!(
        CensoredSpec,
        "censored_spec",
        Input,
        "Fit a censored location-scale model or a truncated normal regression.",
        super::limited::censored()
    ),
    econ_schema!(
        ChoiceFit,
        "choice_fit",
        Output,
        "Original-unit coefficients and inverse Fisher covariance for independent choices, row probabilities and index scores, classification and confusion counts, slope odds ratios for binary or ordered logit, and category-by-predictor probability derivatives per predictor unit with conditional delta standard errors. Requested diagnostics report unavailable inference for indefinite or singular covariance differences.",
        crate::choice(&super::choice::choice())?
    ),
    econ_schema!(
        ChoiceSpec,
        "choice_spec",
        Input,
        "Fit a pooled binary, ordered or multinomial response and calculate continuous marginal effects.",
        super::choice::choice()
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
    econ_schema!(ClusterFit,"cluster_fit",Output,"Formation distance correlations and single-linkage group labels.",crate::pair_clusters(&finance::BASKET_LEVELS,&["a".into(),"b".into(),"c".into()],0.5)?),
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
        ComparisonFit,
        "comparison_fit",
        Output,
        "Test statistic, reference law, applicable degrees of freedom, p-value and original group sizes. Mean tests and Pearson (n > 3) give central confidence bounds. Rank tests report tied block sizes and discarded zeros. Exact tails apply to untied rank sums and nonzero signed ranks up to 50 observations and untied Kendall up to 30 pairs. Larger or tied samples use normal approximations with a half-unit correction for rank sums and signed ranks. Spearman uses a t approximation.",
        crate::compare_groups(&super::comparisons::compare_groups())?
    ),
    econ_schema!(
        ComparisonSpec,
        "comparison_spec",
        Input,
        "Test differences in location or scale, or association between paired observations.",
        super::comparisons::compare_groups()
    ),
    econ_schema!(
        CompetingRisksFit,
        "competing_risks_fit",
        Output,
        "Multinomial hazard coefficients and estimation diagnostics relative to continued exposure.",
        crate::competing_risks(&credit::competing_risks_example())?
    ),
    econ_schema!(
        CompetingRisksSpec,
        "competing_risks_spec",
        Input,
        "At-risk observations, outcome causes and predictors available at the start of each period. Keep borrower and facility histories separate.",
        credit::competing_risks_example()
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
        CountFit,
        "count_fit",
        Output,
        "Coefficients, rate ratios and average count derivatives in slope order, fitted counts, robust and model covariance, log likelihood and a one-sided overdispersion test. NB2 reports quadratic variance coefficient alpha.",
        crate::count_regression(&super::limited::count_regression())?
    ),
    econ_schema!(
        CountSpec,
        "count_spec",
        Input,
        "Estimate a log-link Poisson quasi-likelihood or NB2 count regression.",
        super::limited::count_regression()
    ),
    econ_schema!(
        CustomCovarianceFit,
        "custom_covariance_fit",
        Output,
        "Coefficients and residuals, callback context, validated named covariance estimate and standard errors in coefficient units.",
        super::custom::custom_covariance_fit()?
    ),
    econ_schema!(
        CustomCovarianceSpec,
        "custom_covariance_spec",
        Input,
        "Fit weighted least squares with a synchronous coefficient covariance callback.",
        super::custom::custom_covariance()
    ),
    econ_schema!(
        CusumTest,
        "cusum_test",
        Output,
        "Stability test from cumulative regression residuals.",
        crate::cusum_test(&regression::linear_fit()?)?
    ),
    econ_schema!(
        DccFit,
        "dcc_fit",
        Output,
        "Fitted margins, persistence, dated covariance and correlation paths and their forecasts in squared return units and correlations.",
        crate::dcc(&finance::dcc_example())?
    ),
    econ_schema!(
        DccSpec,
        "dcc_spec",
        Input,
        "Aligned decimal returns, marginal volatility models, constant, dynamic or corrected dynamic correlation and forecast horizon in observations.",
        finance::dcc_example()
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
        DensityFit,
        "density_fit",
        Output,
        "Density per x unit in grid order, actual bandwidth, kernel and observation count.",
        crate::density(&super::smooth::density())?
    ),
    econ_schema!(
        DensityJumpFit,
        "density_jump_fit",
        Output,
        "One-sided densities and right-minus-left difference per score unit with delete-one jackknife standard error and two-sided normal probability when defined.",
        crate::density_jump(&super::smooth::density_jump())?
    ),
    econ_schema!(
        DensityJumpSpec,
        "density_jump_spec",
        Input,
        "Screen for a discontinuity in the running-variable density separately from treatment effects.",
        super::smooth::density_jump()
    ),
    econ_schema!(
        DensitySpec,
        "density_spec",
        Input,
        "Estimate a univariate kernel density on a supplied grid.",
        super::smooth::density()
    ),
    econ_schema!(
        DiagnosticFit,
        "diagnostic_fit",
        Output,
        "Test, effective row count, dimensionless statistic, law, applicable degrees of freedom and nominal p-value. Durbin-Watson is descriptive. Fitted degrees reduce portmanteau degrees or the ARCH multiplier.",
        crate::regression_diagnostic(&super::diagnostics::regression_diagnostic())?
    ),
    econ_schema!(
        DiagnosticSpec,
        "diagnostic_spec",
        Input,
        "Test consecutive residuals or fit aligned mean or volatility equations and diagnose their innovations.",
        super::diagnostics::regression_diagnostic()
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
        DiscontinuityFit,
        "discontinuity_fit",
        Output,
        "Conventional and robust bias-corrected effects, HC0 standard errors, intervals, effective rows, bandwidths and pilot settings. Fuzzy results linearize the effect ratio.",
        crate::discontinuity(&super::smooth::discontinuity())?
    ),
    econ_schema!(
        DiscontinuitySpec,
        "discontinuity_spec",
        Input,
        "Estimate sharp or fuzzy cutoff effects with local linear or quadratic bias correction.",
        super::smooth::discontinuity()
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
        DynamicFactorFit,
        "dynamic_factor_fit",
        Output,
        "Fitted loadings, factor dynamics and states using the selected vintage.",
        crate::dynamic_factor(&forecast::dynamic_factor_example())?
    ),
    econ_schema!(
        DynamicFactorSpec,
        "dynamic_factor_spec",
        Input,
        "Series names, measurement rules, release dates, month ordinals, cutoff, factor count and convergence controls.",
        forecast::dynamic_factor_example()
    ),
    econ_schema!(
        DynamicPanelFit,
        "dynamic_panel_fit",
        Output,
        "Lag and driver slopes, instrument counts, sampling covariance and specification tests.",
        crate::dynamic_panel(&causal::dynamic_panel_example())?
    ),
    econ_schema!(
        DynamicPanelSpec,
        "dynamic_panel_spec",
        Input,
        "Issuer and period keys, outcomes, regressors, instrument lag bounds and estimation settings. Gaps remain missing.",
        causal::dynamic_panel_example()
    ),
    finstack_quant_core::schema_artifact!(
        DynamicRegressionFit,
        "econ",
        "dynamic_regression_fit",
        Output,
        "Filtered and smoothed exposure estimates and prediction uncertainty."
    )
    .with_examples(|| {
        let mut fits = example(&crate::dynamic_regression(&series::dynamic_regression_example())?)?;
        fits.extend(example(&crate::dynamic_regression(&series::fitted_regression_example())?)?);
        Ok(fits)
    }),
    finstack_quant_core::schema_artifact!(
        DynamicRegressionSpec,
        "econ",
        "dynamic_regression_spec",
        Input,
        "Ordered responses and observation-specific predictor rows with state and variance settings."
    )
    .with_examples(|| {
        let mut specs = example(&series::dynamic_regression_example())?;
        specs.extend(example(&series::fitted_regression_example())?);
        Ok(specs)
    }),
    econ_schema!(
        EcmFit,
        "ecm_fit",
        Output,
        "Equilibrium residuals, adjustment speed and short-run responses with forecast evidence.",
        crate::ecm(&series::ecm_example())?
    ),
    econ_schema!(
        EcmSpec,
        "ecm_spec",
        Input,
        "Aligned chronological levels, deterministic terms, lag settings and forecast inputs in original units.",
        series::ecm_example()
    ),
    econ_schema!(
        EconomySpec,
        "economy_spec",
        Input,
        "Structural economy model specification.",
        macro_econ::economy_spec()
    ),
    econ_schema!(
        EncompassingFit,
        "encompassing_fit",
        Output,
        "Directional regression estimates and evidence for each matched sample, including Holm step-down adjusted_p_value across each group's available tests. Unverified depths suppress inference.",
        crate::encompassing(&evaluation::encompassing_example())?
    ),
    econ_schema!(
        EncompassingSpec,
        "encompassing_spec",
        Input,
        "Frozen forecasts, matched release history and named models on a common fiscal ordinal schedule.",
        evaluation::encompassing_example()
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
    econ_schema!(
        EvaluateMigrationFit,
        "evaluate_migration_fit",
        Output,
        "Transition counts, probabilistic scores and calibration diagnostics.",
        crate::evaluate_migration(&credit::evaluate_migration_example())?
    ),
    econ_schema!(
        EvaluateMigrationSpec,
        "evaluate_migration_spec",
        Input,
        "Grade distributions, observed transitions and issuer identifiers on the same ordered rating scale.",
        credit::evaluate_migration_example()
    ),
    econ_schema!(
        EvaluateSignalsFit,
        "evaluate_signals_fit",
        Output,
        "Correlations, bucket returns and slopes by horizon. Terminal proceeds earn cash after exit. Arithmetic excess returns can fall below -1.",
        crate::evaluate_signals(&evaluation::evaluate_signals_example())?
    ),
    econ_schema!(
        EvaluateSignalsSpec,
        "evaluate_signals_spec",
        Input,
        "Dated security signals and decimal returns, benchmark and exit information, and holding horizons in periods.",
        evaluation::evaluate_signals_example()
    ),
    econ_schema!(
        EvaluateSurvivalFit,
        "evaluate_survival_fit",
        Output,
        "Horizon-specific calibration and discrimination with censoring and support diagnostics.",
        crate::evaluate_survival(&credit::evaluate_survival_example())?
    ),
    econ_schema!(
        EvaluateSurvivalSpec,
        "evaluate_survival_spec",
        Input,
        "Dated probability forecasts and follow-up through the scoring cutoff with issuer identifiers for repeated observations.",
        credit::evaluate_survival_example()
    ),
    econ_schema!(
        EventEvaluation,
        "event_evaluation",
        Output,
        "Event calibration, ranking and decision outcomes on a frozen review sample.",
        crate::evaluate_events(&evaluation::event_example()?)?
    ),
    econ_schema!(
        EventEvaluationSpec,
        "event_evaluation_spec",
        Input,
        "Dated probability forecasts, observed events, policy flags and review capacity.",
        evaluation::event_example()?
    ),
    econ_schema!(
        EventStudyFit,
        "event_study_fit",
        Output,
        "Event returns, cumulative abnormal returns and uncertainty with overlap diagnostics.",
        crate::event_study(&finance::event_study_example())?
    ),
    econ_schema!(
        EventStudySpec,
        "event_study_spec",
        Input,
        "Ordered trading sessions, aligned decimal market and issuer returns, announcement dates and estimation and event windows in sessions.",
        finance::event_study_example()
    ),
    econ_schema!(
        ExplanationSpec,
        "explanation_spec",
        Input,
        "Frozen component forecasts, update contributions, weights and realized releases.",
        forecast::explanation_example()
    ),
    econ_schema!(
        FacilityPathFit,
        "facility_path_fit",
        Output,
        "Joint facility survival and cumulative default, maturity, refinancing and prepayment probabilities.",
        crate::facility_path(&credit::facility_path_example())?
    ),
    econ_schema!(
        FacilityPathSpec,
        "facility_path_spec",
        Input,
        "Opening loan and matched borrower default and survivor-only loan exit paths in quarterly probabilities.",
        credit::facility_path_example()
    ),
    econ_schema!(
        FactorNowcastFit,
        "factor_nowcast_fit",
        Output,
        "Target estimate and conditional variance in original and squared units with release evidence.",
        crate::factor_nowcast(&forecast::factor_nowcast_example())?
    ),
    econ_schema!(
        FactorNowcastSpec,
        "factor_nowcast_spec",
        Input,
        "Mixed-frequency factor specification, target series name and target month ordinal. Quarter ends use month three of the quarter.",
        forecast::factor_nowcast_example()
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
        FoldsFit,
        "folds_fit",
        Output,
        "Original training and validation row positions and exclusions for each cutoff.",
        crate::folds(&regression::folds_example())?
    ),
    econ_schema!(
        FoldsSpec,
        "folds_spec",
        Input,
        "Observation periods, outcome ends and publication dates on one ordinal grid, validation origins, holdout names and gap in periods.",
        regression::folds_example()
    ),
    econ_schema!(
        ForecastEvaluation,
        "forecast_evaluation",
        Output,
        "Matched forecasts, exclusions, point and distributional scores and paired accuracy tests.",
        crate::evaluate_forecasts(&evaluation::evaluation_example())?
    ),
    econ_schema!(
        ForecastEvaluationSpec,
        "forecast_evaluation_spec",
        Input,
        "Expected forecast schedule, submissions, releases and scoring policy.",
        evaluation::evaluation_example()
    ),
    econ_schema!(
        ForecastExplanation,
        "forecast_explanation",
        Output,
        "Reconciliation of forecast changes and errors against first and revised outcomes.",
        crate::explain_forecast(&forecast::explanation_example())?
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
        GoodnessFit,
        "goodness_fit",
        Output,
        "Sample size, test, distribution, fitted flag and parameters in input order, dimensionless statistic, plus-one Monte Carlo upper-tail probability, exceedances, simulations and seed. Simulation error depends on replicate count.",
        crate::goodness_of_fit(&super::diagnostics::goodness_of_fit())?
    ),
    econ_schema!(
        GoodnessSpec,
        "goodness_spec",
        Input,
        "Calibrate empirical distribution tests against a fixed or re-estimated continuous null by simulation.",
        super::diagnostics::goodness_of_fit()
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
        HeckmanFit,
        "heckman_fit",
        Output,
        "Outcome and probit coefficients with covariance matrices, outcome error scale, error correlation and number of observed outcomes. Two-step outcome covariance includes first-stage uncertainty.",
        crate::heckman(&super::limited::heckman())?
    ),
    econ_schema!(
        HeckmanSpec,
        "heckman_spec",
        Input,
        "Estimate a normal sample-selection model with correlated outcome and selection errors.",
        super::limited::heckman()
    ),
    econ_schema!(
        HpFit,
        "hp_fit",
        Output,
        "Two-sided Hodrick–Prescott trend and residual cycle for every input date.",
        crate::hp(&series::hp_spec())?
    ),
    econ_schema!(
        HpSpec,
        "hp_spec",
        Input,
        "Historical levels, consecutive periods, HP penalty and smoothing pass count.",
        series::hp_spec()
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
        KClassFit,
        "k_class_fit",
        Output,
        "Structural coefficients in intercept, control and treatment order, covariance based on structural residuals holding kappa fixed, estimated kappa, ranks, partial strength and joint first-stage tests. Cragg–Donald and Sargan diagnostics require independent homoskedastic errors.",
        crate::k_class(&super::instruments::k_class())?
    ),
    econ_schema!(
        KClassSpec,
        "k_class_spec",
        Input,
        "Estimate a structural equation with one or more endogenous regressors by k-class instrumental variables.",
        super::instruments::k_class()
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
        LocalProjectionSpec,
        "local_projection_spec",
        Input,
        "Dated observations, shock and outcome units, lags, horizons and inference settings. Supply each current state. The estimator uses the preceding period.",
        causal::local_projection_example()
    ),
    econ_schema!(
        LocalSmoothFit,
        "local_smooth_fit",
        Output,
        "Estimated y values and effective positive-weight counts in grid order, with polynomial bandwidth and optional cross-validation scores.",
        crate::local_smooth(&super::smooth::local_smooth())?
    ),
    econ_schema!(
        LocalSmoothSpec,
        "local_smooth_spec",
        Input,
        "Fit local polynomials or robust LOWESS at supplied points.",
        super::smooth::local_smooth()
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
        MigrationFit,
        "migration_fit",
        Output,
        "Ordered probit slopes, grade thresholds and estimation evidence.",
        crate::migration(&credit::migration_example())?
    ),
    econ_schema!(
        MigrationSpec,
        "migration_spec",
        Input,
        "Borrower observations, surviving grades ordered best to worst, starting grades, predictors and training cutoff.",
        credit::migration_example()
    ),
    econ_schema!(
        MixedEffectsFit,
        "mixed_effects_fit",
        Output,
        "Fixed slopes, estimated variance components and shrunken issuer effects.",
        crate::mixed_effects(&regression::mixed_effects_example())?
    ),
    econ_schema!(
        MixedEffectsSpec,
        "mixed_effects_spec",
        Input,
        "Aligned outcomes, predictor rows, issuer identities and sector labels. Keep each column in consistent units.",
        regression::mixed_effects_example()
    ),
    econ_schema!(
        ModelConfidenceSetFit,
        "model_confidence_set_fit",
        Output,
        "Model elimination sequence and retained competitors on matched dates, or reasons the test is unavailable.",
        crate::model_confidence_set(&evaluation::model_confidence_set_example())?
    ),
    econ_schema!(
        ModelConfidenceSetSpec,
        "model_confidence_set_spec",
        Input,
        "Named forecasts, outcomes, confidence level and block bootstrap settings. Block lengths count consecutive origins.",
        evaluation::model_confidence_set_example()
    ),
    econ_schema!(
        ModelSearchFit,
        "model_search_fit",
        Output,
        "Selected linear fit, evaluated terms and acceptance history, retained forced terms, omitted aliases, slope VIFs, deleted residuals in outcome units and studentized influence measures. Undefined deletion quantities are null. Intervals after selection are unadjusted for search.",
        crate::model_search(&super::model_search::model_search())?
    ),
    econ_schema!(
        ModelSearchSpec,
        "model_search_spec",
        Input,
        "Select a named least-squares model and report variance inflation and deletion diagnostics.",
        super::model_search::model_search()
    ),
    econ_schema!(
        MomentFit,
        "moment_fit",
        Output,
        "Structural coefficients, criterion, derivative, sandwich, weight diagnostics and an efficient overidentification test when applicable.",
        super::moments::nonlinear_gmm_fit()?
    ),
    econ_schema!(
        MomentSpec,
        "moment_spec",
        Input,
        "Fit observation-level generalized moments with a deterministic model callback.",
        super::moments::nonlinear_gmm()
    ),
    econ_schema!(
        NardlFit,
        "nardl_fit",
        Output,
        "Signed response paths, symmetry tests and supported long-run effects in outcome units per driver unit.",
        crate::nardl(&series::nardl_example())?
    ),
    econ_schema!(
        NardlSpec,
        "nardl_spec",
        Input,
        "Ordered outcome and predictor levels with autoregressive and distributed lag orders measured in periods.",
        series::nardl_example()
    ),
    econ_schema!(
        NewsFit,
        "news_fit",
        Output,
        "Changes attributable to historical revisions, incoming observations and model refitting in target units.",
        crate::news(&forecast::news_example())?
    ),
    econ_schema!(
        NewsSpec,
        "news_spec",
        Input,
        "Target nowcast request and earlier information cutoff in the same release calendar.",
        forecast::news_example()
    ),
    econ_schema!(
        NormalityFit,
        "normality_fit",
        Output,
        "Sample size, marginal Jarque-Bera tests in column order and joint Jarque-Bera, Doornik-Hansen, Mardia skewness and kurtosis and Henze-Zirkler tests. Statistics and asymptotic p-values use population divisors and symmetric whitening for joint moment tests.",
        crate::normality(&super::diagnostics::normality())?
    ),
    econ_schema!(
        NormalitySpec,
        "normality_spec",
        Input,
        "Diagnose univariate or joint normality with moment and characteristic-function tests.",
        super::diagnostics::normality()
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
    econ_schema!(OuBands,"ou_bands",Output,"Optimal long-spread OU cycle with fixed round-trip cost and continuous monitoring.",crate::ou_thresholds(0.,1.,1.,0.5)?),
    econ_schema!(
        OuFit,
        "ou_fit",
        Output,
        "Ornstein–Uhlenbeck parameters calibrated from equally spaced observations.",
        crate::ou_fit(&series::SPREAD, 1.0)?
    ),
    econ_schema!(
        PanelArdlFit,
        "panel_ardl_fit",
        Output,
        "Unit adjustments and short-run terms, long-run outcome per driver unit, covariance, likelihood and convergence diagnostics. Unidentified mean group ratios, nonconverged inference and invalid Hausman comparisons are omitted or null with warnings.",
        crate::panel_ardl(&super::panel_ardl::panel_ardl())?
    ),
    econ_schema!(
        PanelArdlSpec,
        "panel_ardl_spec",
        Input,
        "Fit a panel autoregressive distributed lag model in error correction form.",
        super::panel_ardl::panel_ardl()
    ),
    econ_schema!(
        PanelChoiceFit,
        "panel_choice_fit",
        Output,
        "Coefficient names, estimates and observed-information standard errors, log likelihood, iterations, retained row indices, excluded entity IDs and optional latent Gaussian scale. Population probabilities follow input order. Mean probability derivatives per predictor unit hold entity means fixed and include delta-method errors. Conditioning omits probabilities and effects.",
        crate::panel_choice(&super::panel_choice::panel_choice())?
    ),
    econ_schema!(
        PanelChoiceSpec,
        "panel_choice_spec",
        Input,
        "Fit a binary pooled, Gaussian random-intercept, Mundlak or conditional panel likelihood.",
        super::panel_choice::panel_choice()
    ),
    econ_schema!(
        PanelDependence,
        "panel_dependence",
        Output,
        "Cross-sectional residual dependence with pairwise overlap and Pesaran CD diagnostics.",
        crate::panel_dependence(&causal::fe_fit()?)?
    ),
    econ_schema!(
        PanelErrorsFit,
        "panel_errors_fit",
        Output,
        "Coefficients in outcome units per predictor unit, sampling covariance and standard errors, transformed residuals, retained source rows, lag or overlap counts and any estimated AR coefficients. Inference is conditional on the AR estimates.",
        crate::panel_errors(&super::panel_errors::panel_errors())?
    ),
    econ_schema!(
        PanelErrorsSpec,
        "panel_errors_spec",
        Input,
        "Estimate panel coefficients with Driscoll–Kraay or panel-corrected standard errors.",
        super::panel_errors::panel_errors()
    ),
    econ_schema!(
        PanelIvFit,
        "panel_iv_fit",
        Output,
        "Structural coefficients in named order, entity-clustered CR1 covariance, transformed residuals and original source rows. Returns exact pair support and any estimated variance ratio and quasi-demeaning factors. Each difference is indexed by its later row.",
        crate::panel_iv(&super::panel_errors::panel_iv())?
    ),
    econ_schema!(
        PanelIvSpec,
        "panel_iv_spec",
        Input,
        "Fit first-difference, error-components or Hausman–Taylor panel 2SLS.",
        super::panel_errors::panel_iv()
    ),
    econ_schema!(
        PanelProjectionSpec,
        "panel_projection_spec",
        Input,
        "Labelled panel observations on a common period grid, shocks, controls and projection settings.",
        causal::panel_projection_example()
    ),
    econ_schema!(
        PanelTestFit,
        "panel_test_fit",
        Output,
        "Test statistic, reference law, degrees of freedom, upper-tail probability and original source rows. Singular comparisons and insufficient samples raise a validation error.",
        crate::panel_test(&super::static_panel::panel_test())?
    ),
    econ_schema!(
        PanelTestSpec,
        "panel_test_spec",
        Input,
        "Test entity effects, slope consistency, serial dependence or unequal unit variances in a static panel.",
        super::static_panel::panel_test()
    ),
    econ_schema!(PartialFit,"partial_fit",Output,"Partial cointegration hedge, variance decomposition and sequentially filtered states.",crate::partial_cointegration(&finance::Y,&finance::X,7,&[-0.5,0.,0.5,0.8],&[0.,0.25,0.5,0.75,1.])?),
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
        PenalizedFit,
        "penalized_fit",
        Output,
        "Validation errors and a refitted model with original-unit coefficients and training transformations.",
        crate::penalized(&regression::penalized_example())?
    ),
    econ_schema!(
        PenalizedSpec,
        "penalized_spec",
        Input,
        "Row-aligned predictors and outcomes, fold settings, mixing fraction from zero for ridge to one for lasso, penalties and training-only imputation choice.",
        regression::penalized_example()
    ),
    econ_schema!(
        PenaltyPathFit,
        "penalty_path_fit",
        Output,
        "Path, selected model and splits, sorted fold labels, adaptive L1 factors and information scores when requested. Slopes use original predictor units. Post-selection OLS intervals are unadjusted for tuning or selection.",
        crate::penalty_path(&super::model_search::penalty_path())?
    ),
    econ_schema!(
        PenaltyPathSpec,
        "penalty_path_spec",
        Input,
        "Tune a Gaussian elastic-net path with optional adaptive penalties and post-selection OLS.",
        super::model_search::penalty_path()
    ),
    econ_schema!(
        PredictMigrationFit,
        "predict_migration_fit",
        Output,
        "Transition probabilities by horizon including default.",
        crate::predict_migration(&credit::predict_migration_example())?
    ),
    econ_schema!(
        PredictMigrationSpec,
        "predict_migration_spec",
        Input,
        "Fitted grade model and future paths with matching borrower population and default probabilities in decimal units.",
        credit::predict_migration_example()
    ),
    econ_schema!(
        PredictMixedFit,
        "predict_mixed_fit",
        Output,
        "Predicted levels in outcome units and evidence of the issuer effect used.",
        crate::predict_mixed(&regression::predict_mixed_example()?)?
    ),
    econ_schema!(
        PredictMixedSpec,
        "predict_mixed_spec",
        Input,
        "Fitted mixed model, one predictor row in training order, issuer name and represented sector.",
        regression::predict_mixed_example()?
    ),
    econ_schema!(
        PredictPenalizedFit,
        "predict_penalized_fit",
        Output,
        "Predictions in response units in input order.",
        crate::predict_penalized(&regression::predict_penalized_example())?
    ),
    econ_schema!(
        PredictPenalizedSpec,
        "predict_penalized_spec",
        Input,
        "Saved model, matching column names and new rows in training units. Missing cells require fitted imputation.",
        regression::predict_penalized_example()
    ),
    econ_schema!(
        PredictSurvivalFit,
        "predict_survival_fit",
        Output,
        "Conditional exit probabilities, survival and cumulative incidence for each cause.",
        crate::predict_survival(&credit::predict_survival_example())?
    ),
    econ_schema!(
        PredictSurvivalSpec,
        "predict_survival_spec",
        Input,
        "A fitted hazard model and ordered scenario predictors in training units for each projection period.",
        credit::predict_survival_example()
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
        PredictiveFit,
        "predictive_fit",
        Output,
        "IVX estimates and inference, rolling forecast errors and performance relative to the historical mean.",
        crate::predictive(&finance::predictive_example())?
    ),
    econ_schema!(
        PredictiveSpec,
        "predictive_spec",
        Input,
        "N additive decimal returns, N+1 consecutive predictor rows, holding horizon in periods and zero-based first_forecast origin. Use log returns for multi-period growth.",
        finance::predictive_example()
    ),
    finstack_quant_core::schema_artifact!(
        ProjectionFit,
        "econ",
        "projection_fit",
        Output,
        "Responses in outcome units per shock unit and dependence-aware inference by horizon."
    )
    .with_examples(|| {
        let mut fits = example(&crate::local_projection(&causal::local_projection_example())?)?;
        fits.extend(example(&crate::panel_projection(&causal::panel_projection_example())?)?);
        Ok(fits)
    }),
    econ_schema!(
        QuantileFit,
        "quantile_fit",
        Output,
        "Conditional quantile coefficients, fitted values and solver diagnostics.",
        regression::quantile_fit()?
    ),
    econ_schema!(
        QuantileInferenceFit,
        "quantile_inference_fit",
        Output,
        "Quantile-major coefficients (constant first), fitted responses, residuals, summed check losses, iteration counts, objective gap bounds and solver feasibility diagnostics. Analytic inference includes bandwidths, covariance matrices and coefficient standard errors. Pairs inference reports flattened quantile-major bootstrap summaries, including failed draws.",
        crate::quantile_inference(&super::resistant::quantile_inference())?
    ),
    econ_schema!(
        QuantileInferenceSpec,
        "quantile_inference_spec",
        Input,
        "Fit multiple linear quantiles with analytic or pairs-bootstrap inference.",
        super::resistant::quantile_inference()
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
        RecalibrateFit,
        "recalibrate_fit",
        Output,
        "Original and calibrated intervals in outcome units with support counts and missing-result reasons.",
        crate::recalibrate(&evaluation::recalibrate_example())?
    ),
    econ_schema!(
        RecalibrateSpec,
        "recalibrate_spec",
        Input,
        "A forecast archive for one model, current schedule identifier, comparable month masks and lags, window and minimum sample sizes.",
        evaluation::recalibrate_example()
    ),
    econ_schema!(
        RegimeFit,
        "regime_fit",
        Output,
        "State estimates, transition probabilities and separate filtered and retrospective probabilities.",
        crate::regime(&series::regime_example())?
    ),
    econ_schema!(
        RegimeSpec,
        "regime_spec",
        Input,
        "Chronological response levels, explanatory rows and autoregressive settings on a common time grid.",
        series::regime_example()
    ),
    econ_schema!(
        ReleaseRow,
        "release_row",
        Output,
        "Latest visible value, source ID and publication day of each requested series in one quarter.",
        forecast::release_row()?
    ),
    econ_schema!(
        ReleasesAsOfSpec,
        "releases_as_of_spec",
        Input,
        "Dated release archive, entity, series names, last quarter and information cutoff.",
        forecast::releases_as_of_spec()
    ),
    econ_schema!(
        ResistantFit,
        "resistant_fit",
        Output,
        "Coefficients in design order (constant first), scale in response units, fitted responses, residuals, final weights, refinement counts, covariance and standard errors. Sandwich errors assume independent observations with conditionally symmetric errors and a regular score derivative.",
        crate::resistant(&super::resistant::resistant())?
    ),
    econ_schema!(
        ResistantSpec,
        "resistant_spec",
        Input,
        "Fit robust regression with empirical score sandwich uncertainty.",
        super::resistant::resistant()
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
        crate::sample(&causal::sample_example())?
    ),
    econ_schema!(
        SampleSpec,
        "sample_spec",
        Input,
        "Dated panel releases, membership, cutoffs and exact-period offsets.",
        causal::sample_example()
    ),
    econ_schema!(
        SandwichFit,
        "sandwich_fit",
        Output,
        "Coefficient labels, estimates, covariance and standard errors in original units, counts by increasing cluster intersection mask and number of clipped eigenvalues.",
        crate::sandwich(&super::sandwich::sandwich())?
    ),
    econ_schema!(
        SandwichSpec,
        "sandwich_spec",
        Input,
        "Estimate multiway cluster or Conley spatial and space-time covariance for least squares.",
        super::sandwich::sandwich()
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
        SmmSpec,
        "smm_spec",
        Input,
        "Fit simulated moments under common random numbers.",
        super::moments::smm()
    ),
    econ_schema!(SparseFit,"sparse_fit",Output,"Continuous sparse basket, forward inclusion order and one-step fitted variance shares.",crate::sparse_basket(&finance::BASKET_LEVELS,&["a".into(),"b".into(),"c".into()],2)?),
    econ_schema!(
        SpectrumFit,
        "spectrum_fit",
        Output,
        "One-sided Fourier powers, optional cross spectrum, phase, gain and coherence.",
        crate::spectrum(&series::spectrum_spec())?
    ),
    econ_schema!(
        SpectrumSpec,
        "spectrum_spec",
        Input,
        "Consecutive series, cosine taper, Welch segmentation and Daniell smoothing.",
        series::spectrum_spec()
    ),
    econ_schema!(
        SplineFit,
        "spline_fit",
        Output,
        "Predictor grid, fitted responses, basis rows and coefficients in increasing basis order followed by control coefficients.",
        crate::spline(&super::smooth::spline())?
    ),
    econ_schema!(
        SplineSpec,
        "spline_spec",
        Input,
        "Fit a clamped B-spline with optional linear controls and smoothing penalty.",
        super::smooth::spline()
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
        StaticPanelFit,
        "static_panel_fit",
        Output,
        "Linear fit with transformed residuals, original source rows per estimate row and applicable variance components or absorption diagnostics. First differences and absorbed regressions omit a constant.",
        crate::static_panel(&super::static_panel::static_panel())?
    ),
    econ_schema!(
        StaticPanelSpec,
        "static_panel_spec",
        Input,
        "Estimate a static panel regression by transformation or categorical absorption.",
        super::static_panel::static_panel()
    ),
    econ_schema!(
        SurvivalFit,
        "survival_fit",
        Output,
        "Risk counts, survival and cause-specific cumulative probabilities by period.",
        crate::survival(&credit::survival_example())?
    ),
    econ_schema!(
        SurvivalSpec,
        "survival_spec",
        Input,
        "Dated risk histories with observed exit causes and censoring. Use one time grid and one risk population.",
        credit::survival_example()
    ),
    econ_schema!(
        SystemFit,
        "system_fit",
        Output,
        "Equation-major coefficients in supplied units, model covariance, standard errors, structural fitted values and residuals, McElroy R squared and convergence details. Error covariances divide by the row count. Gaussian log likelihood is available for SUR only.",
        crate::systems(&super::systems::systems())?
    ),
    econ_schema!(
        SystemGmmFit,
        "system_gmm_fit",
        Output,
        "The estimate contains common slopes in original units, issuer-robust covariance, differenced residuals, serial tests and a Hansen test for overidentified two-step fits. Also returns level residuals, instrument metadata and any projection loadings.",
        crate::system_gmm(&super::system_gmm::system_gmm())?
    ),
    econ_schema!(
        SystemGmmSpec,
        "system_gmm_spec",
        Input,
        "Estimate first-order dynamic panels by difference or system GMM.",
        super::system_gmm::system_gmm()
    ),
    econ_schema!(
        SystemSpec,
        "system_spec",
        Input,
        "Fit seemingly unrelated regressions or projected-design three-stage least squares on common rows.",
        super::systems::systems()
    ),
    econ_schema!(
        ThresholdFit,
        "threshold_fit",
        Output,
        "Selected threshold, regime coefficients and fit diagnostics.",
        crate::threshold(&series::threshold_example())?
    ),
    econ_schema!(
        ThresholdSpec,
        "threshold_spec",
        Input,
        "Ordered outcomes and threshold design, with lag and trimming constraints to preserve regime support.",
        series::threshold_example()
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
        VecmFit,
        "vecm_fit",
        Output,
        "Cointegrating relations, adjustment coefficients, short-run dynamics and level forecasts.",
        crate::vecm(&series::vecm_example())?
    ),
    econ_schema!(
        VecmSpec,
        "vecm_spec",
        Input,
        "Consecutive labelled series in levels, lag order, cointegrating rank and forecast horizon in periods.",
        series::vecm_example()
    ),
    econ_schema!(VineFit,"vine_fit",Output,"Gaussian C-vine partial correlations and conditional target probabilities.",crate::vine_scores(&finance::BASKET_LEVELS,&["a".into(),"b".into(),"c".into()],8)?),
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
    econ_schema!(
        WildClusterSpec,
        "wild_cluster_spec",
        Input,
        "One-way clustered OLS design, coefficient grid and wild multiplier schedule.",
        regression::wild_spec()
    ),
    econ_schema!(
        WildClusterTest,
        "wild_cluster_test",
        Output,
        "CR1 wild cluster tail counts, probabilities and grid membership.",
        crate::wild_cluster(
            &[1.,2.,3.,4.,5.,6.,7.,8.],
            &[1.,4.,3.,8.,9.,8.,10.,13.],
            &regression::wild_spec()
        )?
    ),
];

/// All registered Econ contracts, including time-series and latent models.
pub const ARTIFACTS: &[SchemaArtifact] = &{
    const SERIES: &[SchemaArtifact] = super::time_series::ARTIFACTS;
    const LATENT: &[SchemaArtifact] = super::latent::ARTIFACTS;
    let mut entries = [BASE[0]; BASE.len() + SERIES.len() + LATENT.len()];
    let (base, rest) = entries.split_at_mut(BASE.len());
    let (series, latent) = rest.split_at_mut(SERIES.len());
    base.copy_from_slice(BASE);
    series.copy_from_slice(SERIES);
    latent.copy_from_slice(LATENT);
    entries
};
