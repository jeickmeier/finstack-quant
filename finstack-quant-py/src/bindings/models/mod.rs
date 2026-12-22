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
use pyo3::types::PyList;

/// Register the `finstack_quant.models` domain.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let module = crate::bindings::module_utils::new_submodule(parent, "models")?;
    module.setattr("__doc__", pydoc!("finstack_quant.models", "__module__"))?;

    capture::register(py, &module)?;
    closed_form::register(py, &module)?;
    fourier::register(py, &module)?;
    volatility::register(py, &module)?;
    monte_carlo::register(py, &module)?;
    credit::register(py, &module)?;
    factor::register(py, &module)?;
    liquidity::register(py, &module)?;
    correlation::register(py, &module)?;
    rates::register(py, &module)?;

    let all = PyList::new(
        py,
        [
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
    )?;
    module.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &module)?;
    Ok(())
}
