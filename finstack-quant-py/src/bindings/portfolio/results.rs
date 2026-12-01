//! Python binding for the `PortfolioResult` envelope.

use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::portfolio::metrics::PyPortfolioMetrics;
use crate::bindings::portfolio::valuation::PyPortfolioValuation;
use pyo3::prelude::*;
use pyo3::types::PyAny;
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

#[pymethods]
impl PyPortfolioResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._results", "PortfolioResult.__init__")]
    #[new]
    #[pyo3(signature = (valuation, metrics, config=None, timestamp=None))]
    #[pyo3(text_signature = "(valuation, metrics, config=None, timestamp=None)")]
    fn new(
        valuation: &PyPortfolioValuation,
        metrics: &PyPortfolioMetrics,
        config: Option<PyRef<'_, crate::bindings::core::config::PyFinstackConfig>>,
        timestamp: Option<time::OffsetDateTime>,
    ) -> Self {
        let default_config;
        let config = match &config {
            Some(cfg) => &cfg.inner,
            None => {
                default_config = finstack_quant_core::config::FinstackConfig::default();
                &default_config
            }
        };
        Self::from_inner(finstack_quant_portfolio::PortfolioResult::new(
            valuation.inner.clone(),
            metrics.inner.clone(),
            config,
            timestamp,
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._results", "PortfolioResult.valuation")]
    #[getter]
    fn valuation(&self) -> PyPortfolioValuation {
        PyPortfolioValuation::from_inner(self.inner.valuation.clone())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._results", "PortfolioResult.metrics")]
    #[getter]
    fn metrics(&self) -> PyPortfolioMetrics {
        PyPortfolioMetrics::from_inner(self.inner.metrics.clone())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._results", "PortfolioResult.meta")]
    #[getter]
    fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.meta)
    }

    fn __repr__(&self) -> String {
        let total = &self.inner.valuation.total_base_currency;
        format!(
            "PortfolioResult(total={} {})",
            total.amount(),
            total.currency(),
        )
    }
}

/// Register the results bindings on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyPortfolioResult>()?;
    Ok(())
}

crate::bindings::macros::wire_methods!(
    PyPortfolioResult,
    finstack_quant_portfolio::PortfolioResult,
    "PortfolioResult",
    module = "finstack_quant.portfolio._results"
);
