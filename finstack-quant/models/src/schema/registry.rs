//! Model contracts registered with the workspace schema generator.

use super::{credit, lending, market, options, process, risk, simulation};
use finstack_quant_core::schema::SchemaArtifact;

use crate::capture::{
    CaptureRequest, DistributionSummary, PathDataset, PathRequest, PricingCapture, TreeDataset,
    TreeWindow,
};
use crate::closed_form::{
    AsianPriceParams, BsGreeks, DeltaHedgeLedger, DeltaHedgeRow, ForwardGreeks, OptionCalculation,
    OptionCalculationResult,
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
    liquidity::TradingLiquidity,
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
    )
    .with_examples(simulation::capture_request),
    finstack_quant_core::schema_artifact!(
        PathRequest,
        "models",
        "path_request",
        Input,
        "Selection and payload options for priced trajectories."
    )
    .with_examples(simulation::path_request),
    finstack_quant_core::schema_artifact!(
        TreeWindow,
        "models",
        "tree_window",
        Input,
        "Bounded window of complete priced levels."
    )
    .with_examples(simulation::tree_window),
    finstack_quant_core::schema_artifact!(
        PricingCapture,
        "models",
        "pricing_capture",
        Output,
        "Complete base-price diagnostics or capture failure."
    )
    .with_examples(simulation::pricing_capture),
    finstack_quant_core::schema_artifact!(
        PathDataset,
        "models",
        "path_dataset",
        Output,
        "Actual priced trajectories and associated economic data."
    )
    .with_examples(simulation::path_dataset),
    finstack_quant_core::schema_artifact!(
        TreeDataset,
        "models",
        "tree_dataset",
        Output,
        "Pricing lattice including observed actions and edges."
    )
    .with_examples(simulation::tree_dataset),
    finstack_quant_core::schema_artifact!(
        DistributionSummary,
        "models",
        "distribution_summary",
        Output,
        "Five-number summary of a named monetary population."
    )
    .with_examples(simulation::distribution_summary),
    finstack_quant_core::schema_artifact!(
        LsmcResult,
        "models",
        "lsmc_result",
        Output,
        "Least-squares Monte Carlo price estimate and fitted exercise diagnostics."
    )
    .with_examples(simulation::lsmc_result),
    finstack_quant_core::schema_artifact!(
        AlmgrenChrissModel,
        "models",
        "almgren_chriss_model",
        Input,
        "Almgren-Chriss (2001) market impact model."
    )
    .with_examples(risk::almgren_chriss_model),
    finstack_quant_core::schema_artifact!(
        AltmanZDoublePrimeInput,
        "models",
        "altman_z_double_prime_input",
        Input,
        "Input ratios for the Altman Z''-Score (non-manufacturing firms)."
    )
    .with_examples(lending::altman_z_double_prime_input),
    finstack_quant_core::schema_artifact!(
        AltmanZPrimeInput,
        "models",
        "altman_z_prime_input",
        Input,
        "Input ratios for the Altman Z'-Score (private firms)."
    )
    .with_examples(lending::altman_z_prime_input),
    finstack_quant_core::schema_artifact!(
        AltmanZScoreInput,
        "models",
        "altman_z_score_input",
        Input,
        "Input ratios for the original Altman Z-Score (1968)."
    )
    .with_examples(lending::altman_z_score_input),
    finstack_quant_core::schema_artifact!(
        ArbitrageCheckConfig,
        "models",
        "arbitrage_check_config",
        Input,
        "Configuration for the arbitrage detection suite."
    )
    .with_examples(market::arbitrage_check_config),
    finstack_quant_core::schema_artifact!(
        ArbitrageReport,
        "models",
        "arbitrage_report",
        Output,
        "Aggregated arbitrage report for a volatility surface."
    )
    .with_examples(market::arbitrage_report),
    finstack_quant_core::schema_artifact!(
        AsianPriceParams,
        "models",
        "asian_price_params",
        Input,
        "Observed levels, projected forwards and payment terms for a discrete Asian option."
    )
    .with_examples(options::asian_price_params),
    finstack_quant_core::schema_artifact!(
        AsianMcSettings,
        "models",
        "asian_mc_settings",
        Input,
        "Simulation grid, averaging rule, future rows and observed levels for Asian pricing and Greeks."
    )
    .with_examples(simulation::asian_mc_settings),
    finstack_quant_core::schema_artifact!(
        AveragingMethod,
        "models",
        "averaging_method",
        Component,
        "Asian averaging method."
    )
    .with_examples(simulation::averaging_method),
    finstack_quant_core::schema_artifact!(
        LsmcSettings,
        "models",
        "lsmc_settings",
        Input,
        "Explicit GBM exercise, fitting, sampling and reporting controls."
    )
    .with_examples(simulation::lsmc_settings),
    finstack_quant_core::schema_artifact!(
        BrownianParams,
        "models",
        "brownian_params",
        Input,
        "Parameters for one-dimensional Brownian motion with drift."
    )
    .with_examples(process::brownian_params),
    finstack_quant_core::schema_artifact!(
        BsGreeks,
        "models",
        "bs_greeks",
        Component,
        "Black–Scholes/Garman–Kohlhagen Greeks (per unit, not scaled by contract size)."
    )
    .with_examples(options::bs_greeks),
    finstack_quant_core::schema_artifact!(
        DeltaHedgeLedger,
        "models",
        "delta_hedge_ledger",
        Output,
        "Dated ledger of a financed, delta-hedged option position."
    )
    .with_examples(options::delta_hedge_ledger),
    finstack_quant_core::schema_artifact!(
        DeltaHedgeRow,
        "models",
        "delta_hedge_row",
        Component,
        "One date of a delta-hedge ledger."
    )
    .with_examples(options::delta_hedge_row),
    finstack_quant_core::schema_artifact!(
        CheyetteRoughVolParams,
        "models",
        "cheyette_rough_vol_params",
        Input,
        "Cheyette + rough stochastic volatility model parameters."
    )
    .with_examples(process::cheyette_rough_vol_params),
    finstack_quant_core::schema_artifact!(
        CirParams,
        "models",
        "cir_params",
        Input,
        "CIR process parameters."
    )
    .with_examples(process::cir_params),
    finstack_quant_core::schema_artifact!(
        CorrelationStructure,
        "models",
        "correlation_structure",
        Component,
        "Correlation structure specification."
    )
    .with_examples(risk::correlation_structure),
    finstack_quant_core::schema_artifact!(
        CosConfig,
        "models",
        "cos_config",
        Input,
        "COS method configuration."
    )
    .with_examples(market::cos_config),
    finstack_quant_core::schema_artifact!(
        OptionContractParams,
        "models",
        "option_contract_params",
        Input,
        "Spot, strike, carry, expiry and direction shared by option pricing models."
    )
    .with_examples(options::option_contract_params),
    finstack_quant_core::schema_artifact!(
        CreditExposure,
        "models",
        "credit_exposure",
        Component,
        "One name in a finite credit portfolio."
    )
    .with_examples(risk::credit_exposure),
    finstack_quant_core::schema_artifact!(
        CreditScoreReport,
        "models",
        "credit_score_report",
        Output,
        "A scoring model's result and the default master-scale grade of its implied PD."
    )
    .with_examples(lending::credit_score_report),
    finstack_quant_core::schema_artifact!(
        CreditScoreRequest,
        "models",
        "credit_score_request",
        Input,
        "One scoring model and its input ratios."
    )
    .with_examples(lending::credit_score_request),
    finstack_quant_core::schema_artifact!(
        CreditState,
        "models",
        "credit_state",
        Component,
        "Observable credit state at a point in time."
    )
    .with_examples(credit::credit_state),
    finstack_quant_core::schema_artifact!(
        DieboldLi,
        "models",
        "diebold_li",
        Component,
        "Diebold-Li (2006) dynamic Nelson-Siegel model."
    )
    .with_examples(market::diebold_li),
    finstack_quant_core::schema_artifact!(
        DownturnLgd,
        "models",
        "downturn_lgd",
        Component,
        "Downturn LGD adjuster."
    )
    .with_examples(lending::downturn_lgd),
    finstack_quant_core::schema_artifact!(
        DynamicRecoverySpec,
        "models",
        "dynamic_recovery_spec",
        Input,
        "Specification for dynamic (notional-dependent) recovery rate."
    )
    .with_examples(credit::dynamic_recovery_spec),
    finstack_quant_core::schema_artifact!(
        EadCalculator,
        "models",
        "ead_calculator",
        Component,
        "Exposure at Default calculator."
    )
    .with_examples(lending::ead_calculator),
    finstack_quant_core::schema_artifact!(
        EndogenousHazardSpec,
        "models",
        "endogenous_hazard_spec",
        Input,
        "Specification for endogenous (leverage-dependent) hazard rate."
    )
    .with_examples(credit::endogenous_hazard_spec),
    finstack_quant_core::schema_artifact!(
        EquityComparisonParams,
        "models",
        "equity_comparison_params",
        Input,
        "Explicit path, monitoring, work and replay controls for one PIK election."
    )
    .with_examples(credit::equity_comparison_params),
    finstack_quant_core::schema_artifact!(
        EquityDecision,
        "models",
        "equity_decision",
        Output,
        "Paired cash and PIK action comparison at one eligible coupon."
    )
    .with_examples(credit::equity_decision),
    finstack_quant_core::schema_artifact!(
        Estimate,
        "models",
        "estimate",
        Output,
        "Numeric Monte Carlo estimate for discounted path values."
    )
    .with_examples(simulation::estimate),
    finstack_quant_core::schema_artifact!(
        ExchangeOffer,
        "models",
        "exchange_offer",
        Input,
        "Terms of a distressed exchange offer, from the creditor's side."
    )
    .with_examples(lending::exchange_offer),
    finstack_quant_core::schema_artifact!(
        ExchangeOfferAnalysis,
        "models",
        "exchange_offer_analysis",
        Output,
        "Hold-versus-tender economics of a distressed exchange offer."
    )
    .with_examples(lending::exchange_offer_analysis),
    finstack_quant_core::schema_artifact!(
        ExecutionTrajectory,
        "models",
        "execution_trajectory",
        Output,
        "Bucketed inventory, execution costs and variance."
    )
    .with_examples(risk::execution_trajectory),
    finstack_quant_core::schema_artifact!(
        ExerciseStyle,
        "models",
        "exercise_style",
        Component,
        "Exercise schedule convention for option models."
    )
    .with_examples(options::exercise_style),
    finstack_quant_core::schema_artifact!(
        FbmSpec,
        "models",
        "fbm_spec",
        Component,
        "Generator of the fractional increments consumed by the rough-volatility processes."
    )
    .with_examples(process::fbm_spec),
    finstack_quant_core::schema_artifact!(
        ForwardGreeks,
        "models",
        "forward_greeks",
        Component,
        "Undiscounted forward Greeks of a European option on a forward."
    )
    .with_examples(options::forward_greeks),
    finstack_quant_core::schema_artifact!(
        FiniteDiffEstimate,
        "models",
        "finite_diff_estimate",
        Output,
        "Paired finite-difference sensitivity, Student-t interval, actual stencil and work counts."
    )
    .with_examples(simulation::finite_diff_estimate),
    finstack_quant_core::schema_artifact!(
        GbmEuropeanFdSpec,
        "models",
        "gbm_european_fd_spec",
        Input,
        "Inputs of the GBM European Monte Carlo finite-difference Greeks."
    )
    .with_examples(simulation::gbm_european_fd_spec),
    finstack_quant_core::schema_artifact!(
        GbmParams,
        "models",
        "gbm_params",
        Input,
        "Geometric Brownian Motion parameters."
    )
    .with_examples(process::gbm_params),
    finstack_quant_core::schema_artifact!(
        HestonMcSettings,
        "models",
        "heston_mc_settings",
        Input,
        "Monte Carlo run settings of the Heston European pricer."
    )
    .with_examples(simulation::heston_mc_settings),
    finstack_quant_core::schema_artifact!(
        HestonParams,
        "models",
        "heston_params",
        Input,
        "Heston stochastic volatility model parameters."
    )
    .with_examples(market::heston_params),
    finstack_quant_core::schema_artifact!(
        HullWhite1FParams,
        "models",
        "hull_white1_f_params",
        Input,
        "Validated Hull-White one-factor process parameters."
    )
    .with_examples(process::hull_white1_f_params),
    finstack_quant_core::schema_artifact!(
        HullWhiteCalibrationParams,
        "models",
        "hull_white_calibration_params",
        Input,
        "Validated constant-parameter Hull-White one-factor model."
    )
    .with_examples(market::hull_white_calibration_params),
    finstack_quant_core::schema_artifact!(
        HullWhiteParams,
        "models",
        "hull_white_params",
        Input,
        "Hull-White parameters with piecewise-constant short-rate volatility."
    )
    .with_examples(market::hull_white_params),
    finstack_quant_core::schema_artifact!(
        ImpactEstimate,
        "models",
        "impact_estimate",
        Output,
        "Estimated market-impact execution *costs* from a trade."
    )
    .with_examples(risk::impact_estimate),
    finstack_quant_core::schema_artifact!(
        KyleLambdaModel,
        "models",
        "kyle_lambda_model",
        Input,
        "Kyle (1985) price impact model."
    )
    .with_examples(risk::kyle_lambda_model),
    finstack_quant_core::schema_artifact!(
        LatentFactorSpec,
        "models",
        "latent_factor_spec",
        Input,
        "Factor model specification for configuration and serialization."
    )
    .with_examples(risk::latent_factor_spec),
    finstack_quant_core::schema_artifact!(
        LiquidationHorizon,
        "models",
        "liquidation_horizon",
        Output,
        "Finite liquidation time in trading days or no capacity."
    )
    .with_examples(risk::liquidation_horizon),
    finstack_quant_core::schema_artifact!(
        LiquidityProfile,
        "models",
        "liquidity_profile",
        Input,
        "Bid, ask and observed volume and spread statistics."
    )
    .with_examples(risk::liquidity_profile),
    finstack_quant_core::schema_artifact!(
        LiquidityTier,
        "models",
        "liquidity_tier",
        Component,
        "Liquidity tier classification based on days-to-liquidate."
    )
    .with_examples(risk::liquidity_tier),
    finstack_quant_core::schema_artifact!(
        LmeAnalysis,
        "models",
        "lme_analysis",
        Output,
        "Issuer-side economics of a liability management exercise."
    )
    .with_examples(lending::lme_analysis),
    finstack_quant_core::schema_artifact!(
        LmeTerms,
        "models",
        "lme_terms",
        Input,
        "Terms of a liability management exercise, from the issuer's side."
    )
    .with_examples(lending::lme_terms),
    finstack_quant_core::schema_artifact!(
        LmmParams,
        "models",
        "lmm_params",
        Input,
        "Parameters for the LMM/BGM model."
    )
    .with_examples(process::lmm_params),
    finstack_quant_core::schema_artifact!(
        LocalVolParams,
        "models",
        "local_vol_params",
        Input,
        "Rates and local volatility surface of the Dupire local-volatility process."
    )
    .with_examples(process::local_vol_params),
    finstack_quant_core::schema_artifact!(
        LocalVolSurface,
        "models",
        "local_vol_surface",
        Component,
        "Dupire local volatility on an expiry-by-strike grid."
    )
    .with_examples(market::local_vol_surface),
    finstack_quant_core::schema_artifact!(
        LrmGreeks,
        "models",
        "lrm_greeks",
        Output,
        "Monte Carlo price with likelihood-ratio delta and vega from the same paths."
    )
    .with_examples(simulation::lrm_greeks),
    finstack_quant_core::schema_artifact!(
        LvarBangiaScalar,
        "models",
        "lvar_bangia_scalar",
        Output,
        "Single-position VaR adjusted for a supplied stressed full spread."
    )
    .with_examples(risk::lvar_bangia_scalar),
    finstack_quant_core::schema_artifact!(
        MasterScale,
        "models",
        "master_scale",
        Component,
        "A master scale mapping continuous PDs to discrete rating grades."
    )
    .with_examples(credit::master_scale),
    finstack_quant_core::schema_artifact!(
        MasterScaleResult,
        "models",
        "master_scale_result",
        Output,
        "Result of mapping a PD to a master scale grade."
    )
    .with_examples(credit::master_scale_result),
    finstack_quant_core::schema_artifact!(
        MertonModel,
        "models",
        "merton_model",
        Input,
        "Merton structural credit model."
    )
    .with_examples(credit::merton_model),
    finstack_quant_core::schema_artifact!(
        MertonReport,
        "models",
        "merton_report",
        Output,
        "One-call Merton report: model, term structure, grades and CDS terms."
    )
    .with_examples(credit::merton_report),
    finstack_quant_core::schema_artifact!(
        MertonReportRequest,
        "models",
        "merton_report_request",
        Input,
        "Inputs of a Merton report: model source, horizons, CDS maturity and recovery."
    )
    .with_examples(credit::merton_report_request),
    finstack_quant_core::schema_artifact!(
        MigrationSimulator,
        "models",
        "migration_simulator",
        Component,
        "Simulator for generating rating paths from a generator matrix."
    )
    .with_examples(credit::migration_simulator),
    finstack_quant_core::schema_artifact!(
        MonteCarloResult,
        "models",
        "monte_carlo_result",
        Output,
        "Monte Carlo pricing result with optional captured paths."
    )
    .with_examples(simulation::monte_carlo_result),
    finstack_quant_core::schema_artifact!(
        MultiOuParams,
        "models",
        "multi_ou_params",
        Input,
        "Parameters for a multi-dimensional Ornstein-Uhlenbeck process."
    )
    .with_examples(process::multi_ou_params),
    finstack_quant_core::schema_artifact!(
        OhlsonOScoreInput,
        "models",
        "ohlson_o_score_input",
        Input,
        "Input for the Ohlson O-Score logistic model (1980)."
    )
    .with_examples(lending::ohlson_o_score_input),
    finstack_quant_core::schema_artifact!(
        OptionCalculation,
        "models",
        "option_calculation",
        Input,
        "One closed-form option calculation: a model with its terms and a price or implied-volatility solve."
    )
    .with_examples(options::option_calculation),
    finstack_quant_core::schema_artifact!(
        OptionCalculationResult,
        "models",
        "option_calculation_result",
        Output,
        "Price, volatility and Greeks of one closed-form option calculation."
    )
    .with_examples(options::option_calculation_result),
    finstack_quant_core::schema_artifact!(
        OptionMarketParams,
        "models",
        "option_market_params",
        Input,
        "Spot, strike, rates, volatility, expiry and payoff direction of an option model call."
    )
    .with_examples(options::option_market_params),
    finstack_quant_core::schema_artifact!(
        OptionType,
        "models",
        "option_type",
        Component,
        "Option payoff direction used by analytical and numerical model engines."
    )
    .with_examples(options::option_type),
    finstack_quant_core::schema_artifact!(
        PathSimulationSpec,
        "models",
        "path_simulation_spec",
        Input,
        "Complete, serializable description of one path simulation."
    )
    .with_examples(process::path_simulation_spec),
    finstack_quant_core::schema_artifact!(
        PathSummary,
        "models",
        "path_summary",
        Output,
        "Simulated paths on a shared time grid."
    )
    .with_examples(process::path_summary),
    finstack_quant_core::schema_artifact!(
        PdCycleParams,
        "models",
        "pd_cycle_params",
        Input,
        "Parameters for the Merton-Vasicek single-factor PiT/TtC conversion."
    )
    .with_examples(credit::pd_cycle_params),
    finstack_quant_core::schema_artifact!(
        PoolGranularity,
        "models",
        "pool_granularity",
        Component,
        "AssetPool-granularity policy for the structured-credit default engine."
    )
    .with_examples(risk::pool_granularity),
    finstack_quant_core::schema_artifact!(
        PortfolioLossConfig,
        "models",
        "portfolio_loss_config",
        Input,
        "Portfolio credit-loss simulation settings."
    )
    .with_examples(risk::portfolio_loss_config),
    finstack_quant_core::schema_artifact!(
        PortfolioLossResult,
        "models",
        "portfolio_loss_result",
        Output,
        "Portfolio credit-loss distribution and tail statistics."
    )
    .with_examples(risk::portfolio_loss_result),
    finstack_quant_core::schema_artifact!(
        ProcessSpec,
        "models",
        "process_spec",
        Input,
        "Stochastic process to simulate, with its parameters."
    )
    .with_examples(process::process_spec),
    finstack_quant_core::schema_artifact!(
        RatingFactorTable,
        "models",
        "rating_factor_table",
        Component,
        "Rating factor table for a specific rating-agency methodology."
    )
    .with_examples(credit::rating_factor_table),
    finstack_quant_core::schema_artifact!(
        RatingPath,
        "models",
        "rating_path",
        Component,
        "A simulated rating trajectory: sequence of (time, state_index) pairs."
    )
    .with_examples(credit::rating_path),
    finstack_quant_core::schema_artifact!(
        RatingPaths,
        "models",
        "rating_paths",
        Output,
        "Batch of simulated rating migration paths produced by MigrationSimulator::simulate."
    )
    .with_examples(credit::rating_paths),
    finstack_quant_core::schema_artifact!(
        RecoveryClaim,
        "models",
        "recovery_claim",
        Component,
        "A claim participating in a recovery waterfall."
    )
    .with_examples(lending::recovery_claim),
    finstack_quant_core::schema_artifact!(
        RecoverySpec,
        "models",
        "recovery_spec",
        Input,
        "Recovery model specification for configuration and serialization."
    )
    .with_examples(risk::recovery_spec),
    finstack_quant_core::schema_artifact!(
        RecoveryWaterfallResult,
        "models",
        "recovery_waterfall_result",
        Output,
        "Result of allocating a distributable estate across claims."
    )
    .with_examples(lending::recovery_waterfall_result),
    finstack_quant_core::schema_artifact!(
        RoughBergomiParams,
        "models",
        "rough_bergomi_params",
        Input,
        "rBergomi model parameters."
    )
    .with_examples(process::rough_bergomi_params),
    finstack_quant_core::schema_artifact!(
        RoughHestonControls,
        "models",
        "rough_heston_controls",
        Input,
        "Absolute-premium and relative-time-value tolerances for rough Heston Fourier inversion."
    )
    .with_examples(market::rough_heston_controls),
    finstack_quant_core::schema_artifact!(
        RoughHestonFourierParams,
        "models",
        "rough_heston_fourier_params",
        Input,
        "Rough Heston model parameters for Fourier-based European option pricing."
    )
    .with_examples(market::rough_heston_fourier_params),
    finstack_quant_core::schema_artifact!(
        RoughHestonParams,
        "models",
        "rough_heston_params",
        Input,
        "Rough Heston model parameters."
    )
    .with_examples(process::rough_heston_params),
    finstack_quant_core::schema_artifact!(
        SabrCalibrationOutcome,
        "models",
        "sabr_calibration_outcome",
        Output,
        "Calibrated SABR parameters and deterministic solver diagnostics."
    )
    .with_examples(market::sabr_calibration_outcome),
    finstack_quant_core::schema_artifact!(
        SabrParameters,
        "models",
        "sabr_parameters",
        Input,
        "SABR model parameters"
    )
    .with_examples(market::sabr_parameters),
    finstack_quant_core::schema_artifact!(
        SchemeSpec,
        "models",
        "scheme_spec",
        Component,
        "Time-discretization scheme used to advance the process."
    )
    .with_examples(process::scheme_spec),
    finstack_quant_core::schema_artifact!(
        SchwartzSmithParams,
        "models",
        "schwartz_smith_params",
        Input,
        "Schwartz-Smith process parameters."
    )
    .with_examples(process::schwartz_smith_params),
    finstack_quant_core::schema_artifact!(
        ScoringResult,
        "models",
        "scoring_result",
        Output,
        "Result from any academic scoring model."
    )
    .with_examples(lending::scoring_result),
    finstack_quant_core::schema_artifact!(
        SeniorityCalibration,
        "models",
        "seniority_calibration",
        Component,
        "Historical recovery calibration by seniority class."
    )
    .with_examples(lending::seniority_calibration),
    finstack_quant_core::schema_artifact!(
        SimulatedPaths,
        "models",
        "simulated_paths",
        Component,
        "Results from Monte Carlo path simulation."
    )
    .with_examples(credit::simulated_paths),
    finstack_quant_core::schema_artifact!(
        StochasticDefaultSpec,
        "models",
        "stochastic_default_spec",
        Input,
        "Stochastic default model specification."
    )
    .with_examples(risk::stochastic_default_spec),
    finstack_quant_core::schema_artifact!(
        StochasticPrepaySpec,
        "models",
        "stochastic_prepay_spec",
        Input,
        "Stochastic prepayment model specification."
    )
    .with_examples(risk::stochastic_prepay_spec),
    finstack_quant_core::schema_artifact!(
        SviParams,
        "models",
        "svi_params",
        Input,
        "SVI (Stochastic Volatility Inspired) raw parameterization."
    )
    .with_examples(market::svi_params),
    finstack_quant_core::schema_artifact!(
        ToggleExerciseModel,
        "models",
        "toggle_exercise_model",
        Input,
        "Toggle exercise model for PIK/cash decision."
    )
    .with_examples(credit::toggle_exercise_model),
    finstack_quant_core::schema_artifact!(
        Sampling,
        "models",
        "sampling",
        Output,
        "Estimator units and optional Sobol block diagnostics."
    )
    .with_examples(process::sampling),
    finstack_quant_core::schema_artifact!(
        SobolProfile,
        "models",
        "sobol_profile",
        Input,
        "Serial equal-block Sobol pricing controls."
    )
    .with_examples(process::sobol_profile),
    finstack_quant_core::schema_artifact!(
        TimeGridSpec,
        "models",
        "time_grid_spec",
        Input,
        "Explicit uniform grid or ordered model times for Monte Carlo simulation and pricing."
    )
    .with_examples(process::time_grid_spec),
    finstack_quant_core::schema_artifact!(
        TradeParams,
        "models",
        "trade_params",
        Input,
        "Input parameters for a market impact calculation."
    )
    .with_examples(risk::trade_params),
    finstack_quant_core::schema_artifact!(
        TradingLiquidity,
        "models",
        "trading_liquidity",
        Output,
        "Spread, illiquidity and volume measures read from a daily close and volume history."
    )
    .with_examples(risk::trading_liquidity),
    finstack_quant_core::schema_artifact!(
        TrancheLossStatistics,
        "models",
        "tranche_loss_statistics",
        Output,
        "Loss statistics for one attachment/detachment tranche over a simulated pool loss distribution."
    )
    .with_examples(risk::tranche_loss_statistics),
    finstack_quant_core::schema_artifact!(
        TransitionMatrix,
        "models",
        "transition_matrix",
        Component,
        "Row-stochastic N×N transition matrix representing migration probabilities over a fixed time horizon."
    )
    .with_examples(credit::transition_matrix),
    finstack_quant_core::schema_artifact!(
        VolatilityConvention,
        "models",
        "volatility_convention",
        Component,
        "Volatility quoting convention."
    )
    .with_examples(market::volatility_convention),
    finstack_quant_core::schema_artifact!(
        WorkoutLgd,
        "models",
        "workout_lgd",
        Component,
        "Workout-based LGD model using a collateral-first recovery waterfall."
    )
    .with_examples(lending::workout_lgd),
    finstack_quant_core::schema_artifact!(
        WorkoutLgdResult,
        "models",
        "workout_lgd_result",
        Output,
        "Outcome of evaluating a `WorkoutLgd` model at one exposure at default."
    )
    .with_examples(lending::workout_lgd_result),
    finstack_quant_core::schema_artifact!(
        YieldForecast,
        "models",
        "yield_forecast",
        Output,
        "h-step ahead yield curve forecast with confidence bands."
    )
    .with_examples(market::yield_forecast),
    finstack_quant_core::schema_artifact!(
        YieldPanel,
        "models",
        "yield_panel",
        Component,
        "A panel of yield observations: rows = dates, columns = tenors."
    )
    .with_examples(market::yield_panel),
    finstack_quant_core::schema_artifact!(
        YieldPca,
        "models",
        "yield_pca",
        Component,
        "PCA decomposition of yield curve changes."
    )
    .with_examples(market::yield_pca),
    finstack_quant_core::schema_artifact!(
        YieldPcaView,
        "models",
        "yield_pca_view",
        Output,
        "Serializable view of the leading components of a `YieldPca` fit."
    )
    .with_examples(market::yield_pca_view),
    finstack_quant_core::schema_artifact!(
        ZmijewskiInput,
        "models",
        "zmijewski_input",
        Input,
        "Input for the Zmijewski (1984) probit bankruptcy prediction model."
    )
    .with_examples(lending::zmijewski_input),
];
