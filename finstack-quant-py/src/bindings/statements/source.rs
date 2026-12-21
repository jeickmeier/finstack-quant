//! Python wrappers for a borrower's reported table and its mapping onto
//! standard items (`finstack_quant_statements::source`).

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::{statements_to_py, value_error};
use finstack_quant_statements::source::{MappingDiff, SourceMapping, SourceTable};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.statements._source", "SourceTable")]
#[pyclass(name = "SourceTable", module = "finstack_quant.statements", frozen)]
#[derive(Clone)]
pub struct PySourceTable {
    pub(crate) inner: SourceTable,
}

wire_methods!(
    PySourceTable,
    SourceTable,
    "SourceTable",
    module = "finstack_quant.statements._source",
    validate_with = statements_to_py
);

serde_getters!(
    PySourceTable("SourceTable", module = "finstack_quant.statements._source") | s | {
        sections = &s.inner.sections;
    }
);

serde_repr!(PySourceTable, "SourceTable");

#[pymethods]
impl PySourceTable {
    #[doc = pydoc!("finstack_quant.statements._source", "SourceTable.from_rows")]
    #[staticmethod]
    #[pyo3(text_signature = "(section, headers, rows)")]
    fn from_rows(
        section: &str,
        headers: Vec<String>,
        rows: Vec<(String, Vec<Option<f64>>)>,
    ) -> PyResult<Self> {
        let headers: Vec<&str> = headers.iter().map(String::as_str).collect();
        let rows: Vec<(&str, Vec<Option<f64>>)> = rows
            .iter()
            .map(|(label, cells)| (label.as_str(), cells.clone()))
            .collect();
        SourceTable::from_rows(section, &headers, &rows)
            .map(|inner| Self { inner })
            .map_err(statements_to_py)
    }

    #[doc = pydoc!("finstack_quant.statements._source", "SourceTable.from_markdown")]
    #[staticmethod]
    #[pyo3(text_signature = "(text)")]
    fn from_markdown(text: &str) -> PyResult<Self> {
        SourceTable::from_markdown(text)
            .map(|inner| Self { inner })
            .map_err(statements_to_py)
    }

    #[doc = pydoc!("finstack_quant.statements._source", "SourceTable.from_dataframe")]
    #[staticmethod]
    #[pyo3(signature = (df, section, label_column=None))]
    fn from_dataframe(
        df: &Bound<'_, PyAny>,
        section: &str,
        label_column: Option<&str>,
    ) -> PyResult<Self> {
        use crate::bindings::dataframe_utils::{
            extract_keyed_table_rows, extract_real_f64, is_missing_cell,
        };
        let keyed =
            extract_keyed_table_rows(df, label_column, &["label"], false, "from_dataframe")?;
        let mut rows: Vec<(String, Vec<Option<f64>>)> = Vec::with_capacity(keyed.rows.len());
        for (label, raw_cells) in keyed.rows {
            let mut cells = Vec::with_capacity(keyed.columns.len());
            for (column, cell) in keyed.columns.iter().zip(raw_cells) {
                if is_missing_cell(&cell)? {
                    cells.push(None);
                    continue;
                }
                let value = extract_real_f64(&cell, "cell").map_err(|_| {
                    value_error(format!(
                        "from_dataframe cell ({label:?}, {column}) is not numeric"
                    ))
                })?;
                cells.push((!value.is_nan()).then_some(value));
            }
            rows.push((label, cells));
        }
        let headers: Vec<&str> = keyed.columns.iter().map(String::as_str).collect();
        let rows: Vec<(&str, Vec<Option<f64>>)> = rows
            .iter()
            .map(|(label, cells)| (label.as_str(), cells.clone()))
            .collect();
        SourceTable::from_rows(section, &headers, &rows)
            .map(|inner| Self { inner })
            .map_err(statements_to_py)
    }

    #[doc = pydoc!("finstack_quant.statements._source", "SourceTable.append")]
    #[pyo3(text_signature = "($self, other)")]
    fn append(&self, other: PyRef<'_, Self>) -> PyResult<Self> {
        self.inner
            .clone()
            .append(other.inner.clone())
            .map(|inner| Self { inner })
            .map_err(statements_to_py)
    }
}

