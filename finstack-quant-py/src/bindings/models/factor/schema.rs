//! Python bindings for `finstack_quant_factor::schema`.

use crate::bindings::schema_registry::{register_schema_namespace, schema_registry_functions};
use pyo3::prelude::*;
use pyo3::types::PyModule;

schema_registry_functions!("factor_model", "finstack_quant.models.factor.schema");

/// Register the `finstack_quant.models.factor.schema` Python namespace.
pub fn register(_py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    register_schema_namespace(
        parent,
        crate::bindings::pydoc::pydoc!("finstack_quant.models.factor.schema", "__module__"),
        &["get", "index", "validate"],
        add_registry_functions,
    )
}
