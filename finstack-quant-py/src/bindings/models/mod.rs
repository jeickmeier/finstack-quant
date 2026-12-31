//! Python bindings for reusable quantitative model engines.

pub(crate) mod capture;
pub(crate) mod closed_form;
pub mod correlation;
pub(crate) mod credit;
pub mod factor;
mod fourier;
mod liquidity;
pub mod monte_carlo;
pub mod rates;
mod volatility;
mod volatility_arbitrage;

use crate::bindings::pydoc::pydoc;
use pyo3::prelude::*;

/// Register the `finstack_quant.models` domain.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::bindings::module_utils::register_submodule(
        parent,
        "models",
        pydoc!("finstack_quant.models", "__module__"),
        &[
            "BsGreeks",
            "DeltaHedgeLedger",
            "DeltaHedgeRow",
            "ForwardGreeks",
            "OptionCalculationResult",
            "OptionContractParams",
            "HestonParams",
            "OptionMarketParams",
            "asian_option_price",
            "bachelier_greeks",
            "bachelier_price",
            "barrier_option_price",
            "black76_greeks",
            "black76_price",
            "black_shifted_price",
            "black_shifted_greeks",
            "bs_cos_price",
            "bs_greeks",
            "implied_vol",
            "bs_price",
            "bs_price_many",
            "bs_greeks_many",
            "capture",
            "correlation",
            "credit",
            "delta_hedge",
            "factor",
            "heston_price",
            "satisfies_feller",
            "liquidity",
            "lookback_option_price",
            "merton_jump_cos_price",
            "monte_carlo",
            "option_calculation",
            "quanto_option_price",
            "rates",
            "vanilla_expiry_payoff",
            "vanilla_expiry_payoff_curve",
            "vg_cos_price",
            "volatility",
        ],
        |m| {
            capture::register(m)?;
            closed_form::register(m)?;
            fourier::register(m)?;
            volatility::register(m)?;
            monte_carlo::register(m)?;
            credit::register(m)?;
            factor::register(py, m)?;
            liquidity::register(m)?;
            correlation::register(m)?;
            rates::register(m)?;
            Ok(())
        },
    )
}
