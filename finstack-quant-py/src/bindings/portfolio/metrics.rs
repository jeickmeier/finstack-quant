//! Python bindings for metric aggregation: `aggregate_metrics` and `PortfolioMetrics`.

use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::tabular_methods;
use crate::bindings::portfolio::valuation::PyPortfolioValuation;
use crate::bindings::table_builders::serde_rows_to_arrow_table;
use crate::errors::core_to_py;
use crate::errors::display_to_py;
use crate::errors::portfolio_to_py;
use pyo3::prelude::*;
use pyo3::types::PyAny;
use pyo3::types::PyDict;
use pyo3::types::PyModule;

type PyMetricSeriesEntry = (Vec<String>, f64, Py<PyDict>);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics")]
#[pyclass(
    name = "PortfolioMetrics",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyPortfolioMetrics {
    pub(crate) inner: finstack_quant_portfolio::metrics::PortfolioMetrics,
}

impl PyPortfolioMetrics {
    pub(crate) fn from_inner(inner: finstack_quant_portfolio::metrics::PortfolioMetrics) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyPortfolioMetrics {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.aggregated")]
    #[getter]
    fn aggregated<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.aggregated)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.by_position")]
    #[getter]
    fn by_position<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.by_position)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.get_metric")]
    #[pyo3(text_signature = "($self, metric_id)")]
    fn get_metric<'py>(
        &self,
        py: Python<'py>,
        metric_id: &str,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .get_metric(metric_id)
            .map(|metric| serde_to_py(py, metric))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.get_position_metrics")]
    #[pyo3(text_signature = "($self, position_id)")]
    fn get_position_metrics<'py>(
        &self,
        py: Python<'py>,
        position_id: &str,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .get_position_metrics(position_id)
            .map(|metrics| serde_to_py(py, metrics))
            .transpose()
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.skipped_metrics")]
    #[getter]
    fn skipped_metrics<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.skipped_metrics)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.degraded_positions")]
    #[getter]
    fn degraded_positions(&self) -> Vec<String> {
        self.inner
            .degraded_positions
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.metric_series")]
    #[pyo3(text_signature = "($self, base)")]
    fn metric_series(&self, py: Python<'_>, base: &str) -> PyResult<Vec<PyMetricSeriesEntry>> {
        let base = base.parse().map_err(core_to_py)?;
        self.inner
            .metric_series(&base)
            .into_iter()
            .map(|entry| {
                let by_entity = PyDict::new(py);
                for (entity, value) in entry.by_entity {
                    by_entity.set_item(entity.to_string(), value)?;
                }
                Ok((entry.components, entry.total, by_entity.unbind()))
            })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.bucketed_table")]
    fn bucketed_table(&self, base: &str) -> PyResult<PyArrowTable> {
        #[derive(serde::Serialize)]
        struct BucketedRow {
            components: String,
            total: f64,
            by_entity: String,
        }
        let base = base.parse().map_err(core_to_py)?;
        let rows = self
            .inner
            .metric_series(&base)
            .into_iter()
            .map(|entry| {
                Ok(BucketedRow {
                    components: serde_json::to_string(&entry.components).map_err(display_to_py)?,
                    total: entry.total,
                    by_entity: serde_json::to_string(&entry.by_entity).map_err(display_to_py)?,
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        serde_rows_to_arrow_table(
            &rows,
            &[
                ("components", "str"),
                ("total", "float64"),
                ("by_entity", "str"),
            ],
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.to_position_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_position_table(&self) -> PyResult<PyArrowTable> {
        let table = finstack_quant_portfolio::dataframe::metrics_to_table(&self.inner)
            .map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __repr__(&self) -> String {
        format!(
            "PortfolioMetrics(aggregated={}, positions={})",
            self.inner.aggregated.len(),
            self.inner.by_position.len(),
        )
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
#[pyo3(text_signature = "(valuation, market)")]
pub fn aggregate_metrics(
    py: Python<'_>,
    valuation: PyRef<'_, PyPortfolioValuation>,
    market: PyRef<'_, PyMarketContext>,
) -> PyResult<crate::bindings::portfolio::metrics::PyPortfolioMetrics> {
    let valuation = &valuation.inner;
    let market = &market.inner;
    let valuation_ref: &finstack_quant_portfolio::valuation::PortfolioValuation = valuation;
    let market_ref: &finstack_quant_core::market_data::context::MarketContext = market;
    let metrics = py
        .detach(|| finstack_quant_portfolio::metrics::aggregate_metrics(valuation_ref, market_ref))
        .map_err(portfolio_to_py)?;
    Ok(PyPortfolioMetrics::from_inner(metrics))
}

/// Register the metrics bindings on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyPortfolioMetrics>()?;
    m.add_function(pyo3::wrap_pyfunction!(aggregate_metrics, m)?)?;
    Ok(())
}

crate::bindings::macros::wire_methods!(
    PyPortfolioMetrics,
    finstack_quant_portfolio::metrics::PortfolioMetrics,
    "PortfolioMetrics",
    module = "finstack_quant.portfolio._metrics"
);

crate::bindings::macros::py_getters!(PyPortfolioMetrics |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._metrics", "PortfolioMetrics.unaggregated_metrics")]
    unaggregated_metrics -> Vec<String> = item.inner.unaggregated_metrics.clone();
});
