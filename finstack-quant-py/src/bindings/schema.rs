//! Python bindings for `finstack_quant::schema`, the whole-workspace registry.
//!
//! Each index row names its domain, including domains such as `models` that
//! have no dedicated Python schema submodule.

use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::bindings::module_utils::register_submodule;
use crate::bindings::pydoc::pydoc;
use crate::bindings::schema_registry::schema_registry_functions;

schema_registry_functions!("finstack_quant.schema");

#[doc = pydoc!("finstack_quant.schema", "domains")]
#[pyfunction]
#[pyo3(text_signature = "()")]
fn domains() -> Vec<&'static str> {
    finstack_quant::schema::domains()
}

/// Register the `finstack_quant.schema` Python namespace.
///
/// # Errors
///
/// Returns a `PyErr` if any function cannot be registered.
pub fn register(_py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    register_submodule(
        parent,
        "schema",
        pydoc!("finstack_quant.schema", "__module__"),
        &["domains", "get", "index", "validate"],
        |m| {
            add_registry_functions(m)?;
            m.add_function(wrap_pyfunction!(domains, m)?)?;
            Ok(())
        },
    )
}
