//! Python bindings for `finstack_quant_attribution::schema`.
//!
//! Schemas are rendered from the crate's registry on demand, so a schema read
//! from Python always describes the exact wire format the installed wheel
//! accepts and the extension module carries no copy of the checked-in JSON.

use crate::bindings::schema_registry::{register_schema_namespace, schema_registry_functions};
use pyo3::prelude::*;
use pyo3::types::PyModule;

/// Docstring for the `finstack_quant.attribution.schema` Python namespace.
const MODULE_DOC: &str = "Compiled-in JSON Schemas for the attribution wire format.\n\nThe run specification you author and the result envelope the engine emits.\n\nUse `index()` to see what this crate publishes, `get(selector)` to fetch one\nschema, and `validate(selector, payload)` to check a payload and get back the\nJSON Pointer of anything that failed.\n\nExamples\n--------\n>>> import json\n>>> from finstack_quant.attribution import schema\n>>> json.loads(schema.get(\"attribution.schema.json\"))[\"$schema\"]\n'https://json-schema.org/draft/2020-12/schema'\n";

schema_registry_functions!("attribution", "finstack_quant.attribution.schema");

/// Register the `finstack_quant.attribution.schema` Python namespace.
pub fn register(_py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    register_schema_namespace(
        parent,
        MODULE_DOC,
        &["get", "index", "validate"],
        add_registry_functions,
    )
}
