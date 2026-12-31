//! Model contracts registered with the workspace schema generator.

use super::{credit, lending, market, options, process, risk, simulation};
use finstack_quant_core::schema::SchemaArtifact;

use crate::capture::{
    CaptureRequest, DistributionSummary, PathDataset, PathRequest, PricingCapture, TreeDataset,
    TreeWindow,
};
use crate::closed_form::{
    AsianPriceParams, BsGreeks, DeltaHedgeLedger, DeltaHedgeRow, ForwardGreeks,
    LookbackPriceParams, OptionCalculation, OptionCalculationResult, QuantoPriceParams,
};
use crate::monte_carlo::pricer::lsmc::LsmcResult;
use crate::monte_carlo::simulate::{
    PathSimulationSpec, PathSummary, ProcessSpec, SchemeSpec, TimeGridSpec,
};
use crate::types::{ExerciseStyle, OptionContractParams, OptionMarketParams, OptionType};
use crate::{
    correlation::CreditExposure,
    correlation::LatentFactorSpec,
    correlation::PortfolioLossConfig,
    correlation::PortfolioLossResult,
    correlation::RecoverySpec,
    correlation::TrancheLossStatistics,
    credit::CdsProxyFit,
    credit::CreditState,
    credit::DynamicRecoverySpec,
    credit::EndogenousHazardSpec,
    credit::EquityComparisonParams,
    credit::EquityDecision,
    credit::MertonHazardTerms,
    credit::MertonModel,
    credit::MertonPdControls,
    credit::MertonPdDiagnostics,
    credit::MertonReport,
    credit::MertonReportRequest,
    credit::RatingFactorTable,
    credit::SimulatedPaths,
    credit::ToggleExerciseModel,
    credit::entity_recovery::EntityRecovery,
    credit::entity_recovery::RecoveryStructure,
    credit::lgd::DownturnLgd,
    credit::lgd::EadCalculator,
    credit::lgd::SeniorityCalibration,
    credit::lgd::WorkoutLgd,
    credit::lgd::WorkoutLgdResult,
    credit::liability_management::ExchangeOffer,
    credit::liability_management::ExchangeOfferAnalysis,
    credit::liability_management::LmeAnalysis,
    credit::liability_management::LmeTerms,
    credit::lme_recovery::LmeRecovery,
    credit::lme_recovery::LmeStep,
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
    credit::scoring::AltmanZDoublePrimeInput,
    credit::scoring::AltmanZPrimeInput,
    credit::scoring::AltmanZScoreInput,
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

// Registry rows: kind, contract type, example function, description. The example
// function's name is also the schema's file stem.
macro_rules! artifacts {
    ($($kind:ident $ty:ident = $domain:ident::$file:ident, $summary:literal;)+) => {
        &[$(
            finstack_quant_core::schema_artifact!(
                $ty, "models", stringify!($file), $kind, $summary
            )
            .with_examples($domain::$file),
        )+]
    };
}

/// The crate's complete schema registry.
pub const ARTIFACTS: &[SchemaArtifact] = artifacts! {
    Input CaptureRequest = simulation::capture_request,
        "Optional path and lattice diagnostics for the base price.";
    Input PathRequest = simulation::path_request,
        "Selection and payload options for priced trajectories.";
    Input TreeWindow = simulation::tree_window,
        "Bounded window of complete priced levels.";
    Output PricingCapture = simulation::pricing_capture,
        "Complete base-price diagnostics or capture failure.";
    Output PathDataset = simulation::path_dataset,
        "Actual priced trajectories and associated economic data.";
    Output TreeDataset = simulation::tree_dataset,
        "Pricing lattice including observed actions and edges.";
    Output DistributionSummary = simulation::distribution_summary,
        "Five-number summary of a named monetary population.";
    Output LsmcResult = simulation::lsmc_result,
        "Least-squares Monte Carlo price estimate and fitted exercise diagnostics.";
    Input AlmgrenChrissModel = risk::almgren_chriss_model,
        "Almgren-Chriss (2001) market impact model.";
    Input AltmanZDoublePrimeInput = lending::altman_z_double_prime_input,
        "Input ratios for the Altman Z''-Score (non-manufacturing firms).";
    Input AltmanZPrimeInput = lending::altman_z_prime_input,
        "Input ratios for the Altman Z'-Score (private firms).";
    Input AltmanZScoreInput = lending::altman_z_score_input,
        "Input ratios for the original Altman Z-Score (1968).";
    Input ArbitrageCheckConfig = market::arbitrage_check_config,
        "Configuration for the arbitrage detection suite.";
    Output ArbitrageReport = market::arbitrage_report,
        "Aggregated arbitrage report for a volatility surface.";
    Input AsianPriceParams = options::asian_price_params,
        "Observed levels, projected forwards and payment terms for a discrete Asian option.";
    Input AsianMcSettings = simulation::asian_mc_settings,
        "Simulation grid, averaging rule, future rows and observed levels for Asian pricing and Greeks.";
    Component AveragingMethod = simulation::averaging_method,
        "Asian averaging method.";
    Input LsmcSettings = simulation::lsmc_settings,
        "Explicit GBM exercise, fitting, sampling and reporting controls.";
    Input BrownianParams = process::brownian_params,
        "Parameters for one-dimensional Brownian motion with drift.";
    Component BsGreeks = options::bs_greeks,
        "Black–Scholes/Garman–Kohlhagen Greeks (per unit, not scaled by contract size).";
    Output DeltaHedgeLedger = options::delta_hedge_ledger,
        "Dated ledger of a financed, delta-hedged option position.";
    Component DeltaHedgeRow = options::delta_hedge_row,
        "One date of a delta-hedge ledger.";
    Input CheyetteRoughVolParams = process::cheyette_rough_vol_params,
        "Cheyette + rough stochastic volatility model parameters.";
    Input CirParams = process::cir_params,
        "CIR process parameters.";
    Component CorrelationStructure = risk::correlation_structure,
        "Correlation structure specification.";
    Input CosConfig = market::cos_config,
        "COS method configuration.";
    Input OptionContractParams = options::option_contract_params,
        "Spot, strike, carry, expiry and direction shared by option pricing models.";
    Component CreditExposure = risk::credit_exposure,
        "One name in a finite credit portfolio.";
    Input CreditScoreRequest = lending::credit_score_request,
        "One scoring model and its input ratios.";
    Component CreditState = credit::credit_state,
        "Observable credit state at a point in time.";
    Component DieboldLi = market::diebold_li,
        "Diebold-Li (2006) dynamic Nelson-Siegel model.";
    Component DownturnLgd = lending::downturn_lgd,
        "Downturn LGD adjuster.";
    Input DynamicRecoverySpec = credit::dynamic_recovery_spec,
        "Specification for dynamic (notional-dependent) recovery rate.";
    Component EadCalculator = lending::ead_calculator,
        "Exposure at Default calculator.";
    Input EndogenousHazardSpec = credit::endogenous_hazard_spec,
        "Specification for endogenous (leverage-dependent) hazard rate.";
    Output EntityRecovery = lending::entity_recovery,
        "Recoveries of claims on a group of legal entities.";
    Input EquityComparisonParams = credit::equity_comparison_params,
        "Explicit path, monitoring, work and replay controls for one PIK election.";
    Output EquityDecision = credit::equity_decision,
        "Paired cash and PIK action comparison at one eligible coupon.";
    Output Estimate = simulation::estimate,
        "Numeric Monte Carlo estimate for discounted path values.";
    Input ExchangeOffer = lending::exchange_offer,
        "Terms of a distressed exchange offer, from the creditor's side.";
    Output ExchangeOfferAnalysis = lending::exchange_offer_analysis,
        "Hold-versus-tender economics of a distressed exchange offer.";
    Output ExecutionTrajectory = risk::execution_trajectory,
        "Bucketed inventory, execution costs and variance.";
    Component ExerciseStyle = options::exercise_style,
        "Exercise schedule convention for option models.";
    Component ForwardGreeks = options::forward_greeks,
        "Undiscounted forward Greeks of a European option on a forward.";
    Output FiniteDiffEstimate = simulation::finite_diff_estimate,
        "Paired finite-difference sensitivity, Student-t interval, actual stencil and work counts.";
    Input GbmEuropeanFdSpec = simulation::gbm_european_fd_spec,
        "Inputs of the GBM European Monte Carlo finite-difference Greeks.";
    Input GbmParams = process::gbm_params,
        "Geometric Brownian Motion parameters.";
    Input HestonMcSettings = simulation::heston_mc_settings,
        "Monte Carlo run settings of the Heston European pricer.";
    Input HestonParams = market::heston_params,
        "Heston stochastic volatility model parameters.";
    Input HullWhite1FParams = process::hull_white1_f_params,
        "Validated Hull-White one-factor process parameters.";
    Input HullWhiteCalibrationParams = market::hull_white_calibration_params,
        "Validated constant-parameter Hull-White one-factor model.";
    Input HullWhiteParams = market::hull_white_params,
        "Hull-White parameters with piecewise-constant short-rate volatility.";
    Output ImpactEstimate = risk::impact_estimate,
        "Estimated market-impact execution *costs* from a trade.";
    Input KyleLambdaModel = risk::kyle_lambda_model,
        "Kyle (1985) price impact model.";
    Input LatentFactorSpec = risk::latent_factor_spec,
        "Factor model specification for configuration and serialization.";
    Output LiquidationHorizon = risk::liquidation_horizon,
        "Finite liquidation time in trading days or no capacity.";
    Input LiquidityProfile = risk::liquidity_profile,
        "Bid, ask and observed volume and spread statistics.";
    Component LiquidityTier = risk::liquidity_tier,
        "Liquidity tier classification based on days-to-liquidate.";
    Output LmeAnalysis = lending::lme_analysis,
        "Issuer-side economics of a liability management exercise.";
    Output LmeRecovery = lending::lme_recovery,
        "Recoveries before and after a liability management exercise.";
    Input LmeStep = lending::lme_step,
        "One step of a liability management exercise: drop-down, uptier, new debt or double dip.";
    Input LmeTerms = lending::lme_terms,
        "Terms of a liability management exercise, from the issuer's side.";
    Input LmmParams = process::lmm_params,
        "Parameters for the LMM/BGM model.";
    Input LocalVolParams = process::local_vol_params,
        "Rates and local volatility surface of the Dupire local-volatility process.";
    Component LocalVolSurface = market::local_vol_surface,
        "Dupire local volatility on an expiry-by-strike grid.";
    Output LrmGreeks = simulation::lrm_greeks,
        "Monte Carlo price with likelihood-ratio delta and vega from the same paths.";
    Output LvarBangiaScalar = risk::lvar_bangia_scalar,
        "Single-position VaR adjusted for a supplied stressed full spread.";
    Input LookbackPriceParams = options::lookback_price_params,
        "Continuous lookback with explicit monitoring history and payment discount.";
    Component MasterScale = credit::master_scale,
        "A master scale mapping continuous PDs to discrete rating grades.";
    Output MasterScaleResult = credit::master_scale_result,
        "Result of mapping a PD to a master scale grade.";
    Input CdsProxyFit = credit::cds_proxy_fit,
        "Quote, terms, local bracket and numerical limits for terminal GBM CDS proxy inversion.";
    Input MertonHazardTerms = credit::merton_hazard_terms,
        "Merton survival convention and source clock calendar for hazard export.";
    Input MertonPdControls = credit::merton_pd_controls,
        "Measure and log-tail repricing limit for terminal default probability inversion.";
    Output MertonPdDiagnostics = credit::merton_pd_diagnostics,
        "Measure and actual log-tail residual for the fitted debt barrier.";
    Input MertonModel = credit::merton_model,
        "Merton structural credit model.";
    Output MertonReport = credit::merton_report,
        "Merton term structure, probability basis, diagnostics and CDS proxy terms.";
    Input MertonReportRequest = credit::merton_report_request,
        "Inputs of a Merton report: model source, horizons, CDS maturity and recovery.";
    Component MigrationSimulator = credit::migration_simulator,
        "Simulator for generating rating paths from a generator matrix.";
    Output MonteCarloResult = simulation::monte_carlo_result,
        "Monte Carlo pricing result with optional captured paths.";
    Input MultiOuParams = process::multi_ou_params,
        "Parameters for a multi-dimensional Ornstein-Uhlenbeck process.";
    Input OhlsonOScoreInput = lending::ohlson_o_score_input,
        "Input for the Ohlson O-Score logistic model (1980).";
    Input OptionCalculation = options::option_calculation,
        "One closed-form option calculation: a model with its terms and a price or implied-volatility solve.";
    Output OptionCalculationResult = options::option_calculation_result,
        "Price, volatility and Greeks of one closed-form option calculation.";
    Input OptionMarketParams = options::option_market_params,
        "Spot, strike, rates, volatility, expiry and payoff direction of an option model call.";
    Component OptionType = options::option_type,
        "Option payoff direction used by analytical and numerical model engines.";
    Input PathSimulationSpec = process::path_simulation_spec,
        "Complete, serializable description of one path simulation.";
    Output PathSummary = process::path_summary,
        "Simulated paths on a shared time grid.";
    Input PdCycleParams = credit::pd_cycle_params,
        "Parameters for the Merton-Vasicek single-factor PiT/TtC conversion.";
    Component PoolGranularity = risk::pool_granularity,
        "AssetPool-granularity policy for the structured-credit default engine.";
    Input PortfolioLossConfig = risk::portfolio_loss_config,
        "Portfolio credit-loss simulation settings.";
    Output PortfolioLossResult = risk::portfolio_loss_result,
        "Portfolio credit-loss distribution and tail statistics.";
    Input ProcessSpec = process::process_spec,
        "Stochastic process to simulate, with its parameters.";
    Input QuantoPriceParams = options::quanto_price_params,
        "Fixed-conversion quanto with integrated foreign carry and payout discount.";
    Component RatingFactorTable = credit::rating_factor_table,
        "Rating factor table for a specific rating-agency methodology.";
    Component RatingPath = credit::rating_path,
        "A simulated rating trajectory: sequence of (time, state_index) pairs.";
    Output RatingPaths = credit::rating_paths,
        "Batch of simulated rating migration paths produced by MigrationSimulator::simulate.";
    Input RecoverySpec = risk::recovery_spec,
        "Recovery model specification for configuration and serialization.";
    Input RecoveryStructure = lending::recovery_structure,
        "Group of legal entities with their assets, collateral, claims and intercompany loans.";
    Input RoughBergomiParams = process::rough_bergomi_params,
        "rBergomi model parameters.";
    Input RoughHestonControls = market::rough_heston_controls,
        "Absolute-premium and relative-time-value tolerances for rough Heston Fourier inversion.";
    Input RoughHestonFourierParams = market::rough_heston_fourier_params,
        "Rough Heston model parameters for Fourier-based European option pricing.";
    Input RoughHestonParams = process::rough_heston_params,
        "Rough Heston model parameters.";
    Output SabrCalibrationOutcome = market::sabr_calibration_outcome,
        "Calibrated SABR parameters and deterministic solver diagnostics.";
    Input SabrParameters = market::sabr_parameters,
        "SABR model parameters";
    Component SchemeSpec = process::scheme_spec,
        "Time-discretization scheme used to advance the process.";
    Input SchwartzSmithParams = process::schwartz_smith_params,
        "Schwartz-Smith process parameters.";
    Output ScoringResult = lending::scoring_result,
        "Result from any academic scoring model.";
    Component SeniorityCalibration = lending::seniority_calibration,
        "Historical recovery calibration by seniority class.";
    Component SimulatedPaths = credit::simulated_paths,
        "Results from Monte Carlo path simulation.";
    Input StochasticDefaultSpec = risk::stochastic_default_spec,
        "Stochastic default model specification.";
    Input StochasticPrepaySpec = risk::stochastic_prepay_spec,
        "Stochastic prepayment model specification.";
    Input SviParams = market::svi_params,
        "SVI (Stochastic Volatility Inspired) raw parameterization.";
    Input ToggleExerciseModel = credit::toggle_exercise_model,
        "Toggle exercise model for PIK/cash decision.";
    Output Sampling = process::sampling,
        "Estimator units and optional Sobol block diagnostics.";
    Input SobolProfile = process::sobol_profile,
        "Serial equal-block Sobol pricing controls.";
    Input TimeGridSpec = process::time_grid_spec,
        "Explicit uniform grid or ordered model times for Monte Carlo simulation and pricing.";
    Input TradeParams = risk::trade_params,
        "Input parameters for a market impact calculation.";
    Output TradingLiquidity = risk::trading_liquidity,
        "Spread, illiquidity and volume measures read from a daily close and volume history.";
    Output TrancheLossStatistics = risk::tranche_loss_statistics,
        "Loss statistics for one attachment/detachment tranche over a simulated pool loss distribution.";
    Component TransitionMatrix = credit::transition_matrix,
        "Row-stochastic N×N transition matrix representing migration probabilities over a fixed time horizon.";
    Component VolatilityConvention = market::volatility_convention,
        "Volatility quoting convention.";
    Component WorkoutLgd = lending::workout_lgd,
        "Workout-based LGD model using a collateral-first recovery waterfall.";
    Output WorkoutLgdResult = lending::workout_lgd_result,
        "Outcome of evaluating a `WorkoutLgd` model at one exposure at default.";
    Output YieldForecast = market::yield_forecast,
        "h-step ahead yield curve forecast with confidence bands.";
    Component YieldPanel = market::yield_panel,
        "A panel of yield observations: rows = dates, columns = tenors.";
    Component YieldPca = market::yield_pca,
        "PCA decomposition of yield curve changes.";
    Output YieldPcaView = market::yield_pca_view,
        "Serializable view of the leading components of a `YieldPca` fit.";
    Input ZmijewskiInput = lending::zmijewski_input,
        "Input for the Zmijewski (1984) probit bankruptcy prediction model.";
};
