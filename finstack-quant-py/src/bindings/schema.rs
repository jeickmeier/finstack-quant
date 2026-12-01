//! Python bindings for `finstack_quant::schema`, the whole-workspace registry.
//!
//! The eleven per-domain `finstack_quant.<domain>.schema` namespaces each list
//! only their own crate's contracts, which means a caller wanting to advertise
//! every contract has to already know the domain list. This namespace is the
//! one that does not: it merges all eleven registries and labels every row with
//! the domain that owns it.

use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule};

use crate::bindings::pydoc::pydoc;
use crate::bindings::schema_registry::{get_json, index_json, validate_json};

#[doc = pydoc!("finstack_quant.schema", "index")]
#[pyfunction]
#[pyo3(text_signature = "()")]
fn index(py: Python<'_>) -> PyResult<String> {
    index_json(py, None)
}

#[doc = pydoc!("finstack_quant.schema", "get")]
#[pyfunction]
#[pyo3(signature = (selector, profile = "canonical"), text_signature = "(selector, profile='canonical')")]
fn get(py: Python<'_>, selector: &str, profile: &str) -> PyResult<String> {
    get_json(py, None, selector, profile)
}

#[doc = pydoc!("finstack_quant.schema", "validate")]
#[pyfunction]
#[pyo3(text_signature = "(selector, payload)")]
fn validate(py: Python<'_>, selector: &str, payload: &str) -> PyResult<String> {
    validate_json(py, None, selector, payload)
}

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
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "schema")?;
    m.setattr("__doc__", pydoc!("finstack_quant.schema", "__module__"))?;

    m.add_function(wrap_pyfunction!(index, &m)?)?;
    m.add_function(wrap_pyfunction!(get, &m)?)?;
    m.add_function(wrap_pyfunction!(validate, &m)?)?;
    m.add_function(wrap_pyfunction!(domains, &m)?)?;

    let exports = ["domains", "get", "index", "validate"];
    m.setattr("__all__", PyList::new(py, exports)?)?;

    crate::bindings::module_utils::attach_submodule(parent, &m)?;
    Ok(())
}
