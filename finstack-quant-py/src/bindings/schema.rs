//! Python bindings for `finstack_quant::schema`, the whole-workspace registry.
//!
//! The per-domain `finstack_quant.<domain>.schema` namespaces each list only
//! their own crate's contracts, which means a caller wanting to advertise every
//! contract has to already know the domain list. This namespace is the one that
//! does not: it merges all fourteen domain registries and labels every row with
//! the domain that owns it.

use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::bindings::pydoc::pydoc;
use crate::bindings::schema_registry::{register_schema_namespace, schema_registry_functions};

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
    register_schema_namespace(
        parent,
        pydoc!("finstack_quant.schema", "__module__"),
        &["domains", "get", "index", "validate"],
        |m| {
            add_registry_functions(m)?;
            m.add_function(wrap_pyfunction!(domains, m)?)?;
            Ok(())
        },
    )
}
