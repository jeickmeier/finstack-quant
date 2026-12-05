//! European option COS bindings for the checked Gaussian, Merton and variance-gamma laws.

use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::fourier::cos::{
    CosConfig, bs_cos_price as rust_bs_cos_price,
    merton_jump_cos_price as rust_merton_jump_cos_price, vg_cos_price as rust_vg_cos_price,
};
use pyo3::prelude::*;

use super::closed_form::{option_contract, option_market};

#[doc = pydoc!("finstack_quant.models._fourier", "bs_cos_price")]
#[pyfunction]
fn bs_cos_price(
    py: Python<'_>,
    market: &Bound<'_, PyAny>,
    config: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    let market = option_market(market)?;
    let config: CosConfig = py_to_serde(py, config, "CosConfig")?;
    py.detach(move || rust_bs_cos_price(&market, &config).map_err(core_to_py))
}

#[doc = pydoc!("finstack_quant.models._fourier", "vg_cos_price")]
#[pyfunction]
fn vg_cos_price(
    py: Python<'_>,
    contract: &Bound<'_, PyAny>,
    sigma: f64,
    theta: f64,
    nu: f64,
    config: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    let contract = option_contract(contract)?;
    let config: CosConfig = py_to_serde(py, config, "CosConfig")?;
    py.detach(move || rust_vg_cos_price(&contract, sigma, theta, nu, &config).map_err(core_to_py))
}

#[doc = pydoc!("finstack_quant.models._fourier", "merton_jump_cos_price")]
#[pyfunction]
fn merton_jump_cos_price(
    py: Python<'_>,
    contract: &Bound<'_, PyAny>,
    sigma: f64,
    mu_jump: f64,
    sigma_jump: f64,
    lambda_: f64,
    config: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    let contract = option_contract(contract)?;
    let config: CosConfig = py_to_serde(py, config, "CosConfig")?;
    py.detach(move || {
        rust_merton_jump_cos_price(&contract, sigma, mu_jump, sigma_jump, lambda_, &config)
            .map_err(core_to_py)
    })
}

/// Register Fourier pricing functions on the models submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(pyo3::wrap_pyfunction!(bs_cos_price, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(vg_cos_price, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(merton_jump_cos_price, m)?)?;
    Ok(())
}
