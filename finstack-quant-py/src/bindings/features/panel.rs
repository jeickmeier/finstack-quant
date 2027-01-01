//! Multi-column panel transform specification, result, and entry points.

use super::parse::{extract_keys, extract_opt_f64_vec};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::{py_to_json_value, py_to_serde};
use crate::bindings::macros::wire_methods;
use crate::errors::core_to_py;
use finstack_quant_features::{PanelOperation, PanelTransformResult, PanelTransformSpec};
use pyo3::prelude::*;
use pyo3::types::PyDict;
use serde_json::Value;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._panel", "PanelTransformSpec")]
#[pyclass(
    name = "PanelTransformSpec",
    module = "finstack_quant.features",
    frozen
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
        let values = extract_opt_f64_vec(values, "values")?;
        let operations: Vec<PanelOperation> =
            py_to_serde(py, operations, "panel transform operations")?;
        let entity = entity.map(|v| extract_keys(v, "entity")).transpose()?;
        let order = order.map(|v| extract_keys(v, "order")).transpose()?;
        let time_key = time_key.map(|v| extract_keys(v, "time_key")).transpose()?;
        Ok(Self {
            inner: PanelTransformSpec {
                values,
                entity,
                order,
                time_key,
                operations,
            },
        })
    }

    fn __repr__(&self) -> String {
        format!(
            "PanelTransformSpec(rows={}, operations={:?})",
            self.inner.values.len(),
            self.operation_names()
        )
    }
}

crate::bindings::macros::py_getters!(PyPanelTransformSpec("PanelTransformSpec", module = "finstack_quant.features._panel") |s| {
    values -> Vec<Option<f64>> = s.inner.values.clone();
    operation_names -> Vec<String> = s
        .inner
        .operations
        .iter()
        .map(|op| op.name().to_string())
        .collect();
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
    frozen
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
    #[pyo3(signature = (index=None))]
    fn to_pandas<'py>(
        &self,
        py: Python<'py>,
        index: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        if self.inner.get_columns().is_empty()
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
            self.inner
                .get_columns()
                .first()
                .map_or(0, |c| c.values.len())
        )
    }
}

crate::bindings::macros::py_getters!(PyPanelTransformResult("PanelTransformResult", module = "finstack_quant.features._panel") |s| {
    columns -> Vec<String> = s.inner.get_columns().iter().map(|c| c.name.clone()).collect();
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
crate::bindings::macros::plot_accessor!(
    PyPanelTransformResult,
    "PanelTransformResult",
    module = "finstack_quant.features._panel"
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
    // A frozen pyclass pins its immutable Rust value for this entire call.
    // Only the Rust reference crosses detach. A mutable dict needs its own
    // snapshot before any Python reader can change the source columns.
    let snapshot;
    let spec = if let Ok(typed) = spec.cast::<PyPanelTransformSpec>() {
        &typed.get().inner
    } else {
        snapshot = extract_panel_mapping(spec)?;
        &snapshot
    };
    py.detach(move || finstack_quant_features::transform_panel(spec))
        .map(|inner| PyPanelTransformResult { inner })
        .map_err(core_to_py)
}

fn extract_panel_mapping(spec: &Bound<'_, PyAny>) -> PyResult<PanelTransformSpec> {
    // Extract value and key columns directly into Rust vectors (preserving
    // non-finite floats instead of converting them to JSON null via
    // `serde_json::Value::from`), while still routing the dict structure and
    // operations through Rust serde for identical missing/unknown-field errors.
    let mapping = spec
        .cast::<PyDict>()
        .map_err(|_| crate::errors::type_error("expected PanelTransformSpec or dict"))?;
    let mut extracted_values = None;
    let mut extracted_entity = None;
    let mut extracted_order = None;
    let mut extracted_time_key = None;
    let mut fields = serde_json::Map::new();
    for (key, value) in mapping.iter() {
        let key: String = key.extract()?;
        let json = match key.as_str() {
            _ if value.is_none() => Value::Null,
            "values" => {
                extracted_values = Some(extract_opt_f64_vec(&value, "values")?);
                Value::Array(Vec::new())
            }
            "entity" => {
                extracted_entity = Some(extract_keys(&value, "entity")?);
                Value::Null
            }
            "order" => {
                extracted_order = Some(extract_keys(&value, "order")?);
                Value::Null
            }
            "time_key" => {
                extracted_time_key = Some(extract_keys(&value, "time_key")?);
                Value::Null
            }
            _ => py_to_json_value(spec.py(), &value, "panel transform spec field")?,
        };
        fields.insert(key, json);
    }
    let mut parsed: PanelTransformSpec = serde_json::from_value(Value::Object(fields))
        .map_err(|error| crate::errors::serde_json_to_py(error, "invalid panel transform spec"))?;
    if let Some(values) = extracted_values {
        parsed.values = values;
    }
    if extracted_entity.is_some() {
        parsed.entity = extracted_entity;
    }
    if extracted_order.is_some() {
        parsed.order = extracted_order;
    }
    if extracted_time_key.is_some() {
        parsed.time_key = extracted_time_key;
    }
    Ok(parsed)
}
