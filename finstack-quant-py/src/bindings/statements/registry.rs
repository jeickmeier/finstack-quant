//! Python wrappers for the metric registry (`finstack_quant_statements::registry`).

use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::wire_methods;
use crate::bindings::pydoc::pydoc;
use crate::errors::statements_to_py;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "MetricDefinition")]
#[pyclass(
    name = "MetricDefinition",
    module = "finstack_quant.statements",
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyMetricDefinition {
    inner: finstack_quant_statements::registry::MetricDefinition,
}

wire_methods!(
    PyMetricDefinition,
    finstack_quant_statements::registry::MetricDefinition,
    "MetricDefinition",
    module = "finstack_quant.statements._registry"
);

#[pymethods]
impl PyMetricDefinition {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "MetricDefinition.id")]
    #[getter]
    fn id(&self) -> &str {
        &self.inner.id
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "MetricDefinition.name")]
    #[getter]
    fn name(&self) -> &str {
        &self.inner.name
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "MetricDefinition.formula")]
    #[getter]
    fn formula(&self) -> &str {
        &self.inner.formula
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "MetricDefinition.description")]
    #[getter]
    fn description(&self) -> Option<&str> {
        self.inner.description.as_deref()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "MetricDefinition.category")]
    #[getter]
    fn category(&self) -> Option<&str> {
        self.inner.category.as_deref()
    }

    #[doc = pydoc!("finstack_quant.statements._registry", "MetricDefinition.unit_type")]
    #[getter]
    fn unit_type(&self) -> PyResult<Option<String>> {
        self.inner
            .unit_type
            .as_ref()
            .map(crate::bindings::extract::label)
            .transpose()
    }

    #[doc = pydoc!("finstack_quant.statements._registry", "MetricDefinition.rollup")]
    #[getter]
    fn rollup(&self) -> PyResult<Option<String>> {
        self.inner
            .rollup
            .as_ref()
            .map(crate::bindings::extract::label)
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "MetricDefinition.requires")]
    #[getter]
    fn requires(&self) -> Vec<String> {
        self.inner.requires.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "MetricDefinition.tags")]
    #[getter]
    fn tags(&self) -> Vec<String> {
        self.inner.tags.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "MetricDefinition.meta")]
    #[getter]
    fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.meta)
    }

    fn __repr__(&self) -> String {
        format!(
            "MetricDefinition(id={:?}, name={:?}, formula={:?})",
            self.inner.id, self.inner.name, self.inner.formula
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "Registry")]
#[pyclass(
    name = "Registry",
    module = "finstack_quant.statements",
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyRegistry {
    pub(crate) inner: finstack_quant_statements::registry::Registry,
}

#[pymethods]
impl PyRegistry {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "Registry.__init__")]
    #[new]
    fn new() -> Self {
        Self {
            inner: finstack_quant_statements::registry::Registry::new(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "Registry.with_builtins")]
    #[staticmethod]
    fn with_builtins() -> PyResult<Self> {
        let inner = finstack_quant_statements::registry::Registry::with_builtins()
            .map_err(statements_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "Registry.load_builtins")]
    fn load_builtins(&mut self) -> PyResult<()> {
        self.inner.load_builtins().map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "Registry.load_from_json_str")]
    fn load_from_json_str(&mut self, json: &str) -> PyResult<()> {
        self.inner
            .load_from_json_str(json)
            .map(|_| ())
            .map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "Registry.has")]
    fn has(&self, qualified_id: &str) -> bool {
        self.inner.has(qualified_id)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "Registry.metric_ids")]
    #[pyo3(text_signature = "($self)")]
    fn metric_ids(&self) -> Vec<String> {
        self.inner.metric_ids().map(str::to_owned).collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._registry", "Registry.get")]
    #[pyo3(text_signature = "($self, qualified_id)")]
    fn get(&self, qualified_id: &str) -> PyResult<PyMetricDefinition> {
        let stored = self.inner.get(qualified_id).map_err(statements_to_py)?;
        Ok(PyMetricDefinition {
            inner: stored.definition.clone(),
        })
    }

    #[doc = pydoc!("finstack_quant.statements._registry", "Registry.get_dependencies")]
    #[pyo3(text_signature = "($self, qualified_id)")]
    fn get_dependencies(&self, qualified_id: &str) -> PyResult<Vec<String>> {
        self.inner
            .get_dependencies(qualified_id)
            .map_err(statements_to_py)
    }

    fn __len__(&self) -> usize {
        self.inner.len()
    }

    fn __repr__(&self) -> String {
        format!("Registry(metrics={})", self.inner.len())
    }
}

/// Register registry classes.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyRegistry>()?;
    m.add_class::<PyMetricDefinition>()?;
    Ok(())
}
