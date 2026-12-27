//! Python wrappers for statement-model Monte Carlo configuration and results.
//!
//! The simulation itself is started from ``Evaluator.evaluate_monte_carlo``
//! (see `evaluator.rs`), mirroring Rust's `Evaluator::evaluate_monte_carlo`.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::statements_to_py;
use finstack_quant_statements::evaluator::{
    MonteCarloBreachResult as RustMonteCarloBreachResult,
    MonteCarloBreachSpec as RustMonteCarloBreachSpec, MonteCarloConfig as RustMonteCarloConfig,
    MonteCarloResults as RustMonteCarloResults,
};
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloConfig")]
#[pyclass(
    name = "MonteCarloConfig",
    module = "finstack_quant.statements",
    from_py_object,
    frozen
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
    #[pyo3(signature = (n_paths, seed, metrics, percentiles=None, include_path_data=false, undefined_base_as_tail=false))]
    fn new(
        n_paths: usize,
        seed: u64,
        metrics: Vec<String>,
        percentiles: Option<Vec<f64>>,
        include_path_data: bool,
        undefined_base_as_tail: bool,
    ) -> Self {
        let mut inner = RustMonteCarloConfig::new(n_paths, seed, metrics);
        if let Some(percentiles) = percentiles {
            inner = inner.with_percentiles(percentiles);
        }
        inner = inner
            .with_path_data(include_path_data)
            .with_undefined_base_as_tail(undefined_base_as_tail);
        Self { inner }
    }
}

py_getters!(PyMonteCarloConfig("MonteCarloConfig", module = "finstack_quant.statements._monte_carlo") |s| {
    n_paths -> usize = s.inner.n_paths;
    seed -> u64 = s.inner.seed;
    percentiles -> Vec<f64> = s.inner.percentiles.clone();
    include_path_data -> bool = s.inner.include_path_data;
    undefined_base_as_tail -> bool = s.inner.undefined_base_as_tail;
    metrics -> Vec<String> = s.inner.metrics.clone();
});

serde_repr!(PyMonteCarloConfig, "MonteCarloConfig", field_order);

#[doc = pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloBreachResult")]
#[pyclass(
    name = "MonteCarloBreachResult",
    module = "finstack_quant.statements",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyMonteCarloBreachResult {
    pub(crate) inner: RustMonteCarloBreachResult,
}

plot_accessor!(
    PyMonteCarloBreachResult,
    "MonteCarloBreachResult",
    module = "finstack_quant.statements._monte_carlo"
);

wire_methods!(
    PyMonteCarloBreachResult,
    RustMonteCarloBreachResult,
    "MonteCarloBreachResult",
    module = "finstack_quant.statements._monte_carlo"
);

py_getters!(PyMonteCarloBreachResult("MonteCarloBreachResult", module = "finstack_quant.statements._monte_carlo") |s| {
    metric -> &str = &s.inner.metric;
    overall_probability -> f64 = s.inner.overall_probability;
    breached_paths -> usize = s.inner.breached_paths;
    undefined_base_paths -> usize = s.inner.undefined_base_paths;
    n_paths -> usize = s.inner.n_paths;
});

py_py_getters!(PyMonteCarloBreachResult("MonteCarloBreachResult", module = "finstack_quant.statements._monte_carlo") |s, py, 'py| {
    by_period -> PyResult<Bound<'py, PyDict>> = {
        let out = PyDict::new(py);
        for (period, prob) in &s.inner.by_period {
            out.set_item(period.to_string(), *prob)?;
        }
        Ok(out)
    };
});

serde_repr!(
    PyMonteCarloBreachResult,
    "MonteCarloBreachResult",
    field_order
);

impl PyMonteCarloBreachResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        let table = self
            .inner
            .to_table()
            .map_err(crate::errors::statements_to_py)?;
        crate::bindings::core::table::PyArrowTable::from_envelope(&table)
    }
}

crate::bindings::macros::tabular_methods!(
    PyMonteCarloBreachResult,
    "MonteCarloBreachResult",
    module = "finstack_quant.statements._monte_carlo",
    index = "period"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults")]
#[pyclass(
    name = "MonteCarloResults",
    module = "finstack_quant.statements",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyMonteCarloResults {
    pub(crate) inner: RustMonteCarloResults,
}

plot_accessor!(
    PyMonteCarloResults,
    "MonteCarloResults",
    module = "finstack_quant.statements._monte_carlo"
);

wire_methods!(
    PyMonteCarloResults,
    RustMonteCarloResults,
    "MonteCarloResults",
    module = "finstack_quant.statements._monte_carlo"
);

#[pymethods]
impl PyMonteCarloResults {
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
        let threshold = super::extract_amount_or_scalar(threshold)?;
        self.inner
            .breach_probability(metric, threshold)
            .map_err(statements_to_py)
    }

    #[doc = pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.evaluate_breach")]
    #[pyo3(text_signature = "($self, spec)")]
    fn evaluate_breach(
        &self,
        spec: &Bound<'_, PyAny>,
    ) -> PyResult<Option<PyMonteCarloBreachResult>> {
        let spec: RustMonteCarloBreachSpec =
            crate::bindings::json_bridge::py_to_serde(spec.py(), spec, "MonteCarloBreachSpec")?;
        self.inner
            .evaluate_breach(&spec)
            .map(|opt| opt.map(|inner| PyMonteCarloBreachResult { inner }))
            .map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._monte_carlo", "MonteCarloResults.to_paths_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_paths_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.paths_table().map_err(statements_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

py_getters!(PyMonteCarloResults("MonteCarloResults", module = "finstack_quant.statements._monte_carlo") |s| {
    n_paths -> usize = s.inner.n_paths;
    percentiles -> Vec<f64> = s.inner.percentiles.clone();
    forecast_periods -> Vec<String> = s
        .inner
        .forecast_periods
        .iter()
        .map(ToString::to_string)
        .collect();
    metrics -> Vec<String> = s.inner.metrics.clone();
    seed -> u64 = s.inner.seed;
    stream_version -> u32 = s.inner.stream_version;
});

serde_getters!(
    PyMonteCarloResults(
        "MonteCarloResults",
        module = "finstack_quant.statements._monte_carlo"
    ) | s
        | {
            incomplete = &s.inner.incomplete;
            warnings = &s.inner.warnings;
        }
);

crate::bindings::macros::tabular_methods!(
    PyMonteCarloResults,
    "MonteCarloResults",
    module = "finstack_quant.statements._monte_carlo",
    builder = percentile_arrow_table,
    required_arg = (metric: &str),
    index = "period"
);

serde_repr!(PyMonteCarloResults, "MonteCarloResults", field_order);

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
    module.add_class::<PyMonteCarloBreachResult>()?;
    module.add_class::<PyMonteCarloResults>()?;
    Ok(())
}
