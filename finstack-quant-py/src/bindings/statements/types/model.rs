//! Statement node and financial model specification Python bindings.

use super::forecast::PyForecastSpec;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::bindings::table_builders::serde_rows_to_arrow_table;
use crate::errors::{core_to_py, statements_to_py};
use finstack_quant_statements::types::{NodeSpec, NodeValueType};
use indexmap::IndexMap;
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// Columns emitted by `FinancialModelSpec` tabular exports.
const NODE_COLUMNS: [(&str, &str); 8] = [
    ("node_id", "str"),
    ("node_type", "str"),
    ("name", "str"),
    ("formula_text", "str"),
    ("forecast_method", "str"),
    ("value_type", "str"),
    ("currency", "str"),
    ("where_text", "str"),
];

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeType")]
#[pyclass(
    name = "NodeType",
    module = "finstack_quant.statements",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PyNodeType {
    pub(crate) inner: finstack_quant_statements::types::NodeType,
}

crate::bindings::macros::label_enum!(
    PyNodeType,
    finstack_quant_statements::types::NodeType,
    "NodeType",
    module = "finstack_quant.statements._types.model",
    variants = static_methods,
    label = |inner| crate::bindings::extract::label(inner),
    repr = |inner, _variant| Ok(format!("NodeType({:?})", crate::bindings::extract::label(inner)?)),
    {
        value => Value,
        calculated => Calculated,
        mixed => Mixed,
    }
);

#[pymethods]
impl PyNodeType {
    #[doc = pydoc!("finstack_quant.statements._types.model", "NodeType.kind")]
    #[getter]
    fn kind(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner)
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeId")]
#[pyclass(
    name = "NodeId",
    module = "finstack_quant.statements",
    eq,
    hash,
    frozen,
    skip_from_py_object
)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PyNodeId {
    pub(crate) inner: finstack_quant_statements::types::NodeId,
}

crate::bindings::macros::wire_methods!(
    PyNodeId,
    finstack_quant_statements::types::NodeId,
    "NodeId",
    module = "finstack_quant.statements._types.model"
);

