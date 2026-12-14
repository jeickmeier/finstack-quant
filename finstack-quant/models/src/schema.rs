//! Schema registry for the models crate.
//!
//! Every root serde contract the bindings exchange with a host is registered
//! here; the types it embeds are emitted as `$defs` of those roots. The
//! umbrella crate's `gen_models_schemas` binary writes one JSON Schema per
//! entry into this crate's `schemas/` directory, together with the
//! factor-owned contracts of the same family
//! (`finstack_quant_factor::schema::MODELS_ARTIFACTS`), and the WASM package
//! generates its TypeScript declarations from them. Render an entry with
//! [`SchemaArtifact::generate`](finstack_quant_core::schema::SchemaArtifact::generate).

use finstack_quant_core::schema::SchemaArtifact;

use crate::capture::{
    CaptureRequest, DistributionSummary, PathDataset, PathRequest, PricingCapture, TreeDataset,
    TreeWindow,
};
use crate::closed_form::{
    AsianPriceParams, BsGreeks, ForwardGreeks, OptionCalculation, OptionCalculationResult,
};
use crate::monte_carlo::pricer::lsmc::LsmcResult;
use crate::monte_carlo::simulate::{
    FbmSpec, PathSimulationSpec, PathSummary, ProcessSpec, SchemeSpec, TimeGridSpec,
};
use crate::types::{ExerciseStyle, OptionContractParams, OptionMarketParams, OptionType};
use crate::{
    correlation::CreditExposure,
    correlation::LatentFactorSpec,
    correlation::PortfolioLossConfig,
    correlation::PortfolioLossResult,
    correlation::RecoverySpec,
    correlation::TrancheLossStatistics,
    credit::CreditState,
    credit::DynamicRecoverySpec,
    credit::EndogenousHazardSpec,
    credit::EquityComparisonParams,
    credit::EquityDecision,
    credit::MertonModel,
    credit::MertonReport,
    credit::MertonReportRequest,
    credit::RatingFactorTable,
    credit::SimulatedPaths,
    credit::ToggleExerciseModel,
    credit::lgd::DownturnLgd,
    credit::lgd::EadCalculator,
    credit::lgd::SeniorityCalibration,
    credit::lgd::WorkoutLgd,
    credit::lgd::WorkoutLgdResult,
    credit::liability_management::ExchangeOffer,
    credit::liability_management::ExchangeOfferAnalysis,
    credit::liability_management::LmeAnalysis,
    credit::liability_management::LmeTerms,
    credit::migration::MigrationSimulator,
    credit::migration::RatingPath,
    credit::migration::RatingPaths,
    credit::migration::TransitionMatrix,
    credit::pd::MasterScale,
    credit::pd::MasterScaleResult,
    credit::pd::PdCycleParams,
    credit::pool::CorrelationStructure,
    credit::pool::PoolGranularity,
    credit::pool::StochasticDefaultSpec,
    credit::pool::StochasticPrepaySpec,
    credit::recovery_waterfall::RecoveryClaim,
    credit::recovery_waterfall::RecoveryWaterfallResult,
    credit::scoring::AltmanZDoublePrimeInput,
    credit::scoring::AltmanZPrimeInput,
    credit::scoring::AltmanZScoreInput,
    credit::scoring::CreditScoreReport,
    credit::scoring::CreditScoreRequest,
    credit::scoring::OhlsonOScoreInput,
    credit::scoring::ScoringResult,
    credit::scoring::ZmijewskiInput,
    fourier::cos::CosConfig,
    liquidity::AlmgrenChrissModel,
    liquidity::ExecutionTrajectory,
    liquidity::ImpactEstimate,
    liquidity::KyleLambdaModel,
    liquidity::LiquidationHorizon,
    liquidity::LiquidityProfile,
    liquidity::LiquidityTier,
    liquidity::LvarBangiaScalar,
    liquidity::TradeParams,
    monte_carlo::estimate::Estimate,
    monte_carlo::greeks::finite_diff::FiniteDiffEstimate,
    monte_carlo::greeks::gbm_european::GbmEuropeanFdSpec,
    monte_carlo::greeks::lrm::LrmGreeks,
    monte_carlo::payoff::asian::AveragingMethod,
    monte_carlo::pricer::heston::HestonMcSettings,
    monte_carlo::pricer::lsmc::LsmcSettings,
    monte_carlo::pricer::path_dependent::{AsianMcSettings, SobolProfile},
    monte_carlo::process::brownian::BrownianParams,
    monte_carlo::process::cheyette_rough::CheyetteRoughVolParams,
    monte_carlo::process::cir::CirParams,
    monte_carlo::process::gbm::GbmParams,
    monte_carlo::process::lmm::LmmParams,
    monte_carlo::process::local_vol::LocalVolParams,
    monte_carlo::process::multi_ou::MultiOuParams,
    monte_carlo::process::ou::HullWhite1FParams,
    monte_carlo::process::rough_bergomi::RoughBergomiParams,
    monte_carlo::process::rough_heston::RoughHestonParams,
    monte_carlo::process::schwartz_smith::SchwartzSmithParams,
    monte_carlo::results::{MonteCarloResult, Sampling},
    rates::dtsm::DieboldLi,
    rates::dtsm::YieldForecast,
    rates::dtsm::YieldPanel,
    rates::dtsm::YieldPca,
    rates::dtsm::YieldPcaView,
    rates::hull_white::HullWhiteCalibrationParams,
    rates::hull_white::HullWhiteParams,
    volatility::VolatilityConvention,
    volatility::arbitrage::ArbitrageCheckConfig,
    volatility::arbitrage::ArbitrageReport,
    volatility::heston::HestonParams,
    volatility::local_vol::LocalVolSurface,
    volatility::rough_heston::{RoughHestonControls, RoughHestonFourierParams},
    volatility::sabr::SabrCalibrationOutcome,
    volatility::sabr::SabrParameters,
    volatility::svi::SviParams,
};

