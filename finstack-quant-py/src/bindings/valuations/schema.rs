//! Python bindings for `finstack_quant.valuations.schema`.
//!
//! Every schema and validator exposed here routes through the process-wide
//! cache in `finstack_quant::schema`, so a Python process never compiles or
//! pins duplicate copies of the valuations schemas or validators.

use crate::bindings::module_utils::register_submodule;
use crate::bindings::pydoc::pydoc;
use crate::bindings::schema_registry::schema_registry_functions;
use pyo3::prelude::*;
use pyo3::types::PyModule;

use finstack_quant::schema as canonical;

#[doc = pydoc!("finstack_quant.valuations.schema", "instrument_types")]
#[pyfunction]
#[pyo3(text_signature = "()")]
fn instrument_types() -> Vec<&'static str> {
    canonical::instrument_types().to_vec()
}

schema_registry_functions!("valuations", "finstack_quant.valuations.schema");

/// Register the `finstack_quant.valuations.schema` Python namespace.
pub fn register(_py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let exports = ["get", "index", "instrument_types", "validate"];
    register_submodule(
        parent,
        "schema",
        pydoc!("finstack_quant.valuations.schema", "__module__"),
        &exports,
        |module| {
            add_registry_functions(module)?;
            module.add_function(wrap_pyfunction!(instrument_types, module)?)
        },
    )
}