#[pymethods]
impl PyNodeId {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeId.__init__")]
    #[new]
    #[pyo3(text_signature = "(id)")]
    fn new(id: &str) -> Self {
        Self {
            inner: finstack_quant_statements::types::NodeId::new(id),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeId.as_str")]
    #[pyo3(text_signature = "($self)")]
    fn as_str(&self) -> &str {
        self.inner.as_str()
    }

    fn __repr__(&self) -> String {
        format!("NodeId({:?})", self.inner.as_str())
    }

    fn __str__(&self) -> String {
        self.inner.to_string()
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NumericMode")]
#[pyclass(
    name = "NumericMode",
    module = "finstack_quant.statements",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PyNumericMode {
    pub(crate) inner: finstack_quant_statements::evaluator::NumericMode,
}

crate::bindings::macros::label_enum!(
    PyNumericMode,
    finstack_quant_statements::evaluator::NumericMode,
    "NumericMode",
    module = "finstack_quant.statements._types.model",
    variants = static_methods,
    repr = |inner, _variant| Ok(format!("NumericMode({:?})", crate::bindings::extract::label(inner)?)),
    {
        float64 => Float64,
    }
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeSpec")]
#[pyclass(
    name = "NodeSpec",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyNodeSpec {
    pub(crate) inner: NodeSpec,
}

wire_methods!(
    PyNodeSpec,
    NodeSpec,
    "NodeSpec",
    module = "finstack_quant.statements._types.model"
);

#[pymethods]
impl PyNodeSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeSpec.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, node_id, node_type, name=None, values=None, availability_dates={}, forecast=None, formula_text=None, where_text=None, tags=[], value_type=None, rollup=None, meta={})"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let inner: NodeSpec =
            crate::bindings::module_utils::fields_from_py(py, fields, "NodeSpec")?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeSpec.node_id")]
    #[getter]
    fn node_id(&self) -> &str {
        self.inner.node_id.as_str()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeSpec.name")]
    #[getter]
    fn name(&self) -> Option<&str> {
        self.inner.name.as_deref()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeSpec.node_type")]
    #[getter]
    fn node_type(&self) -> PyNodeType {
        PyNodeType {
            inner: self.inner.node_type,
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeSpec.values")]
    #[getter]
    fn values<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyDict>>> {
        let Some(values) = &self.inner.values else {
            return Ok(None);
        };
        let dict = PyDict::new(py);
        for (period, value) in values {
            dict.set_item(period.to_string(), value.value())?;
        }
        Ok(Some(dict))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeSpec.availability_dates")]
    #[getter]
    fn availability_dates<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let dict = PyDict::new(py);
        for (period, date) in &self.inner.availability_dates {
            dict.set_item(period.to_string(), date_to_py(py, *date)?)?;
        }
        Ok(dict)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeSpec.forecast")]
    #[getter]
    fn forecast(&self) -> Option<PyForecastSpec> {
        self.inner
            .forecast
            .clone()
            .map(|inner| PyForecastSpec { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeSpec.formula_text")]
    #[getter]
    fn formula_text(&self) -> Option<&str> {
        self.inner.formula_text.as_deref()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeSpec.where_text")]
    #[getter]
    fn where_text(&self) -> Option<&str> {
        self.inner.where_text.as_deref()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeSpec.tags")]
    #[getter]
    fn tags(&self) -> Vec<String> {
        self.inner.tags.clone()
    }

    #[doc = pydoc!("finstack_quant.statements._types.model", "NodeSpec.rollup")]
    #[getter]
    fn rollup(&self) -> PyResult<Option<String>> {
        self.inner
            .rollup
            .as_ref()
            .map(crate::bindings::extract::label)
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeSpec.value_type")]
    #[getter]
    fn value_type(&self) -> Option<&'static str> {
        self.inner.value_type.map(|value_type| match value_type {
            NodeValueType::Monetary { .. } => "monetary",
            NodeValueType::Scalar => "scalar",
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeSpec.currency")]
    #[getter]
    fn currency(&self) -> Option<String> {
        match self.inner.value_type {
            Some(NodeValueType::Monetary { currency }) => Some(currency.to_string()),
            _ => None,
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "NodeSpec.meta")]
    #[getter]
    fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.meta)
    }

    fn __repr__(&self) -> PyResult<String> {
        Ok(format!(
            "NodeSpec(node_id={:?}, node_type={:?}, values={}, forecast={}, formula_text={})",
            self.inner.node_id.as_str(),
            crate::bindings::extract::label(&self.inner.node_type)?,
            self.inner.values.as_ref().map_or(0, IndexMap::len),
            self.inner.forecast.is_some(),
            self.inner
                .formula_text
                .as_deref()
                .map_or_else(|| "None".to_string(), |f| format!("{f:?}")),
        ))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec")]
#[pyclass(
    name = "FinancialModelSpec",
    module = "finstack_quant.statements",
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyFinancialModelSpec {
    pub(crate) inner: finstack_quant_statements::types::FinancialModelSpec,
}

impl PyFinancialModelSpec {
    pub(crate) fn from_inner(inner: finstack_quant_statements::types::FinancialModelSpec) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyFinancialModelSpec {
    #[doc = pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.to_builder")]
    fn to_builder(&self) -> PyResult<super::super::builder::PyModelBuilder> {
        self.inner
            .to_builder()
            .map(super::super::builder::PyModelBuilder::from_inner)
            .map_err(statements_to_py)
    }

    #[doc = pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.with_meta")]
    fn with_meta(&self, key: &str, value: &Bound<'_, PyAny>) -> PyResult<Self> {
        let value = crate::bindings::module_utils::py_to_serde(value.py(), value, "value")?;
        Ok(Self::from_inner(self.inner.with_meta(key, value)))
    }

    #[doc = pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.with_currency")]
    fn with_currency(&self, currency: &Bound<'_, PyAny>) -> PyResult<Self> {
        let currency = crate::bindings::core::currency::extract_currency(currency)?;
        Ok(Self::from_inner(self.inner.with_currency(currency)))
    }

    #[doc = pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.with_reporting_currency")]
    fn with_reporting_currency(&self, currency: &Bound<'_, PyAny>) -> PyResult<Self> {
        let currency = crate::bindings::core::currency::extract_currency(currency)?;
        self.inner
            .with_reporting_currency(currency)
            .map(Self::from_inner)
            .map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.id")]
    #[getter]
    fn id(&self) -> &str {
        &self.inner.id
    }

    #[doc = pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.source_snapshot")]
    #[getter]
    fn source_snapshot(&self) -> Option<&str> {
        self.inner.source_snapshot.as_deref()
    }

    #[doc = pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.apply_edits")]
    #[pyo3(text_signature = "($self, edits)")]
    fn apply_edits(&self, py: Python<'_>, edits: &Bound<'_, PyAny>) -> PyResult<Self> {
        let edits: Vec<finstack_quant_statements::types::ModelEdit> =
            crate::bindings::module_utils::py_to_serde(py, edits, "model edits")?;
        let mut inner = self.inner.clone();
        inner.apply_edits(&edits).map_err(statements_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.period_count")]
    #[getter]
    fn period_count(&self) -> usize {
        self.inner.period_count()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.periods")]
    #[getter]
    fn periods(&self) -> Vec<String> {
        self.inner
            .periods
            .iter()
            .map(|p| p.id.to_string())
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.actual_periods")]
    #[getter]
    fn actual_periods(&self) -> Vec<String> {
        self.inner
            .actual_periods()
            .map(|period| period.to_string())
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.forecast_periods")]
    #[getter]
    fn forecast_periods(&self) -> Vec<String> {
        self.inner
            .forecast_periods()
            .map(|period| period.to_string())
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.node_count")]
    #[getter]
    fn node_count(&self) -> usize {
        self.inner.node_count()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.node_ids")]
    #[pyo3(text_signature = "($self)")]
    fn node_ids(&self) -> Vec<String> {
        self.inner.node_ids().map(str::to_owned).collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.has_node")]
    #[pyo3(text_signature = "($self, node_id)")]
    fn has_node(&self, node_id: &str) -> bool {
        self.inner.has_node(node_id)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.get_node")]
    #[pyo3(text_signature = "($self, node_id)")]
    fn get_node(&self, node_id: &str) -> Option<PyNodeSpec> {
        self.inner.get_node(node_id).map(|node| PyNodeSpec {
            inner: node.clone(),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.nodes")]
    #[getter]
    fn nodes(&self) -> Vec<PyNodeSpec> {
        self.inner
            .nodes
            .values()
            .map(|node| PyNodeSpec {
                inner: node.clone(),
            })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.meta")]
    #[getter]
    fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.meta)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.capital_structure")]
    #[getter]
    fn capital_structure<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .capital_structure
            .as_ref()
            .map(|cs| serde_to_py(py, cs))
            .transpose()
    }

    #[doc = pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.content_hash")]
    #[pyo3(text_signature = "($self)")]
    fn content_hash(&self) -> PyResult<String> {
        self.inner.content_hash().map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.model", "FinancialModelSpec.schema_version")]
    #[getter]
    fn schema_version(&self) -> u32 {
        self.inner.schema_version.into()
    }

    fn __repr__(&self) -> String {
        format!(
            "FinancialModelSpec(id={:?}, periods={}, nodes={})",
            self.inner.id,
            self.inner.periods.len(),
            self.inner.nodes.len()
        )
    }
}

impl PyFinancialModelSpec {
    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        let inner = py
            .detach(|| finstack_quant_statements::types::FinancialModelSpec::from_json(json))
            .map_err(|error| crate::errors::contract_to_py(py, error))?;
        Ok(Self { inner })
    }

    fn encode_json(&self, _py: Python<'_>) -> PyResult<String> {
        crate::bindings::json_bridge::serialize_json_with_context(
            &self.inner,
            "failed to serialize FinancialModelSpec",
        )
    }
}

wire_methods!(
    PyFinancialModelSpec,
    "FinancialModelSpec",
    module = "finstack_quant.statements._types.model",
    encode = encode_json,
    decode = decode_json
);

impl PyFinancialModelSpec {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let rows: Vec<serde_json::Value> = self
            .inner
            .nodes
            .values()
            .map(|node| {
                let (value_type, currency) = match node.value_type {
                    Some(NodeValueType::Monetary { currency }) => {
                        (Some("monetary"), Some(currency.to_string()))
                    }
                    Some(NodeValueType::Scalar) => (Some("scalar"), None),
                    None => (None, None),
                };
                Ok(serde_json::json!({
                    "node_id": node.node_id.as_str(),
                    "node_type": crate::bindings::extract::label(&node.node_type)?,
                    "name": node.name,
                    "formula_text": node.formula_text,
                    "forecast_method": node.forecast.as_ref().map(|f| crate::bindings::extract::label(&f.method())).transpose()?,
                    "value_type": value_type,
                    "currency": currency,
                    "where_text": node.where_text,
                }))
            })
            .collect::<PyResult<_>>()?;
        serde_rows_to_arrow_table(&rows, &NODE_COLUMNS)
    }
}

tabular_methods!(
    PyFinancialModelSpec,
    "FinancialModelSpec",
    module = "finstack_quant.statements._types.model"
);