/// The crate's complete schema registry.
pub const ARTIFACTS: &[SchemaArtifact] = &[
    finstack_quant_core::schema_artifact!(
        CaptureRequest,
        "models",
        "capture_request",
        Input,
        "Optional path and lattice diagnostics for the base price."
    ),
    finstack_quant_core::schema_artifact!(
        PathRequest,
        "models",
        "path_request",
        Input,
        "Selection and payload options for priced trajectories."
    ),
    finstack_quant_core::schema_artifact!(
        TreeWindow,
        "models",
        "tree_window",
        Input,
        "Bounded window of complete priced levels."
    ),
    finstack_quant_core::schema_artifact!(
        PricingCapture,
        "models",
        "pricing_capture",
        Output,
        "Complete base-price diagnostics or capture failure."
    ),
    finstack_quant_core::schema_artifact!(
        PathDataset,
        "models",
        "path_dataset",
        Output,
        "Actual priced trajectories and associated economic data."
    ),
    finstack_quant_core::schema_artifact!(
        TreeDataset,
        "models",
        "tree_dataset",
        Output,
        "Pricing lattice including observed actions and edges."
    ),
    finstack_quant_core::schema_artifact!(
        DistributionSummary,
        "models",
        "distribution_summary",
        Output,
        "Five-number summary of a named monetary population."
    ),
    finstack_quant_core::schema_artifact!(
        LsmcResult,
        "models",
        "lsmc_result",
        Output,
        "Least-squares Monte Carlo price estimate and fitted exercise diagnostics."
    ),
    finstack_quant_core::schema_artifact!(
        AlmgrenChrissModel,
        "models",
        "almgren_chriss_model",
        Input,
        "Almgren-Chriss (2001) market impact model."
    ),
    finstack_quant_core::schema_artifact!(
        AltmanZDoublePrimeInput,
        "models",
        "altman_z_double_prime_input",
        Input,
        "Input ratios for the Altman Z''-Score (non-manufacturing firms)."
    ),
    finstack_quant_core::schema_artifact!(
        AltmanZPrimeInput,
        "models",
        "altman_z_prime_input",
        Input,
        "Input ratios for the Altman Z'-Score (private firms)."
    ),
    finstack_quant_core::schema_artifact!(
        AltmanZScoreInput,
        "models",
        "altman_z_score_input",
        Input,
        "Input ratios for the original Altman Z-Score (1968)."
    ),
    finstack_quant_core::schema_artifact!(
        ArbitrageCheckConfig,
        "models",
        "arbitrage_check_config",
        Input,
        "Configuration for the arbitrage detection suite."
    ),
    finstack_quant_core::schema_artifact!(
        ArbitrageReport,
        "models",
        "arbitrage_report",
        Output,
        "Aggregated arbitrage report for a volatility surface."
    ),
    finstack_quant_core::schema_artifact!(
        AsianPriceParams,
        "models",
        "asian_price_params",
        Input,
        "Observed levels, projected forwards and payment terms for a discrete Asian option."
    ),
    finstack_quant_core::schema_artifact!(
        AsianMcSettings,
        "models",
        "asian_mc_settings",
        Input,
        "Simulation grid, averaging rule, future rows and observed levels for Asian pricing and Greeks."
    ),
    finstack_quant_core::schema_artifact!(
        AveragingMethod,
        "models",
        "averaging_method",
        Component,
        "Asian averaging method."
    ),
    finstack_quant_core::schema_artifact!(
        LsmcSettings,
        "models",
        "lsmc_settings",
        Input,
        "Explicit GBM exercise, fitting, sampling and reporting controls."
    ),
    finstack_quant_core::schema_artifact!(
        BrownianParams,
        "models",
        "brownian_params",
        Input,
        "Parameters for one-dimensional Brownian motion with drift."
    ),
    finstack_quant_core::schema_artifact!(
        BsGreeks,
        "models",
        "bs_greeks",
        Component,
        "Black–Scholes/Garman–Kohlhagen Greeks (per unit, not scaled by contract size)."
    ),
    finstack_quant_core::schema_artifact!(
        CheyetteRoughVolParams,
        "models",
        "cheyette_rough_vol_params",
        Input,
        "Cheyette + rough stochastic volatility model parameters."
    ),
    finstack_quant_core::schema_artifact!(
        CirParams,
        "models",
        "cir_params",
        Input,
        "CIR process parameters."
    ),
    finstack_quant_core::schema_artifact!(
        CorrelationStructure,
        "models",
        "correlation_structure",
        Component,
        "Correlation structure specification."
    ),
    finstack_quant_core::schema_artifact!(
        CosConfig,
        "models",
        "cos_config",
        Input,
        "COS method configuration."
    ),
    finstack_quant_core::schema_artifact!(
        OptionContractParams,
        "models",
        "option_contract_params",
        Input,
        "Spot, strike, carry, expiry and direction shared by option pricing models."
    ),
    finstack_quant_core::schema_artifact!(
        CreditExposure,
        "models",
        "credit_exposure",
        Component,
        "One name in a finite credit portfolio."
    ),
    finstack_quant_core::schema_artifact!(
        CreditScoreReport,
        "models",
        "credit_score_report",
        Output,
        "A scoring model's result and the default master-scale grade of its implied PD."
    ),
    finstack_quant_core::schema_artifact!(
        CreditScoreRequest,
        "models",
        "credit_score_request",
        Input,
        "One scoring model and its input ratios."
    ),
    finstack_quant_core::schema_artifact!(
        CreditState,
        "models",
        "credit_state",
        Component,
        "Observable credit state at a point in time."
    ),
    finstack_quant_core::schema_artifact!(
        DieboldLi,
        "models",
        "diebold_li",
        Component,
        "Diebold-Li (2006) dynamic Nelson-Siegel model."
    ),
    finstack_quant_core::schema_artifact!(
        DownturnLgd,
        "models",
        "downturn_lgd",
        Component,
        "Downturn LGD adjuster."
    ),
    finstack_quant_core::schema_artifact!(
        DynamicRecoverySpec,
        "models",
        "dynamic_recovery_spec",
        Input,
        "Specification for dynamic (notional-dependent) recovery rate."
    ),
    finstack_quant_core::schema_artifact!(
        EadCalculator,
        "models",
        "ead_calculator",
        Component,
        "Exposure at Default calculator."
    ),
    finstack_quant_core::schema_artifact!(
        EndogenousHazardSpec,
        "models",
        "endogenous_hazard_spec",
        Input,
        "Specification for endogenous (leverage-dependent) hazard rate."
    ),
    finstack_quant_core::schema_artifact!(
        EquityComparisonParams,
        "models",
        "equity_comparison_params",
        Input,
        "Explicit path, monitoring, work and replay controls for one PIK election."
    ),
    finstack_quant_core::schema_artifact!(
        EquityDecision,
        "models",
        "equity_decision",
        Output,
        "Paired cash and PIK action comparison at one eligible coupon."
    ),
    finstack_quant_core::schema_artifact!(
        Estimate,
        "models",
        "estimate",
        Output,
        "Numeric Monte Carlo estimate for discounted path values."
    ),
    finstack_quant_core::schema_artifact!(
        ExchangeOffer,
        "models",
        "exchange_offer",
        Input,
        "Terms of a distressed exchange offer, from the creditor's side."
    ),
    finstack_quant_core::schema_artifact!(
        ExchangeOfferAnalysis,
        "models",
        "exchange_offer_analysis",
        Output,
        "Hold-versus-tender economics of a distressed exchange offer."
    ),
    finstack_quant_core::schema_artifact!(
        ExecutionTrajectory,
        "models",
        "execution_trajectory",
        Output,
        "Bucketed inventory, execution costs and variance."
    ),
    finstack_quant_core::schema_artifact!(
        ExerciseStyle,
        "models",
        "exercise_style",
        Component,
        "Exercise schedule convention for option models."
    ),
    finstack_quant_core::schema_artifact!(
        FbmSpec,
        "models",
        "fbm_spec",
        Component,
        "Generator of the fractional increments consumed by the rough-volatility processes."
    ),
    finstack_quant_core::schema_artifact!(
        ForwardGreeks,
        "models",
        "forward_greeks",
        Component,
        "Undiscounted forward Greeks of a European option on a forward."
    ),
    finstack_quant_core::schema_artifact!(
        FiniteDiffEstimate,
        "models",
        "finite_diff_estimate",
        Output,
        "Paired finite-difference sensitivity, Student-t interval, actual stencil and work counts."
    ),
    finstack_quant_core::schema_artifact!(
        GbmEuropeanFdSpec,
        "models",
        "gbm_european_fd_spec",
        Input,
        "Inputs of the GBM European Monte Carlo finite-difference Greeks."
    ),
    finstack_quant_core::schema_artifact!(
        GbmParams,
        "models",
        "gbm_params",
        Input,
        "Geometric Brownian Motion parameters."
    ),
    finstack_quant_core::schema_artifact!(
        HestonMcSettings,
        "models",
        "heston_mc_settings",
        Input,
        "Monte Carlo run settings of the Heston European pricer."
    ),
    finstack_quant_core::schema_artifact!(
        HestonParams,
        "models",
        "heston_params",
        Input,
        "Heston stochastic volatility model parameters."
    ),
    finstack_quant_core::schema_artifact!(
        HullWhite1FParams,
        "models",
        "hull_white1_f_params",
        Input,
        "Validated Hull-White one-factor process parameters."
    ),
    finstack_quant_core::schema_artifact!(
        HullWhiteCalibrationParams,
        "models",
        "hull_white_calibration_params",
        Input,
        "Validated constant-parameter Hull-White one-factor model."
    ),
    finstack_quant_core::schema_artifact!(
        HullWhiteParams,
        "models",
        "hull_white_params",
        Input,
        "Hull-White parameters with piecewise-constant short-rate volatility."
    ),
    finstack_quant_core::schema_artifact!(
        ImpactEstimate,
        "models",
        "impact_estimate",
        Output,
        "Estimated market-impact execution *costs* from a trade."
    ),
    finstack_quant_core::schema_artifact!(
        KyleLambdaModel,
        "models",
        "kyle_lambda_model",
        Input,
        "Kyle (1985) price impact model."
    ),
    finstack_quant_core::schema_artifact!(
        LatentFactorSpec,
        "models",
        "latent_factor_spec",
        Input,
        "Factor model specification for configuration and serialization."
    ),
    finstack_quant_core::schema_artifact!(
        LiquidationHorizon,
        "models",
        "liquidation_horizon",
        Output,
        "Finite liquidation time in trading days or no capacity."
    ),
    finstack_quant_core::schema_artifact!(
        LiquidityProfile,
        "models",
        "liquidity_profile",
        Input,
        "Bid, ask and observed volume and spread statistics."
    ),
    finstack_quant_core::schema_artifact!(
        LiquidityTier,
        "models",
        "liquidity_tier",
        Component,
        "Liquidity tier classification based on days-to-liquidate."
    ),
    finstack_quant_core::schema_artifact!(
        LmeAnalysis,
        "models",
        "lme_analysis",
        Output,
        "Issuer-side economics of a liability management exercise."
    ),
    finstack_quant_core::schema_artifact!(
        LmeTerms,
        "models",
        "lme_terms",
        Input,
        "Terms of a liability management exercise, from the issuer's side."
    ),
    finstack_quant_core::schema_artifact!(
        LmmParams,
        "models",
        "lmm_params",
        Input,
        "Parameters for the LMM/BGM model."
    ),
    finstack_quant_core::schema_artifact!(
        LocalVolParams,
        "models",
        "local_vol_params",
        Input,
        "Rates and local volatility surface of the Dupire local-volatility process."
    ),
    finstack_quant_core::schema_artifact!(
        LocalVolSurface,
        "models",
        "local_vol_surface",
        Component,
        "Dupire local volatility on an expiry-by-strike grid."
    ),
    finstack_quant_core::schema_artifact!(
        LrmGreeks,
        "models",
        "lrm_greeks",
        Output,
        "Monte Carlo price with likelihood-ratio delta and vega from the same paths."
    ),
    finstack_quant_core::schema_artifact!(
        LvarBangiaScalar,
        "models",
        "lvar_bangia_scalar",
        Output,
        "Single-position VaR adjusted for a supplied stressed full spread."
    ),
    finstack_quant_core::schema_artifact!(
        MasterScale,
        "models",
        "master_scale",
        Component,
        "A master scale mapping continuous PDs to discrete rating grades."
    ),
    finstack_quant_core::schema_artifact!(
        MasterScaleResult,
        "models",
        "master_scale_result",
        Output,
        "Result of mapping a PD to a master scale grade."
    ),
    finstack_quant_core::schema_artifact!(
        MertonModel,
        "models",
        "merton_model",
        Input,
        "Merton structural credit model."
    ),
    finstack_quant_core::schema_artifact!(
        MertonReport,
        "models",
        "merton_report",
        Output,
        "One-call Merton report: model, term structure, grades and CDS terms."
    ),
    finstack_quant_core::schema_artifact!(
        MertonReportRequest,
        "models",
        "merton_report_request",
        Input,
        "Inputs of a Merton report: model source, horizons, CDS maturity and recovery."
    ),
    finstack_quant_core::schema_artifact!(
        MigrationSimulator,
        "models",
        "migration_simulator",
        Component,
        "Simulator for generating rating paths from a generator matrix."
    ),
    finstack_quant_core::schema_artifact!(
        MonteCarloResult,
        "models",
        "monte_carlo_result",
        Output,
        "Monte Carlo pricing result with optional captured paths."
    ),
    finstack_quant_core::schema_artifact!(
        MultiOuParams,
        "models",
        "multi_ou_params",
        Input,
        "Parameters for a multi-dimensional Ornstein-Uhlenbeck process."
    ),
    finstack_quant_core::schema_artifact!(
        OhlsonOScoreInput,
        "models",
        "ohlson_o_score_input",
        Input,
        "Input for the Ohlson O-Score logistic model (1980)."
    ),
    finstack_quant_core::schema_artifact!(
        OptionCalculation,
        "models",
        "option_calculation",
        Input,
        "One closed-form option calculation: a model with its terms and a price or implied-volatility solve."
    ),
    finstack_quant_core::schema_artifact!(
        OptionCalculationResult,
        "models",
        "option_calculation_result",
        Output,
        "Price, volatility and Greeks of one closed-form option calculation."
    ),
    finstack_quant_core::schema_artifact!(
        OptionMarketParams,
        "models",
        "option_market_params",
        Input,
        "Spot, strike, rates, volatility, expiry and payoff direction of an option model call."
    ),
    finstack_quant_core::schema_artifact!(
        OptionType,
        "models",
        "option_type",
        Component,
        "Option payoff direction used by analytical and numerical model engines."
    ),
    finstack_quant_core::schema_artifact!(
        PathSimulationSpec,
        "models",
        "path_simulation_spec",
        Input,
        "Complete, serializable description of one path simulation."
    ),
    finstack_quant_core::schema_artifact!(
        PathSummary,
        "models",
        "path_summary",
        Output,
        "Simulated paths on a shared time grid."
    ),
    finstack_quant_core::schema_artifact!(
        PdCycleParams,
        "models",
        "pd_cycle_params",
        Input,
        "Parameters for the Merton-Vasicek single-factor PiT/TtC conversion."
    ),
    finstack_quant_core::schema_artifact!(
        PoolGranularity,
        "models",
        "pool_granularity",
        Component,
        "AssetPool-granularity policy for the structured-credit default engine."
    ),
    finstack_quant_core::schema_artifact!(
        PortfolioLossConfig,
        "models",
        "portfolio_loss_config",
        Input,
        "Portfolio credit-loss simulation settings."
    ),
    finstack_quant_core::schema_artifact!(
        PortfolioLossResult,
        "models",
        "portfolio_loss_result",
        Output,
        "Portfolio credit-loss distribution and tail statistics."
    ),
    finstack_quant_core::schema_artifact!(
        ProcessSpec,
        "models",
        "process_spec",
        Input,
        "Stochastic process to simulate, with its parameters."
    ),
    finstack_quant_core::schema_artifact!(
        RatingFactorTable,
        "models",
        "rating_factor_table",
        Component,
        "Rating factor table for a specific rating-agency methodology."
    ),
    finstack_quant_core::schema_artifact!(
        RatingPath,
        "models",
        "rating_path",
        Component,
        "A simulated rating trajectory: sequence of (time, state_index) pairs."
    ),
    finstack_quant_core::schema_artifact!(
        RatingPaths,
        "models",
        "rating_paths",
        Output,
        "Batch of simulated rating migration paths produced by MigrationSimulator::simulate."
    ),
    finstack_quant_core::schema_artifact!(
        RecoveryClaim,
        "models",
        "recovery_claim",
        Component,
        "A claim participating in a recovery waterfall."
    ),
    finstack_quant_core::schema_artifact!(
        RecoverySpec,
        "models",
        "recovery_spec",
        Input,
        "Recovery model specification for configuration and serialization."
    ),
    finstack_quant_core::schema_artifact!(
        RecoveryWaterfallResult,
        "models",
        "recovery_waterfall_result",
        Output,
        "Result of allocating a distributable estate across claims."
    ),
    finstack_quant_core::schema_artifact!(
        RoughBergomiParams,
        "models",
        "rough_bergomi_params",
        Input,
        "rBergomi model parameters."
    ),
    finstack_quant_core::schema_artifact!(
        RoughHestonControls,
        "models",
        "rough_heston_controls",
        Input,
        "Absolute-premium and relative-time-value tolerances for rough Heston Fourier inversion."
    ),
    finstack_quant_core::schema_artifact!(
        RoughHestonFourierParams,
        "models",
        "rough_heston_fourier_params",
        Input,
        "Rough Heston model parameters for Fourier-based European option pricing."
    ),
    finstack_quant_core::schema_artifact!(
        RoughHestonParams,
        "models",
        "rough_heston_params",
        Input,
        "Rough Heston model parameters."
    ),
    finstack_quant_core::schema_artifact!(
        SabrCalibrationOutcome,
        "models",
        "sabr_calibration_outcome",
        Output,
        "Calibrated SABR parameters and deterministic solver diagnostics."
    ),
    finstack_quant_core::schema_artifact!(
        SabrParameters,
        "models",
        "sabr_parameters",
        Input,
        "SABR model parameters"
    ),
    finstack_quant_core::schema_artifact!(
        SchemeSpec,
        "models",
        "scheme_spec",
        Component,
        "Time-discretization scheme used to advance the process."
    ),
    finstack_quant_core::schema_artifact!(
        SchwartzSmithParams,
        "models",
        "schwartz_smith_params",
        Input,
        "Schwartz-Smith process parameters."
    ),
    finstack_quant_core::schema_artifact!(
        ScoringResult,
        "models",
        "scoring_result",
        Output,
        "Result from any academic scoring model."
    ),
    finstack_quant_core::schema_artifact!(
        SeniorityCalibration,
        "models",
        "seniority_calibration",
        Component,
        "Historical recovery calibration by seniority class."
    ),
    finstack_quant_core::schema_artifact!(
        SimulatedPaths,
        "models",
        "simulated_paths",
        Component,
        "Results from Monte Carlo path simulation."
    ),
    finstack_quant_core::schema_artifact!(
        StochasticDefaultSpec,
        "models",
        "stochastic_default_spec",
        Input,
        "Stochastic default model specification."
    ),
    finstack_quant_core::schema_artifact!(
        StochasticPrepaySpec,
        "models",
        "stochastic_prepay_spec",
        Input,
        "Stochastic prepayment model specification."
    ),
    finstack_quant_core::schema_artifact!(
        SviParams,
        "models",
        "svi_params",
        Input,
        "SVI (Stochastic Volatility Inspired) raw parameterization."
    ),
    finstack_quant_core::schema_artifact!(
        ToggleExerciseModel,
        "models",
        "toggle_exercise_model",
        Input,
        "Toggle exercise model for PIK/cash decision."
    ),
    finstack_quant_core::schema_artifact!(
        Sampling,
        "models",
        "sampling",
        Output,
        "Estimator units and optional Sobol block diagnostics."
    ),
    finstack_quant_core::schema_artifact!(
        SobolProfile,
        "models",
        "sobol_profile",
        Input,
        "Serial equal-block Sobol pricing controls."
    ),
    finstack_quant_core::schema_artifact!(
        TimeGridSpec,
        "models",
        "time_grid_spec",
        Input,
        "Explicit uniform grid or ordered model times for Monte Carlo simulation and pricing."
    ),
    finstack_quant_core::schema_artifact!(
        TradeParams,
        "models",
        "trade_params",
        Input,
        "Input parameters for a market impact calculation."
    ),
    finstack_quant_core::schema_artifact!(
        TrancheLossStatistics,
        "models",
        "tranche_loss_statistics",
        Output,
        "Loss statistics for one attachment/detachment tranche over a simulated pool loss distribution."
    ),
    finstack_quant_core::schema_artifact!(
        TransitionMatrix,
        "models",
        "transition_matrix",
        Component,
        "Row-stochastic N×N transition matrix representing migration probabilities over a fixed time horizon."
    ),
    finstack_quant_core::schema_artifact!(
        VolatilityConvention,
        "models",
        "volatility_convention",
        Component,
        "Volatility quoting convention."
    ),
    finstack_quant_core::schema_artifact!(
        WorkoutLgd,
        "models",
        "workout_lgd",
        Component,
        "Workout-based LGD model using a collateral-first recovery waterfall."
    ),
    finstack_quant_core::schema_artifact!(
        WorkoutLgdResult,
        "models",
        "workout_lgd_result",
        Output,
        "Outcome of evaluating a `WorkoutLgd` model at one exposure at default."
    ),
    finstack_quant_core::schema_artifact!(
        YieldForecast,
        "models",
        "yield_forecast",
        Output,
        "h-step ahead yield curve forecast with confidence bands."
    ),
    finstack_quant_core::schema_artifact!(
        YieldPanel,
        "models",
        "yield_panel",
        Component,
        "A panel of yield observations: rows = dates, columns = tenors."
    ),
    finstack_quant_core::schema_artifact!(
        YieldPca,
        "models",
        "yield_pca",
        Component,
        "PCA decomposition of yield curve changes."
    ),
    finstack_quant_core::schema_artifact!(
        YieldPcaView,
        "models",
        "yield_pca_view",
        Output,
        "Serializable view of the leading components of a `YieldPca` fit."
    ),
    finstack_quant_core::schema_artifact!(
        ZmijewskiInput,
        "models",
        "zmijewski_input",
        Input,
        "Input for the Zmijewski (1984) probit bankruptcy prediction model."
    ),
];
