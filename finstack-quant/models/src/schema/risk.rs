//! Deterministic examples for portfolio losses, structured credit and liquidity.

use crate::correlation::{
    CopulaSpec, CreditExposure, LatentFactorSpec, PortfolioLossConfig, PortfolioLossResult,
    RecoverySpec,
};
use crate::credit::pool::{
    CorrelationStructure, PoolGranularity, StochasticDefaultSpec, StochasticPrepaySpec,
};
use crate::liquidity::{
    AlmgrenChrissModel, KyleLambdaModel, LiquidityProfile, LiquidityTier, TradeParams,
    days_to_liquidate, lvar_bangia,
};
use finstack_quant_core::Result;
use finstack_quant_core::schema::example;
use serde_json::Value;

pub(super) fn credit_exposure() -> Result<Vec<Value>> {
    example(&CreditExposure {
        id: "ISSUER-1".into(),
        notional: 1_000_000.0,
        default_probability: 0.02,
        lgd: Some(0.60),
        factor_loadings: vec![0.4],
    })
}

pub(super) fn latent_factor_spec() -> Result<Vec<Value>> {
    example(&LatentFactorSpec::single_factor(0.20)?)
}

pub(super) fn portfolio_loss_config() -> Result<Vec<Value>> {
    example(&PortfolioLossConfig {
        num_paths: 10_000,
        seed: 42,
        confidence: 0.99,
        copula: CopulaSpec::gaussian(),
        recovery_factor_index: None,
    })
}

pub(super) fn recovery_spec() -> Result<Vec<Value>> {
    example(&RecoverySpec::constant(0.40)?)
}

fn loss_distribution() -> Result<PortfolioLossResult> {
    // Four scenarios cover losses below, within and above the 3–7% tranche.
    PortfolioLossResult::from_losses(vec![0.0, 10_000.0, 50_000.0, 100_000.0], 0.75)
}

pub(super) fn portfolio_loss_result() -> Result<Vec<Value>> {
    example(&loss_distribution()?)
}

pub(super) fn tranche_loss_statistics() -> Result<Vec<Value>> {
    example(&loss_distribution()?.tranche_loss_statistics(3.0, 7.0, 1_000_000.0)?)
}

pub(super) fn correlation_structure() -> Result<Vec<Value>> {
    example(&CorrelationStructure::flat(0.16)?)
}

pub(super) fn pool_granularity() -> Result<Vec<Value>> {
    example(&PoolGranularity::PerName)
}

pub(super) fn stochastic_default_spec() -> Result<Vec<Value>> {
    example(&StochasticDefaultSpec::gaussian_copula(0.02, 0.16))
}

pub(super) fn stochastic_prepay_spec() -> Result<Vec<Value>> {
    example(&StochasticPrepaySpec::RefinancingBurnout {
        base_cpr: 0.06,
        refi_sensitivity: 2.0,
        pool_coupon: 0.05,
        burnout_rate: 0.10,
        refi_slope: 20.0,
        initial_burnout: 1.0,
        baseline_controls: Some(crate::credit::pool::MonthlyControls {
            cutoff: 10.0,
            tail_budget: 1e-20,
            order: 16,
            tolerance: 1e-12,
            max_depth: 24,
            max_evaluations: 20_000,
        }),
        log_loading: 0.08,
    })
}

fn trade() -> Result<TradeParams> {
    TradeParams::new(10_000.0, 2.0, 0.02, 100.0)
}

fn impact_model() -> Result<AlmgrenChrissModel> {
    AlmgrenChrissModel::new(1e-6, 1e-5, 1.0)
}

pub(super) fn almgren_chriss_model() -> Result<Vec<Value>> {
    example(&impact_model()?)
}

pub(super) fn execution_trajectory() -> Result<Vec<Value>> {
    example(&impact_model()?.optimal_trajectory(&trade()?, 2, 0.0)?)
}

pub(super) fn impact_estimate() -> Result<Vec<Value>> {
    example(&impact_model()?.estimate_cost(&trade()?)?)
}

pub(super) fn kyle_lambda_model() -> Result<Vec<Value>> {
    example(&KyleLambdaModel::new(1e-6)?)
}

pub(super) fn liquidation_horizon() -> Result<Vec<Value>> {
    example(&days_to_liquidate(10_000.0, 50_000.0, 0.10)?)
}

pub(super) fn liquidity_profile() -> Result<Vec<Value>> {
    example(&LiquidityProfile::new(
        "ACME", 99.95, 100.05, 50_000.0, 20, None,
    )?)
}

pub(super) fn liquidity_tier() -> Result<Vec<Value>> {
    example(&LiquidityTier::Tier2)
}

pub(super) fn lvar_bangia_scalar() -> Result<Vec<Value>> {
    example(&lvar_bangia(-20_000.0, 1_000_000.0, 0.002)?)
}

pub(super) fn trading_liquidity() -> Result<Vec<Value>> {
    example(&crate::liquidity::trading_liquidity(
        &[100.0, 101.0, 100.5, 101.5, 100.8],
        &[50_000.0, 42_000.0, 55_000.0, 48_000.0, 51_000.0],
    )?)
}

pub(super) fn trade_params() -> Result<Vec<Value>> {
    example(&trade()?)
}
