//! Python bindings for metric aggregation: `aggregate_metrics` and `PortfolioMetrics`.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::portfolio::valuation::PyPortfolioValuation;
use crate::errors::core_to_py;
use crate::errors::portfolio_to_py;
use pyo3::prelude::*;
use pyo3::types::PyAny;
use pyo3::types::PyModule;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics")]
#[pyclass(name = "PortfolioMetrics", module = "finstack_quant.portfolio", frozen)]
#[derive(Clone)]
pub struct PyPortfolioMetrics {
    pub(crate) inner: finstack_quant_portfolio::metrics::PortfolioMetrics,
}

impl PyPortfolioMetrics {
    pub(crate) fn from_inner(inner: finstack_quant_portfolio::metrics::PortfolioMetrics) -> Self {
        Self { inner }
    }
}

plot_accessor!(
    PyPortfolioMetrics,
    "PortfolioMetrics",
    module = "finstack_quant.portfolio._metrics"
);

wire_methods!(
    PyPortfolioMetrics,
    finstack_quant_portfolio::metrics::PortfolioMetrics,
    "PortfolioMetrics",
    module = "finstack_quant.portfolio._metrics"
);
py_getters!(PyPortfolioMetrics("PortfolioMetrics", module = "finstack_quant.portfolio._metrics") |s| {
    degraded_positions -> Vec<String> = s
        .inner
        .degraded_positions
        .iter()
        .map(|id| id.as_str().to_owned())
        .collect();
    unaggregated_metrics -> Vec<String> = s.inner.unaggregated_metrics.clone();
    inapplicable_positions -> std::collections::BTreeMap<String, Vec<String>> = s
        .inner
        .inapplicable_positions
        .iter()
        .map(|(metric, ids)| {
            (
                metric.as_str().to_owned(),
                ids.iter().map(|id| id.as_str().to_owned()).collect(),
            )
        })
        .collect();
});
serde_getters!(
    PyPortfolioMetrics(
        "PortfolioMetrics",
        module = "finstack_quant.portfolio._metrics"
    ) | s
        | {
            aggregated = &s.inner.aggregated;
            subtotals = &s.inner.subtotals;
            by_position = &s.inner.by_position;
            skipped_metrics = &s.inner.skipped_metrics;
        }
);
serde_repr!(PyPortfolioMetrics, "PortfolioMetrics");

#[pymethods]
impl PyPortfolioMetrics {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.get_metric")]
    #[pyo3(text_signature = "($self, metric_id)")]
    fn get_metric<'py>(
        &self,
        py: Python<'py>,
        metric_id: &str,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        crate::bindings::json_bridge::opt_serde_to_py(py, self.inner.get_metric(metric_id))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.get_position_metrics")]
    #[pyo3(text_signature = "($self, position_id)")]
    fn get_position_metrics<'py>(
        &self,
        py: Python<'py>,
        position_id: &str,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        crate::bindings::json_bridge::opt_serde_to_py(
            py,
            self.inner.get_position_metrics(position_id),
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.get_total")]
    #[pyo3(text_signature = "($self, metric_id)")]
    fn get_total(&self, metric_id: &str) -> Option<f64> {
        self.inner.get_total(metric_id)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.require_total")]
    #[pyo3(text_signature = "($self, metric_id)")]
    fn require_total(&self, metric_id: &str) -> PyResult<f64> {
        self.inner.require_total(metric_id).map_err(portfolio_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.metric_series")]
    #[pyo3(text_signature = "($self, base)")]
    fn metric_series<'py>(&self, py: Python<'py>, base: &str) -> PyResult<Bound<'py, PyAny>> {
        let base = base.parse().map_err(core_to_py)?;
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.metric_series(&base))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.to_bucketed_table")]
    #[pyo3(signature = (base, orient = "long"), text_signature = "($self, base, orient='long')")]
    fn to_bucketed_table(&self, base: &str, orient: &str) -> PyResult<PyArrowTable> {
        let base = base.parse().map_err(core_to_py)?;
        let table = match orient {
            "long" => self
                .inner
                .to_bucketed_table_long(&base)
                .map_err(core_to_py)?,
            "wide" => self
                .inner
                .to_bucketed_table_wide(&base)
                .map_err(core_to_py)?,
            other => {
                return Err(crate::errors::value_error(format!(
                    "invalid orient '{other}': expected 'long' or 'wide'"
                )));
            }
        };
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.to_position_metrics_table")]
    #[pyo3(signature = (metrics))]
    fn to_position_metrics_table(&self, metrics: Vec<String>) -> PyResult<PyArrowTable> {
        let metric_ids = metrics
            .iter()
            .map(|metric| metric.parse())
            .collect::<finstack_quant_core::Result<Vec<_>>>()
            .map_err(core_to_py)?;
        PyArrowTable::from_envelope(
            &self
                .inner
                .to_position_metrics_table(&metric_ids)
                .map_err(core_to_py)?,
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.to_position_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_position_table(&self) -> PyResult<PyArrowTable> {
        let table = finstack_quant_portfolio::dataframe::metrics_to_table(&self.inner)
            .map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

impl PyPortfolioMetrics {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = finstack_quant_portfolio::dataframe::aggregated_metrics_to_table(&self.inner)
            .map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyPortfolioMetrics,
    "PortfolioMetrics",
    module = "finstack_quant.portfolio._metrics"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "aggregate_metrics")]
#[pyfunction]
#[pyo3(text_signature = "(valuation)")]
pub fn aggregate_metrics(
    py: Python<'_>,
    valuation: PyRef<'_, PyPortfolioValuation>,
) -> PyResult<PyPortfolioMetrics> {
    let valuation = &valuation.inner;
    let metrics = py
        .detach(|| finstack_quant_portfolio::metrics::aggregate_metrics(valuation))
        .map_err(portfolio_to_py)?;
    Ok(PyPortfolioMetrics::from_inner(metrics))
}

/// Register the metrics bindings on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyPortfolioMetrics>()?;
    m.add_function(pyo3::wrap_pyfunction!(aggregate_metrics, m)?)?;
    Ok(())
}
