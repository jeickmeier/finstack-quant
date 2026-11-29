//! Python bindings for `finstack_quant_attribution::schema`.
//!
//! Schemas are rendered from the crate's registry on demand, so a schema read
//! from Python always describes the exact wire format the installed wheel
//! accepts and the extension module carries no copy of the checked-in JSON.

use crate::bindings::schema_registry::{register_schema_namespace, schema_registry_functions};
use pyo3::prelude::*;
use pyo3::types::PyModule;

schema_registry_functions!("attribution", "finstack_quant.attribution.schema");

/// Register the `finstack_quant.attribution.schema` Python namespace.
pub fn register(_py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    register_schema_namespace(
        parent,
        crate::bindings::pydoc::pydoc!("finstack_quant.attribution.schema", "__module__"),
        &["get", "index", "validate"],
        add_registry_functions,
    )
}