#[doc = pydoc!("finstack_quant.statements._source", "SourceMapping")]
#[pyclass(name = "SourceMapping", module = "finstack_quant.statements", frozen)]
#[derive(Clone)]
pub struct PySourceMapping {
    pub(crate) inner: SourceMapping,
}

wire_methods!(
    PySourceMapping,
    SourceMapping,
    "SourceMapping",
    module = "finstack_quant.statements._source",
    validate_with = statements_to_py
);

py_getters!(PySourceMapping("SourceMapping", module = "finstack_quant.statements._source") |s| {
    taxonomy -> &str = &s.inner.taxonomy;
    scale -> f64 = s.inner.scale;
    tie_out_tolerance -> Option<f64> = s.inner.tie_out_tolerance;
});

serde_getters!(
    PySourceMapping(
        "SourceMapping",
        module = "finstack_quant.statements._source"
    ) | s
        | {
            currency = &s.inner.currency;
            available_on = &s.inner.available_on;
            sections = &s.inner.sections;
            columns = &s.inner.columns;
            rows = &s.inner.rows;
        }
);

impl PySourceTable {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(statements_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PySourceTable,
    "SourceTable",
    module = "finstack_quant.statements._source"
);

impl PyMappingDiff {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(statements_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyMappingDiff,
    "MappingDiff",
    module = "finstack_quant.statements._source"
);

serde_repr!(PySourceMapping, "SourceMapping");

#[pymethods]
impl PySourceMapping {
    #[new]
    #[pyo3(signature = (mapping), text_signature = "(mapping)")]
    fn new(py: Python<'_>, mapping: &Bound<'_, PyAny>) -> PyResult<Self> {
        let inner: SourceMapping =
            crate::bindings::json_bridge::py_to_serde(py, mapping, "source mapping")?;
        inner.validate().map_err(statements_to_py)?;
        Ok(Self { inner })
    }

    #[staticmethod]
    #[doc = pydoc!("finstack_quant.statements._source", "SourceMapping.from_suggestions")]
    #[pyo3(text_signature = "(mapping, suggestions, decisions)")]
    fn from_suggestions(
        py: Python<'_>,
        mapping: &Bound<'_, PyAny>,
        suggestions: &Bound<'_, PyAny>,
        decisions: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let mapping: SourceMapping =
            crate::bindings::json_bridge::py_to_serde(py, mapping, "source mapping")?;
        let suggestions: Vec<finstack_quant_statements::source::RowSuggestion> =
            crate::bindings::json_bridge::py_to_serde(py, suggestions, "suggestions")?;
        let decisions: indexmap::IndexMap<String, finstack_quant_statements::source::RowDecision> =
            crate::bindings::json_bridge::py_to_serde(py, decisions, "decisions")?;
        SourceMapping::from_suggestions(mapping, &suggestions, &decisions)
            .map(|inner| Self { inner })
            .map_err(statements_to_py)
    }

    #[doc = pydoc!("finstack_quant.statements._source", "SourceMapping.diff")]
    #[pyo3(text_signature = "($self, source)")]
    fn diff(&self, source: PyRef<'_, PySourceTable>) -> PyResult<PyMappingDiff> {
        self.inner
            .diff(&source.inner)
            .map(|inner| PyMappingDiff { inner })
            .map_err(statements_to_py)
    }
}

#[doc = pydoc!("finstack_quant.statements._source", "MappingDiff")]
#[pyclass(name = "MappingDiff", module = "finstack_quant.statements", eq, frozen)]
#[derive(Clone, PartialEq)]
pub struct PyMappingDiff {
    pub(crate) inner: MappingDiff,
}

wire_methods!(
    PyMappingDiff,
    MappingDiff,
    "MappingDiff",
    module = "finstack_quant.statements._source"
);

serde_getters!(
    PyMappingDiff("MappingDiff", module = "finstack_quant.statements._source") | s | {
        new_rows = &s.inner.new_rows;
        gone_rows = &s.inner.gone_rows;
        new_columns = &s.inner.new_columns;
        gone_columns = &s.inner.gone_columns;
        gone_sections = &s.inner.gone_sections;
    }
);

serde_repr!(PyMappingDiff, "MappingDiff");

/// Register source table and mapping classes.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PySourceTable>()?;
    m.add_class::<PySourceMapping>()?;
    m.add_class::<PyMappingDiff>()?;
    Ok(())
}
