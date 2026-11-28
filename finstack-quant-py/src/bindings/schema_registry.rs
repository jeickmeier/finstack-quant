//! Registry-backed schema access shared by every `finstack_quant.*.schema` namespace.
//!
//! The per-crate accessors elsewhere in these bindings return one named schema
//! each, which requires the caller to already know what exists. The three
//! functions generated here are the discovery surface instead: `index` lists
//! every contract the crate publishes, `get` fetches one by path, and
//! `validate` checks a payload and reports where it failed.
//!
//! Schemas are rendered from the crate's `ARTIFACTS` registry on demand and
//! cached in `finstack_quant::schema`, so nothing can drift from the installed
//! wheel and the extension module carries no copy of the checked-in JSON.

use crate::bindings::module_utils::{Exposure, attach_submodule, new_submodule};
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule};

/// Install a scoped schema registry as a compiled Python submodule.
///
/// # Arguments
///
/// * `parent` - Importable domain package that owns the schema namespace.
/// * `doc` - Help text for the resulting module.
/// * `exports` - Public attribute names in their published order.
/// * `add_functions` - Registers the domain's registry endpoints and any
///   specialized validators on the newly created module.
///
/// # Errors
///
/// Returns a Python exception if module creation or registration fails.
pub(crate) fn register_schema_namespace(
    parent: &Bound<'_, PyModule>,
    doc: &str,
    exports: &[&str],
    add_functions: impl FnOnce(&Bound<'_, PyModule>) -> PyResult<()>,
) -> PyResult<()> {
    let module = new_submodule(parent, "schema")?;
    module.setattr("__doc__", doc)?;
    add_functions(&module)?;
    module.setattr(
        "__all__",
        PyList::new(parent.py(), exports.iter().copied())?,
    )?;
    attach_submodule(parent, &module, Exposure::Compiled)
}

/// Generate `index`, `get` and `validate` for one crate's schema namespace.
///
/// # Arguments
///
/// * `$domain` - Registered umbrella schema domain name (for example `"core"`,
///   `"valuations"`, or `"factor_model"`).
/// * `$module` - Public dotted path of the schema namespace
///   (`"finstack_quant.core.schema"`); the three docstrings come from its stub.
macro_rules! schema_registry_functions {
    ($domain:literal, $module:literal) => {
        #[doc = $crate::bindings::pydoc::pydoc!($module, "index")]
        #[pyfunction]
        #[pyo3(text_signature = "()")]
        fn index() -> PyResult<String> {
            let value = finstack_quant::schema::index_for_domain($domain)
                .map_err(crate::errors::core_to_py)?;
            serde_json::to_string_pretty(&value).map_err(|error| {
                pyo3::exceptions::PyValueError::new_err(format!("serialize index: {error}"))
            })
        }

        #[doc = $crate::bindings::pydoc::pydoc!($module, "get")]
        #[pyfunction]
        #[pyo3(signature = (selector, profile = "canonical"), text_signature = "(selector, profile='canonical')")]
        fn get(selector: &str, profile: &str) -> PyResult<String> {
            let registry = finstack_quant::schema::domain_registry($domain)
                .map_err(crate::errors::core_to_py)?;
            let artifact = finstack_quant_core::schema::find_schema_artifact(registry, selector)
                .map_err(crate::errors::core_to_py)?;
            let value = finstack_quant::schema::render_profile(artifact, profile)
                .map_err(crate::errors::core_to_py)?;
            serde_json::to_string_pretty(&value).map_err(|error| {
                pyo3::exceptions::PyValueError::new_err(format!("serialize schema: {error}"))
            })
        }

        #[doc = $crate::bindings::pydoc::pydoc!($module, "validate")]
        #[pyfunction]
        #[pyo3(text_signature = "(selector, payload)")]
        fn validate(selector: &str, payload: &str) -> PyResult<String> {
            let registry = finstack_quant::schema::domain_registry($domain)
                .map_err(crate::errors::core_to_py)?;
            let artifact = finstack_quant_core::schema::find_schema_artifact(registry, selector)
                .map_err(crate::errors::core_to_py)?;
            let parsed: serde_json::Value = serde_json::from_str(payload).map_err(|error| {
                pyo3::exceptions::PyValueError::new_err(format!("payload is not JSON: {error}"))
            })?;
            let failures = finstack_quant::schema::validate(artifact, &parsed)
                .map_err(crate::errors::core_to_py)?;
            serde_json::to_string_pretty(&failures).map_err(|error| {
                pyo3::exceptions::PyValueError::new_err(format!("serialize report: {error}"))
            })
        }

        /// Add `index`, `get` and `validate` to a schema namespace module.
        ///
        /// # Errors
        ///
        /// Returns a `PyErr` if any function cannot be registered.
        fn add_registry_functions(m: &Bound<'_, pyo3::types::PyModule>) -> PyResult<()> {
            m.add_function(wrap_pyfunction!(index, m)?)?;
            m.add_function(wrap_pyfunction!(get, m)?)?;
            m.add_function(wrap_pyfunction!(validate, m)?)?;
            Ok(())
        }
    };
}

pub(crate) use schema_registry_functions;
