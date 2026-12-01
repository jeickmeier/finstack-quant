//! Python bindings for `finstack_quant_calibration`'s schema registry.

use crate::bindings::schema_registry::{register_schema_namespace, schema_registry_functions};
use pyo3::prelude::*;
use pyo3::types::PyModule;

schema_registry_functions!("calibration", "finstack_quant.calibration.schema");

/// Register the `finstack_quant.calibration.schema` Python namespace.
pub fn register(_py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    register_schema_namespace(
        parent,
        crate::bindings::pydoc::pydoc!("finstack_quant.calibration.schema", "__module__"),
        &["get", "index", "validate"],
        add_registry_functions,
    )
}
