//! Python bindings for `finstack_quant_calibration`'s schema registry.

use crate::bindings::schema_registry::{register_schema_namespace, schema_registry_functions};
use pyo3::prelude::*;
use pyo3::types::PyModule;

/// Docstring for the `finstack_quant.calibration.schema` namespace.
const MODULE_DOC: &str = "Compiled-in JSON Schemas for calibration envelopes and raw market quotes.\n\nUse `index()` to list the calibration crate's contracts, `get(selector)` to fetch one, and `validate(selector, payload)` for pointer-precise validation.\n\nExamples\n--------\n>>> import json\n>>> from finstack_quant.calibration import schema\n>>> json.loads(schema.get(\"calibration.schema.json\"))[\"$schema\"]\n'https://json-schema.org/draft/2020-12/schema'\n";

schema_registry_functions!("calibration", "finstack_quant.calibration.schema");

/// Register the `finstack_quant.calibration.schema` Python namespace.
pub fn register(_py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    register_schema_namespace(
        parent,
        MODULE_DOC,
        &["get", "index", "validate"],
        add_registry_functions,
    )
}
