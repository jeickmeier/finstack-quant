//! Python bindings for `finstack_quant_margin::schema`.
//!
//! Schemas are rendered from the crate's registry on demand, so a schema read
//! from Python always describes the exact wire format the installed wheel
//! accepts and the extension module carries no copy of the checked-in JSON.

use crate::bindings::schema_registry::{register_schema_namespace, schema_registry_functions};
use pyo3::prelude::*;
use pyo3::types::PyModule;

/// Docstring for the `finstack_quant.margin.schema` Python namespace.
const MODULE_DOC: &str = "Compiled-in JSON Schema for the margin wire format.\n\nOne artifact with three closed root shapes: an OTC margin spec, a CSA spec,\nor a margin call.\n\nUse `index()` to see what this crate publishes, `get(selector)` to fetch one\nschema, and `validate(selector, payload)` to check a payload and get back the\nJSON Pointer of anything that failed.\n\nExamples\n--------\n>>> import json\n>>> from finstack_quant.margin import schema\n>>> json.loads(schema.get(\"margin.schema.json\"))[\"$schema\"]\n'https://json-schema.org/draft/2020-12/schema'\n";

schema_registry_functions!("margin", "finstack_quant.margin.schema");

/// Register the `finstack_quant.margin.schema` Python namespace.
pub fn register(_py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    register_schema_namespace(
        parent,
        MODULE_DOC,
        &["get", "index", "validate"],
        add_registry_functions,
    )
}
