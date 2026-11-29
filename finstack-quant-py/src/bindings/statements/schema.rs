//! Python bindings for the canonical statements schema registry.

use crate::bindings::pydoc::pydoc;
use crate::bindings::schema_registry::{register_schema_namespace, schema_registry_functions};
use pyo3::prelude::*;
use pyo3::types::PyModule;

schema_registry_functions!("statements", "finstack_quant.statements.schema");

/// Register the statements schema namespace.
pub fn register(_py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    register_schema_namespace(
        parent,
        pydoc!("finstack_quant.statements.schema", "__module__"),
        &["get", "index", "validate"],
        add_registry_functions,
    )
}
