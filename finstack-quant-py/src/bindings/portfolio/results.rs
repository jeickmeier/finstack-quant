//! Python binding for the `PortfolioResult` envelope.

use crate::bindings::macros::{py_getters, serde_getters, serde_repr, wire_methods};
use crate::bindings::portfolio::metrics::PyPortfolioMetrics;
use crate::bindings::portfolio::valuation::PyPortfolioValuation;
use crate::errors::portfolio_to_py;
use pyo3::prelude::*;
use pyo3::types::PyModule;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._results", "PortfolioResult")]
#[pyclass(
    name = "PortfolioResult",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyPortfolioResult {
    pub(crate) inner: finstack_quant_portfolio::PortfolioResult,
}

impl PyPortfolioResult {
    pub(crate) fn from_inner(inner: finstack_quant_portfolio::PortfolioResult) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyPortfolioResult,
    finstack_quant_portfolio::PortfolioResult,
    "PortfolioResult",
    module = "finstack_quant.portfolio._results"
);
py_getters!(PyPortfolioResult("PortfolioResult", module = "finstack_quant.portfolio._results") |s| {
    valuation -> PyPortfolioValuation = PyPortfolioValuation::from_inner(s.inner.valuation.clone());
    metrics -> PyPortfolioMetrics = PyPortfolioMetrics::from_inner(s.inner.metrics.clone());
});
serde_getters!(
    PyPortfolioResult(
        "PortfolioResult",
        module = "finstack_quant.portfolio._results"
    ) | s
        | {
            meta = &s.inner.meta;
        }
);
serde_repr!(PyPortfolioResult, "PortfolioResult");

#[pymethods]
impl PyPortfolioResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._results", "PortfolioResult.__init__")]
    #[new]
    #[pyo3(signature = (valuation, config=None, timestamp=None))]
    #[pyo3(text_signature = "(valuation, config=None, timestamp=None)")]
    fn new(
        py: Python<'_>,
        valuation: &PyPortfolioValuation,
        config: Option<PyRef<'_, crate::bindings::core::config::PyFinstackConfig>>,
        timestamp: Option<time::OffsetDateTime>,
    ) -> PyResult<Self> {
        let default_config;
        let config = match &config {
            Some(cfg) => &cfg.inner,
            None => {
                default_config = finstack_quant_core::config::FinstackConfig::default();
                &default_config
            }
        };
        let valuation = &valuation.inner;
        py.detach(|| {
            finstack_quant_portfolio::PortfolioResult::new(valuation.clone(), config, timestamp)
        })
        .map(Self::from_inner)
        .map_err(portfolio_to_py)
    }
}

/// Register the results bindings on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyPortfolioResult>()?;
    Ok(())
}
