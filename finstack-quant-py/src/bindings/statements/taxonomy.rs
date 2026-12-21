//! Python wrapper for the standard line-item taxonomy
//! (`finstack_quant_statements::taxonomy`).

use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{py_getters, serde_getters, serde_repr, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::statements_to_py;
use finstack_quant_statements::taxonomy::Taxonomy;
use indexmap::IndexMap;
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.statements._taxonomy", "Taxonomy")]
#[pyclass(name = "Taxonomy", module = "finstack_quant.statements", frozen)]
#[derive(Clone)]
pub struct PyTaxonomy {
    pub(crate) inner: Taxonomy,
}

wire_methods!(
    PyTaxonomy,
    Taxonomy,
    "Taxonomy",
    module = "finstack_quant.statements._taxonomy",
    validate_with = statements_to_py
);

py_getters!(PyTaxonomy("Taxonomy", module = "finstack_quant.statements._taxonomy") |s| {
    id -> &str = &s.inner.id;
});

serde_getters!(
    PyTaxonomy("Taxonomy", module = "finstack_quant.statements._taxonomy") | s | {
        items = &s.inner.items;
    }
);

serde_repr!(PyTaxonomy, "Taxonomy");

#[pymethods]
impl PyTaxonomy {
    #[doc = pydoc!("finstack_quant.statements._taxonomy", "Taxonomy.load")]
    #[staticmethod]
    #[pyo3(text_signature = "(id)")]
    fn load(id: &str) -> PyResult<Self> {
        Taxonomy::load(id)
            .map(|inner| Self { inner })
            .map_err(statements_to_py)
    }

    #[doc = pydoc!("finstack_quant.statements._taxonomy", "Taxonomy.builtin_ids")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn builtin_ids() -> Vec<&'static str> {
        Taxonomy::builtin_ids().collect()
    }

    #[doc = pydoc!("finstack_quant.statements._taxonomy", "Taxonomy.suggest")]
    #[pyo3(text_signature = "($self, source)")]
    fn suggest<'py>(
        &self,
        py: Python<'py>,
        source: PyRef<'_, super::source::PySourceTable>,
    ) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.suggest(&source.inner))
    }

    #[doc = pydoc!("finstack_quant.statements._taxonomy", "Taxonomy.with_aliases")]
    #[pyo3(text_signature = "($self, aliases)")]
    fn with_aliases(&self, aliases: IndexMap<String, Vec<String>>) -> PyResult<Self> {
        self.inner
            .clone()
            .with_aliases(&aliases)
            .map(|inner| Self { inner })
            .map_err(statements_to_py)
    }
}

#[doc = pydoc!("finstack_quant.statements._taxonomy", "suggestions_table")]
#[pyfunction]
#[pyo3(text_signature = "(rows)")]
fn suggestions_table(
    py: Python<'_>,
    rows: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    let rows: Vec<finstack_quant_statements::source::RowSuggestion> =
        crate::bindings::json_bridge::py_to_serde(py, rows, "rows")?;
    let table =
        finstack_quant_statements::source::suggestions_table(&rows).map_err(statements_to_py)?;
    crate::bindings::core::table::PyArrowTable::from_envelope(&table)
}

/// Register taxonomy classes.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyTaxonomy>()?;
    m.add_function(pyo3::wrap_pyfunction!(suggestions_table, m)?)?;
    Ok(())
}
