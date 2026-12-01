use pyo3::prelude::*;

use finstack_quant_portfolio::optimization as opt;

use super::spec_result::{PyPortfolioOptimizationResult, PyPortfolioOptimizationSpec};
use crate::bindings::core::market_data::context::PyMarketContext;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.optimize", "optimize_portfolio")]
#[pyfunction]
#[pyo3(signature = (spec, market))]
pub(super) fn optimize_portfolio(
    py: Python<'_>,
    spec: &PyPortfolioOptimizationSpec,
    market: PyRef<'_, PyMarketContext>,
) -> PyResult<PyPortfolioOptimizationResult> {
    let spec = spec.inner.clone();
    let market = market.inner.clone();
    let config = finstack_quant_core::config::FinstackConfig::default();
    // Release the GIL for the (potentially multi-second) LP solve. The owned
    // spec and market move into the closure so it stays `Send` with no pyclass
    // borrow held across the GIL-release boundary. Both clones are negligible
    // next to the optimization itself.
    let result = py
        .detach(move || opt::optimize_portfolio(&spec, &market, &config))
        .map_err(crate::errors::portfolio_to_py)?;
    Ok(PyPortfolioOptimizationResult::from_inner(result))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._optimization.optimize", "rebalance_from_spec")]
#[pyfunction]
#[pyo3(signature = (spec, result))]
pub(super) fn rebalance_from_spec(
    py: Python<'_>,
    spec: &PyPortfolioOptimizationSpec,
    result: &PyPortfolioOptimizationResult,
) -> PyResult<crate::bindings::portfolio::container::PyPortfolio> {
    let portfolio = py
        .detach(|| opt::rebalance_from_spec(&spec.inner, &result.inner))
        .map_err(crate::errors::portfolio_to_py)?;
    Ok(crate::bindings::portfolio::container::PyPortfolio {
        inner: std::sync::Arc::new(portfolio),
    })
}
