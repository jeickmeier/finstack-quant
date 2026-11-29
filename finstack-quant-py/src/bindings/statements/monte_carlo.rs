//! Python wrappers for statement-model Monte Carlo configuration and results.
//!
//! The simulation itself is started from ``Evaluator.evaluate_monte_carlo``
//! (see `evaluator.rs`), mirroring Rust's `Evaluator::evaluate_monte_carlo`.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::wire_methods;
use crate::bindings::pydoc::pydoc;
use crate::bindings::table_builders::TableBuilder;
use crate::errors::statements_to_py;
use finstack_quant_statements::evaluator::{
    MonteCarloConfig as RustMonteCarloConfig, MonteCarloResults as RustMonteCarloResults,
};
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloConfig")]
#[pyclass(
    name = "MonteCarloConfig",
    module = "finstack_quant.statements",
    from_py_object
)]
#[derive(Clone)]
pub(crate) struct PyMonteCarloConfig {
    pub(crate) inner: RustMonteCarloConfig,
}

wire_methods!(
    PyMonteCarloConfig,
    RustMonteCarloConfig,
    "MonteCarloConfig",
    module = "finstack_quant.statements._monte_carlo"
);

#[pymethods]
impl PyMonteCarloConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloConfig.__init__")]
    #[new]
    #[pyo3(signature = (n_paths, seed, metrics, percentiles=None, include_path_data=false))]
    fn new(
        n_paths: usize,
        seed: u64,
        metrics: Vec<String>,
        percentiles: Option<Vec<f64>>,
        include_path_data: bool,
    ) -> Self {
        let mut inner = RustMonteCarloConfig::new(n_paths, seed, metrics);
        if let Some(percentiles) = percentiles {
            inner = inner.with_percentiles(percentiles);
        }
        inner = inner.with_path_data(include_path_data);
        Self { inner }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloConfig.n_paths")]
    #[getter]
    fn n_paths(&self) -> usize {
        self.inner.n_paths
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloConfig.seed")]
    #[getter]
    fn seed(&self) -> u64 {
        self.inner.seed
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloConfig.percentiles")]
    #[getter]
    fn percentiles(&self) -> Vec<f64> {
        self.inner.percentiles.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloConfig.include_path_data")]
    #[getter]
    fn include_path_data(&self) -> bool {
        self.inner.include_path_data
    }

    #[doc = pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloConfig.metrics")]
    #[getter]
    fn metrics(&self) -> Vec<String> {
        self.inner.metrics.clone()
    }
}

crate::bindings::macros::serde_repr!(PyMonteCarloConfig, "MonteCarloConfig", field_order);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults")]
#[pyclass(
    name = "MonteCarloResults",
    module = "finstack_quant.statements",
    from_py_object
)]
#[derive(Clone)]
pub(crate) struct PyMonteCarloResults {
    pub(crate) inner: RustMonteCarloResults,
}

wire_methods!(
    PyMonteCarloResults,
    RustMonteCarloResults,
    "MonteCarloResults",
    module = "finstack_quant.statements._monte_carlo"
);

#[pymethods]
impl PyMonteCarloResults {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.n_paths")]
    #[getter]
    fn n_paths(&self) -> usize {
        self.inner.n_paths
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.percentiles")]
    #[getter]
    fn percentiles(&self) -> Vec<f64> {
        self.inner.percentiles.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.forecast_periods")]
    #[getter]
    fn forecast_periods(&self) -> Vec<String> {
        self.inner
            .forecast_periods
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[doc = pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.metrics")]
    #[getter]
    fn metrics(&self) -> Vec<String> {
        self.inner.metrics.clone()
    }

    #[doc = pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.incomplete")]
    #[getter]
    fn incomplete<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.incomplete)
    }

    #[doc = pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.seed")]
    #[getter]
    fn seed(&self) -> u64 {
        self.inner.seed
    }

    #[doc = pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.stream_version")]
    #[getter]
    fn stream_version(&self) -> u32 {
        self.inner.stream_version
    }

    #[doc = pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.warnings")]
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.warnings)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.percentile_by_period")]
    fn percentile_by_period<'py>(
        &self,
        py: Python<'py>,
        metric: &str,
        percentile: f64,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        let Some(values) = self.inner.percentile_by_period(metric, percentile) else {
            return Ok(None);
        };
        let series = PyDict::new(py);
        for (period, value) in values {
            series.set_item(period.to_string(), value)?;
        }
        Ok(Some(series))
    }

    #[doc = pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.breach_probability")]
    #[pyo3(text_signature = "($self, metric, threshold)")]
    fn breach_probability(
        &self,
        metric: &str,
        threshold: &Bound<'_, PyAny>,
    ) -> PyResult<Option<f64>> {
        use finstack_quant_statements::types::AmountOrScalar;
        let threshold =
            match threshold.extract::<PyRef<'_, crate::bindings::core::money::PyMoney>>() {
                Ok(money) => AmountOrScalar::Amount(money.inner),
                Err(_) => AmountOrScalar::scalar(threshold.extract::<f64>()?),
            };
        self.inner
            .breach_probability(metric, threshold)
            .map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.to_arrow")]
    #[pyo3(text_signature = "($self, metric)")]
    fn to_arrow(&self, metric: &str) -> PyResult<PyArrowTable> {
        self.percentile_arrow_table(metric)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.to_pandas")]
    #[pyo3(text_signature = "($self, metric)")]
    fn to_pandas<'py>(&self, py: Python<'py>, metric: &str) -> PyResult<Bound<'py, PyAny>> {
        let table = Bound::new(py, self.percentile_arrow_table(metric)?)?;
        PyArrowTable::to_pandas(&table, py)?.call_method1("set_index", ("period",))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.to_polars")]
    #[pyo3(text_signature = "($self, metric)")]
    fn to_polars<'py>(&self, py: Python<'py>, metric: &str) -> PyResult<Bound<'py, PyAny>> {
        let table = Bound::new(py, self.percentile_arrow_table(metric)?)?;
        PyArrowTable::to_polars(&table, py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.to_pyarrow")]
    #[pyo3(text_signature = "($self, metric)")]
    fn to_pyarrow<'py>(&self, py: Python<'py>, metric: &str) -> PyResult<Bound<'py, PyAny>> {
        let table = Bound::new(py, self.percentile_arrow_table(metric)?)?;
        PyArrowTable::to_pyarrow(&table, py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.to_paths_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_paths_table(&self) -> PyResult<PyArrowTable> {
        match &self.inner.path_data {
            Some(table) => PyArrowTable::from_envelope(table),
            None => TableBuilder::new()
                .nullable_u32("path_id", Vec::new())?
                .utf8("period", Vec::new())?
                .utf8("metric", Vec::new())?
                .f64("value", Vec::new())?
                .build(),
        }
    }
}

crate::bindings::macros::serde_repr!(PyMonteCarloResults, "MonteCarloResults", field_order);

impl PyMonteCarloResults {
    fn percentile_arrow_table(&self, metric: &str) -> PyResult<PyArrowTable> {
        let table = self
            .inner
            .percentile_table(metric)
            .map_err(statements_to_py)?
            .ok_or_else(|| {
                crate::errors::key_error(format!("unknown Monte Carlo metric: {metric:?}"))
            })?;
        PyArrowTable::from_envelope(&table)
    }
}

pub fn register(_py: Python<'_>, module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyMonteCarloConfig>()?;
    module.add_class::<PyMonteCarloResults>()?;
    Ok(())
}
