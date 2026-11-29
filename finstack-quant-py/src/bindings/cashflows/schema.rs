//! Python bindings for `finstack_quant_cashflows::schema`.
//!
//! The scoped registry lists, renders, and validates cashflow contracts by
//! canonical URI, registry path, or filename.

use crate::bindings::pydoc::pydoc;
use crate::bindings::schema_registry::{register_schema_namespace, schema_registry_functions};
use pyo3::prelude::*;
use pyo3::types::PyModule;

schema_registry_functions!("cashflows", "finstack_quant.cashflows.schema");

/// Register the `finstack_quant.cashflows.schema` Python namespace.
pub fn register(_py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    register_schema_namespace(
        parent,
        pydoc!("finstack_quant.cashflows.schema", "__module__"),
        &["get", "index", "validate"],
        add_registry_functions,
    )
}
