//! A credit portfolio of 125 names and its loss simulation.

use finstack_quant_models::correlation::{CopulaSpec, CreditExposure, PortfolioLossConfig};

pub(crate) const PORTFOLIO_NAMES: usize = 125;
pub(crate) const PORTFOLIO_PATHS: usize = 5_000;
pub(crate) const SEED: u64 = 42;

pub(crate) fn build_portfolio_exposures() -> Vec<CreditExposure> {
    (0..PORTFOLIO_NAMES)
        .map(|i| CreditExposure {
            id: format!("name_{i:03}"),
            notional: 1_000_000.0 + (i % 5) as f64 * 250_000.0,
            default_probability: 0.01 + 0.0006 * i as f64,
            lgd: Some(0.60),
            factor_loadings: vec![0.45, 0.25],
        })
        .collect()
}

pub(crate) fn gaussian_loss_config() -> PortfolioLossConfig {
    PortfolioLossConfig {
        num_paths: PORTFOLIO_PATHS,
        seed: SEED,
        confidence: 0.99,
        copula: CopulaSpec::gaussian(),
        recovery_factor_index: None,
    }
}
