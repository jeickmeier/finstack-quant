//! State, volatility and nowcast schemas. Model-specific requests keep observation masks
//! and release dates alongside their values so example outputs reflect the available
//! information.

use super::registry::econ_schema;
use crate::{
    ArfimaFit, ArfimaSpec, BayesianVarFit, BayesianVarSpec, BekkFit, BekkSpec, ComponentsFit,
    ComponentsSpec, ConditionalVarianceFit, ConditionalVarianceSpec, FactorSystemFit,
    FactorSystemSpec, FactorVarFit, FactorVarSpec, GarchMidasFit, GarchMidasSpec,
    GeneralizedFactorsFit, GeneralizedFactorsSpec, GroupedNewsFit, GroupedNewsSpec, LinearStateFit,
    LinearStateSpec, MemoryTestFit, MemoryTestSpec, MixedVarFit, MixedVarSpec, QuantileFactorsFit,
    QuantileFactorsSpec, RiccatiFit, RiccatiSpec, SarimaFit, SarimaSpec, SeasonalComponents,
    SeasonalFit, SeasonalReconstructionSpec, SeasonalSpec, SimulationSmootherFit,
    SimulationSmootherSpec, SmoothTransitionFit, SmoothTransitionSpec, StaticFactorFit,
    StaticFactorSpec, StochasticVolatilityFit, StochasticVolatilitySpec, SwitchingFit,
    SwitchingSpec, ThresholdTestFit, ThresholdTestSpec, TvpVarFit, TvpVarSpec, VintageBridgeFit,
    VintageBridgeSpec,
};
use finstack_quant_core::schema::SchemaArtifact;
pub(super) const ARTIFACTS: &[SchemaArtifact] = &[
    econ_schema!(
        ArfimaFit,
        "arfima_fit",
        Output,
        "AR and MA coefficients by increasing lag, fractional order, mean, innovation variance, Gaussian likelihood and criteria, sample innovations and fitted levels from start, and forecasts and error variances from horizon one.",
        crate::arfima(&super::fractional::arfima())?
    ),
    econ_schema!(
        ArfimaSpec,
        "arfima_spec",
        Input,
        "Fit a stationary fractional ARIMA and forecast in level units.",
        super::fractional::arfima()
    ),
    econ_schema!(
        BayesianVarFit,
        "bayesian_var_fit",
        Output,
        "Posterior moments when conjugate, calibration results, chain settings, stability counts and pointwise median and tenth and ninetieth percentiles for parameters, predictive paths and requested structural responses, variance shares and historical contributions. Arrays use equation-major coefficients, row-major covariance, horizon then series for forecasts and time then response then shock for decompositions. Invalid or singular inputs, failed identification, excessive work or fewer than two accepted draws fail.",
        crate::bayesian_var(&super::bayesian_var::bayesian_var())?
    ),
    econ_schema!(
        BayesianVarSpec,
        "bayesian_var_spec",
        Input,
        "Sample a Bayesian VAR, predict future paths and optionally identify and decompose each draw.",
        super::bayesian_var::bayesian_var()
    ),
    econ_schema!(
        BekkFit,
        "bekk_fit",
        Output,
        "Dated conditional covariance and correlation matrices, Cholesky-standardized innovations, initial variance matrix, fitted parameters, maximum persistence, Gaussian log likelihood, iterations and forecast covariances. Matrix axes follow name order and covariance uses squared decimal returns per period.",
        crate::bekk(&super::conditional_covariance::bekk())?
    ),
    econ_schema!(
        BekkSpec,
        "bekk_spec",
        Input,
        "Filter or estimate scalar or diagonal BEKK conditional covariance for dated innovations.",
        super::conditional_covariance::bekk()
    ),
    econ_schema!(
        ComponentsFit,
        "components_fit",
        Output,
        "State names, estimates and scores in parameter order, fitted state specification, Gaussian likelihood, iteration and evaluation diagnostics, and conditional state and forecast paths. Likelihood omits missing cells and honors the requested initialization. Inference conditions on the fitted parameters.",
        crate::components(&super::components::components())?
    ),
    econ_schema!(
        ComponentsSpec,
        "components_spec",
        Input,
        "Fit local levels, local linear trends, drifting regressions or custom linear systems by Gaussian prediction-error likelihood.",
        super::components::components()
    ),
    econ_schema!(
        ConditionalVarianceFit,
        "conditional_variance_fit",
        Output,
        "Dated in-sample variances, standardized residuals, fitted parameters, persistence or fractional integration index, conditional likelihood, variance forecasts by horizon and next-step news impact in squared return units. Divergent exponential forecasts are null. Hessian and robust standard errors, score stability statistics and joint sign bias are reported when identifiable, with warnings for unavailable diagnostics.",
        crate::conditional_variance(&super::conditional_variance::conditional_variance())?
    ),
    econ_schema!(
        ConditionalVarianceSpec,
        "conditional_variance_spec",
        Input,
        "Filter or estimate univariate conditional variance models and diagnose standardized shocks.",
        super::conditional_variance::conditional_variance()
    ),
    econ_schema!(
        FactorSystemFit,
        "factor_system_fit",
        Output,
        "Training means and scales, selected release identifiers, filtered and smoothed factors, original-unit loadings, conditional cell estimates, innovation variances, factor transition coefficients by lag, response and predictor, innovation covariance, companion stability, latent forecasts with covariance, observation forecasts and intervals, latent and measured responses from impact. White errors enter at observation frequency and autoregressive errors aggregate from monthly states.",
        crate::factor_system(&super::factor_models::factor_system())?
    ),
    econ_schema!(
        FactorSystemSpec,
        "factor_system_spec",
        Input,
        "Fit restricted monthly factors to a dated release archive and project identified shocks into measured series.",
        super::factor_models::factor_system()
    ),
    econ_schema!(
        FactorVarFit,
        "factor_var_fit",
        Output,
        "System order, estimates and paths by probability or a single Gaussian path. Forecasts start at step one, responses at impact by horizon, response and shock. Latent factors precede observables in recursive shock order. Separate panel projections retain original units. Gibbs reports posterior means and draws. Quantile models report raw scenario crossings before any rearrangement.",
        crate::factor_var(&super::factor_var::factor_var())?
    ),
    econ_schema!(
        FactorVarSpec,
        "factor_var_spec",
        Input,
        "Estimate factor-augmented vector autoregressions and map responses to panel series.",
        super::factor_var::factor_var()
    ),
    econ_schema!(
        GarchMidasFit,
        "garch_midas_fit",
        Output,
        "Periods with full driver history, lag values and publication dates newest first, normalized beta weights, long-run variance in squared return units, dimensionless short multipliers, conditional variances and standardized residuals, one-step forecast, parameters, log likelihood and iteration count. No annualization.",
        crate::garch_midas(&super::conditional_covariance::garch_midas())?
    ),
    econ_schema!(
        GarchMidasSpec,
        "garch_midas_spec",
        Input,
        "Decompose dated innovation variance into short GARCH and slow MIDAS components.",
        super::conditional_covariance::garch_midas()
    ),
    econ_schema!(
        GeneralizedFactorsFit,
        "generalized_factors_fit",
        Output,
        "Time rows in names order give two-sided common components, one-sided common nowcasts and completed observations in original units, two-sided cycles and one-sided band_nowcasts as band-limited deviations in transformed units and a standardized coincident index. Integrated paths start from the initial row or local anchor. Final-window spectra, projectors, common covariance, optional rank decision, overlap and positive-semidefinite corrections describe the fit. Forecast rows begin one period after the final row. The fit records the resolved bandwidth and selected window. Optional cointegration gives normalized Johansen directions on common levels. Optional block_var gives block slopes, principal shock impacts and dynamic responses through the forecast horizon in input units (changes for integrated panels).",
        crate::generalized_factors(&super::generalized_factors::generalized_factors())?
    ),
    econ_schema!(
        GeneralizedFactorsSpec,
        "generalized_factors_spec",
        Input,
        "Recover generalized dynamic factors and ragged-panel nowcasts with Bartlett spectra.",
        super::generalized_factors::generalized_factors()
    ),
    econ_schema!(
        GroupedNewsFit,
        "grouped_news_fit",
        Output,
        "Individual publication weights, surprises, impacts and refitting effect, plus group totals in first appearance order, change and reconciliation residual in original target units.",
        crate::grouped_news(&super::vintages::grouped_news())?
    ),
    econ_schema!(
        GroupedNewsSpec,
        "grouped_news_spec",
        Input,
        "Reconcile publication groups against a mixed-frequency nowcast revision.",
        super::vintages::grouped_news()
    ),
    econ_schema!(
        LinearStateFit,
        "linear_state_fit",
        Output,
        "Date-major Kalman states, observation forecasts, conditional log likelihood and counted terms, prior moments, per-date information and conditioning diagnostics. Diffuse initialization uses flat initial coordinates and reports unresolved directions separately.",
        crate::linear_states(&super::linear_states::linear_states())?
    ),
    econ_schema!(
        LinearStateSpec,
        "linear_state_spec",
        Input,
        "Filter, smooth and forecast a masked linear Gaussian system with correlated disturbances.",
        super::linear_states::linear_states()
    ),
    econ_schema!(
        MemoryTestFit,
        "memory_test_fit",
        Output,
        "Fractional estimate d, bin settings and retained count, asymptotic standard error, two-sided normal test against null and regression standard error for GPH. Local Whittle reports boundary optima at ±0.5 without a normal test.",
        crate::memory_test(&super::fractional::memory_test())?
    ),
    econ_schema!(
        MemoryTestSpec,
        "memory_test_spec",
        Input,
        "Estimate fractional memory by log-periodogram regression or local Whittle likelihood.",
        super::fractional::memory_test()
    ),
    econ_schema!(
        MixedVarFit,
        "mixed_var_fit",
        Output,
        "Monthly conditional means and mapped observations from first_month through last_month plus horizon, dated source IDs, ordered Cholesky responses from impact at the first forecast month, corresponding aggregate responses, maximum absolute release error, optional target nowcast with predictive variance in squared mapped units and empirical percentiles and optional posterior paths. Numeric arrays are flat, date-major then series, with shock varying fastest for responses. Mapping returns null outside eligible dates or when the initial history is incomplete. Draws include parameter, latent and future innovation uncertainty.",
        crate::mixed_var(&super::mixed_frequency::mixed_var())?
    ),
    econ_schema!(
        MixedVarSpec,
        "mixed_var_spec",
        Input,
        "Fit a monthly VAR under exact mixed-frequency releases and nowcast an optional target.",
        super::mixed_frequency::mixed_var()
    ),
    econ_schema!(
        QuantileFactorsFit,
        "quantile_factors_fit",
        Output,
        "Fits in probability order with normalized scores, loadings, fitted values, conditional sandwich errors, rank criteria, PCA spanning diagnostics, convergence, original crossings, optional block test and direct growth quantiles, growth at risk and expected shortfall. Nonconverged iteration limits are reported. Unordered growth forecasts without rearrangement suppress tail summaries.",
        crate::quantile_factors(&super::factor_var::quantile_factors())?
    ),
    econ_schema!(
        QuantileFactorsSpec,
        "quantile_factors_spec",
        Input,
        "Extract quantile-specific factors and forecast growth at risk.",
        super::factor_var::quantile_factors()
    ),
    econ_schema!(
        RiccatiFit,
        "riccati_fit",
        Output,
        "Row-major limiting prior and filtered covariances, filtered and one-step prediction gains, innovation covariance, iteration count, relative residual and closed-loop spectral radius. Failure to converge or stabilize is an error.",
        crate::riccati(&super::linear_states::riccati())?
    ),
    econ_schema!(
        RiccatiSpec,
        "riccati_spec",
        Input,
        "Solve the discrete steady-state prediction covariance with a stability check.",
        super::linear_states::riccati()
    ),
    econ_schema!(
        SarimaFit,
        "sarima_fit",
        Output,
        "Selected order, coefficients and expanded polynomials, conditional regression uncertainty, aligned one-step innovations and variances starting at zero-based start, likelihood, information criteria, candidate diagnostics and forecast means, variances and Gaussian pointwise limits in original units. Intervals condition on fixed coefficients and future regressors. Invalid dimensions, unresolved innovations, inadmissible roots or no successful candidate cause failure. The seasonal_test and ordinary_tests fields report the selection statistics when requested.",
        crate::sarima(&super::seasonal_arima::sarima())?
    ),
    econ_schema!(
        SarimaSpec,
        "sarima_spec",
        Input,
        "Fit or evaluate a multiplicative seasonal ARIMA with optional level regressors and forecast restored levels.",
        super::seasonal_arima::sarima()
    ),
    econ_schema!(
        SeasonalComponents,
        "seasonal_components",
        Output,
        "Components, reconstructed original values and adjusted levels with seasonality and calendar effects removed.",
        crate::seasonal_reconstruction(&super::seasonal::seasonal_reconstruction())?
    ),
    econ_schema!(
        SeasonalFit,
        "seasonal_fit",
        Output,
        "Fitted SARIMA and selection details, dated effects and preadjusted series, chronological forecasts and backcasts, actual method and components on the original scale. Logs use multiplicative factors and median predictions. Calendar and seasonality are removed from adjusted values. Revision differences use full minus earlier adjusted values. Failed extraction returns a diagnostic without substituted components. X-11 diagnostics give actual spans, selection ratios and observation weights.",
        crate::seasonal_adjustment(&super::seasonal::seasonal_adjustment())?
    ),
    econ_schema!(
        SeasonalReconstructionSpec,
        "seasonal_reconstruction_spec",
        Input,
        "Recombine aligned trend, seasonal, irregular and optional calendar components.",
        super::seasonal::seasonal_reconstruction()
    ),
    econ_schema!(
        SeasonalSpec,
        "seasonal_spec",
        Input,
        "Adjust a complete monthly or quarterly series using regression with SARIMA errors and X-11 moving averages or canonical SEATS extraction.",
        super::seasonal::seasonal_adjustment()
    ),
    econ_schema!(
        SimulationSmootherFit,
        "simulation_smoother_fit",
        Output,
        "Exact smoothed means and same-date covariance blocks, draw moments in date then state order, lag-one covariance blocks ordered current state then previous state, chain diagnostics and optional paths in chain then draw order. Batch means give Monte Carlo errors and effective sample sizes. Undefined diagnostics are null.",
        crate::simulation_smoother(&super::posterior::simulation_smoother())?
    ),
    econ_schema!(
        SimulationSmootherSpec,
        "simulation_smoother_spec",
        Input,
        "Draw complete conditional Gaussian state paths with the Durbin–Koopman simulation smoother.",
        super::posterior::simulation_smoother()
    ),
    econ_schema!(
        SmoothTransitionFit,
        "smooth_transition_fit",
        Output,
        "Regime coefficients ordered by intercept and newest lag first, driver locations in input units, speed, weights, fitted levels, residuals, linearity and sequential tests, numerical diagnostics and optional recursive bootstrap forecast bands. Model selection uses the common fitted rows. Undefined auxiliary regressions and non-convergence fail the request.",
        crate::smooth_transition(&super::regimes::smooth_transition())?
    ),
    econ_schema!(
        SmoothTransitionSpec,
        "smooth_transition_spec",
        Input,
        "Fit a profiled smooth-transition autoregression and run third-order linearity and family-selection tests.",
        super::regimes::smooth_transition()
    ),
    econ_schema!(
        StaticFactorFit,
        "static_factor_fit",
        Output,
        "Ranks and spectra by block, scores by date, original-unit loadings by series, reconstructed levels and residuals. Optional forecasts include pointwise intervals and recursive panel responses to score innovations.",
        crate::static_factors(&super::factor_models::static_factors())?
    ),
    econ_schema!(
        StaticFactorSpec,
        "static_factor_spec",
        Input,
        "Extract block principal components with rank diagnostics and optional panel forecasts.",
        super::factor_models::static_factors()
    ),
    econ_schema!(
        StochasticVolatilityFit,
        "stochastic_volatility_fit",
        Output,
        "Parameter, latent log variance, conditional variance and predictive moments, standardized residuals and lag-one diagnostics. Retained rows run by chain then draw with parameters in prior order, log variance by date and future returns by horizon. Chain summaries give proposal failures. Batch-mean Monte Carlo errors, effective sample sizes and classical between-chain diagnostics are null when unavailable.",
        crate::stochastic_volatility(&super::posterior::stochastic_volatility())?
    ),
    econ_schema!(
        StochasticVolatilitySpec,
        "stochastic_volatility_spec",
        Input,
        "Fit stationary Gaussian or Student-t stochastic volatility with leverage and simulate future shocks.",
        super::posterior::stochastic_volatility()
    ),
    econ_schema!(
        SwitchingFit,
        "switching_fit",
        Output,
        "Model parameters, training likelihood and diagnostics, modeled periods, predicted, filtered and smoothed probabilities by date and state, the next state prior and optional simulated forecast summaries in outcome units. The smoother conditions on all rows. Estimated labels ascend by the regression mean at training-average predictors. Fixed labels follow supplied order. Retained draws are replication by horizon.",
        crate::markov_switching(&super::markov::markov_switching())?
    ),
    econ_schema!(
        SwitchingSpec,
        "switching_spec",
        Input,
        "Filter, smooth, fit and forecast a Gaussian Markov switching regression or centered autoregression.",
        super::markov::markov_switching()
    ),
    econ_schema!(
        ThresholdTestFit,
        "threshold_test_fit",
        Output,
        "Least-squares fit on the common lag and delay sample, residuals, robust supremum LM and Wald tests with Gaussian multiplier probabilities, and the inverted profile likelihood-ratio confidence set conditional on the selected delay. Low states include the cutoff. The profile preserves disconnected accepted cells. Forecasts use fixed parameters and centered regime residual draws.",
        crate::threshold_test(&super::regimes::threshold_test())?
    ),
    econ_schema!(
        ThresholdTestSpec,
        "threshold_test_spec",
        Input,
        "Fit a trimmed threshold regression or SETAR and test linearity over every admissible split.",
        super::regimes::threshold_test()
    ),
    econ_schema!(
        TvpVarFit,
        "tvp_var_fit",
        Output,
        "Training parameters, smoothed posterior means by date, stability frequencies, recursive responses and FEVD at requested dates, conditional forecasts with terminal parameters frozen, predictive summaries with future shocks and state variation, retention counts and optional paths. Response axes are horizon from zero, response and shock. An empty stability selection fails.",
        crate::tvp_var(&super::tvp_var::tvp_var())?
    ),
    econ_schema!(
        TvpVarSpec,
        "tvp_var_spec",
        Input,
        "Estimate a time-varying parameter VAR with optional stochastic covariance.",
        super::tvp_var::tvp_var()
    ),
    econ_schema!(
        VintageBridgeFit,
        "vintage_bridge_fit",
        Output,
        "Monthly source IDs in row order, interpolation and carry dates, training quarters, fitted coefficients, exclusions and the median estimate in target units, null without eligible equations.",
        crate::vintage_bridge(&super::vintages::vintage_bridge())?
    ),
    econ_schema!(
        VintageBridgeSpec,
        "vintage_bridge_spec",
        Input,
        "Estimate a quarterly target from lagged monthly indicators visible at one publication cutoff.",
        super::vintages::vintage_bridge()
    ),
];
