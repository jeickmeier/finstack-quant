//! Multi-column panel transform specification, result, and entry points.

use super::parse::{extract_keys, extract_opt_f64_vec};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::wire_methods;
use crate::bindings::module_utils::py_to_json_value;
use crate::errors::core_to_py;
use finstack_quant_features::{PanelTransformResult, PanelTransformSpec};
use pyo3::prelude::*;
use pyo3::types::PyDict;
use serde_json::Value;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._panel", "PanelTransformSpec")]
#[pyclass(
    name = "PanelTransformSpec",
    module = "finstack_quant.features",
    frozen,
    skip_from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyPanelTransformSpec {
    /// Inner typed spec.
    pub(crate) inner: PanelTransformSpec,
}

#[pymethods]
impl PyPanelTransformSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._panel", "PanelTransformSpec.__init__")]
    #[new]
    #[pyo3(
        signature = (values, operations, entity=None, order=None, time_key=None),
        text_signature = "(values, operations, entity=None, order=None, time_key=None)"
    )]
    fn new(
        py: Python<'_>,
        values: &Bound<'_, PyAny>,
        operations: &Bound<'_, PyAny>,
        entity: Option<&Bound<'_, PyAny>>,
        order: Option<&Bound<'_, PyAny>>,
        time_key: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let fields = PyDict::new(py);
        fields.set_item("values", values)?;
        fields.set_item("operations", operations)?;
        for (key, value) in [("entity", entity), ("order", order), ("time_key", time_key)] {
            if let Some(value) = value {
                fields.set_item(key, value)?;
            }
        }
        extract_panel_spec(fields.as_any()).map(|inner| Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._panel", "PanelTransformSpec.operation_names")]
    #[getter]
    fn operation_names(&self) -> Vec<String> {
        self.inner
            .operations
            .iter()
            .map(|op| op.name().to_string())
            .collect()
    }

    fn __repr__(&self) -> String {
        format!(
            "PanelTransformSpec(rows={}, operations={:?})",
            self.inner.values.len(),
            self.operation_names()
        )
    }
}

crate::bindings::macros::py_getters!(PyPanelTransformSpec |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._panel", "PanelTransformSpec.values")]
    values -> Vec<Option<f64>> = s.inner.values.clone();
});

wire_methods!(
    PyPanelTransformSpec,
    PanelTransformSpec,
    "PanelTransformSpec",
    module = "finstack_quant.features._panel"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._panel", "PanelTransformResult")]
#[pyclass(
    name = "PanelTransformResult",
    module = "finstack_quant.features",
    frozen,
    skip_from_py_object
)]
#[derive(Clone, Debug)]
pub struct PyPanelTransformResult {
    /// Inner typed result.
    pub(crate) inner: PanelTransformResult,
}

#[pymethods]
impl PyPanelTransformResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._panel", "PanelTransformResult.get_column")]
    #[pyo3(text_signature = "($self, name)")]
    fn get_column(&self, name: &str) -> PyResult<Vec<Option<f64>>> {
        self.inner
            .get_column(name)
            .map(<[Option<f64>]>::to_vec)
            .ok_or_else(|| {
                crate::errors::key_error(format!(
                    "no panel transform column '{name}'; available: {:?}",
                    self.columns()
                ))
            })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._panel", "PanelTransformResult.to_pandas")]
    #[allow(clippy::wrong_self_convention)]
    #[pyo3(signature = (index=None))]
    fn to_pandas<'py>(
        &self,
        py: Python<'py>,
        index: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        if self.inner.columns.is_empty()
            && let Some(idx) = index
        {
            let kwargs = PyDict::new(py);
            kwargs.set_item("index", idx)?;
            return py
                .import("pandas")?
                .call_method("DataFrame", (), Some(&kwargs));
        }
        let table = Bound::new(py, self.to_arrow_table()?)?;
        let frame = crate::bindings::core::table::PyArrowTable::to_pandas(&table, py)?;
        if let Some(idx) = index {
            frame.setattr("index", idx)?;
        }
        Ok(frame)
    }

    fn __repr__(&self) -> String {
        format!(
            "PanelTransformResult(columns={:?}, rows={})",
            self.columns(),
            self.inner.columns.first().map_or(0, |c| c.values.len())
        )
    }
}

crate::bindings::macros::py_getters!(PyPanelTransformResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._panel", "PanelTransformResult.columns")]
    columns -> Vec<String> = s.inner.columns.iter().map(|c| c.name.clone()).collect();
});

impl PyPanelTransformResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

crate::bindings::macros::tabular_methods!(
    PyPanelTransformResult,
    "PanelTransformResult",
    module = "finstack_quant.features._panel",
    custom_pandas
);
wire_methods!(
    PyPanelTransformResult,
    PanelTransformResult,
    "PanelTransformResult",
    module = "finstack_quant.features._panel"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._panel", "transform_panel")]
#[pyfunction]
#[pyo3(text_signature = "(spec)")]
pub(super) fn transform_panel(
    py: Python<'_>,
    spec: &Bound<'_, PyAny>,
) -> PyResult<PyPanelTransformResult> {
    let spec = extract_panel_spec(spec)?;
    py.detach(move || finstack_quant_features::transform_panel(&spec))
        .map(|inner| PyPanelTransformResult { inner })
        .map_err(core_to_py)
}

fn extract_panel_spec(spec: &Bound<'_, PyAny>) -> PyResult<PanelTransformSpec> {
    if let Ok(typed) = spec.extract::<PyRef<'_, PyPanelTransformSpec>>() {
        return Ok(typed.inner.clone());
    }
    // Normalize host values and keys before Rust serde checks the wire shape.
    let mapping = spec.cast::<PyDict>()?;
    let mut fields = serde_json::Map::new();
    for (key, value) in mapping.iter() {
        let key: String = key.extract()?;
        let json = match key.as_str() {
            _ if value.is_none() => Value::Null,
            "values" => Value::from(extract_opt_f64_vec(&value, "values")?),
            "entity" | "order" | "time_key" => Value::from(extract_keys(&value, &key)?),
            _ => py_to_json_value(spec.py(), &value, "panel transform spec field")?,
        };
        fields.insert(key, json);
    }
    serde_json::from_value(Value::Object(fields))
        .map_err(|error| crate::errors::serde_json_to_py(error, "invalid panel transform spec"))
}
