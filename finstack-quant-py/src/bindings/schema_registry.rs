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

use crate::bindings::module_utils::{attach_submodule, new_submodule};
use crate::errors::{core_to_py, serde_json_to_py};
use finstack_quant_core::schema::SchemaArtifact;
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
    attach_submodule(parent, &module)
}

/// Render the workspace index or the index for a single domain.
pub(crate) fn index_json(py: Python<'_>, domain: Option<&str>) -> PyResult<String> {
    py.detach(|| {
        let value = match domain {
            Some(name) => finstack_quant::schema::index_for_domain(name),
            None => finstack_quant::schema::index(),
        }
        .map_err(core_to_py)?;
        pretty_json(&value, "serialize index")
    })
}

fn find_artifact(
    domain: Option<&str>,
    selector: &str,
) -> finstack_quant_core::Result<&'static SchemaArtifact> {
    match domain {
        Some(name) => {
            let registry = finstack_quant::schema::domain_registry(name)?;
            finstack_quant_core::schema::find_schema_artifact(registry, selector)
        }
        None => finstack_quant::schema::find(selector),
    }
}

/// Render the selected schema in its requested profile.
pub(crate) fn get_json(
    py: Python<'_>,
    domain: Option<&str>,
    selector: &str,
    profile: &str,
) -> PyResult<String> {
    py.detach(|| {
        let artifact = find_artifact(domain, selector).map_err(core_to_py)?;
        let value =
            finstack_quant::schema::render_profile(artifact, profile).map_err(core_to_py)?;
        pretty_json(&value, "serialize schema")
    })
}

/// Validate one JSON payload against the selected schema.
pub(crate) fn validate_json(
    py: Python<'_>,
    domain: Option<&str>,
    selector: &str,
    payload: &str,
) -> PyResult<String> {
    py.detach(|| {
        let artifact = find_artifact(domain, selector).map_err(core_to_py)?;
        let payload = serde_json::from_str(payload)
            .map_err(|error| serde_json_to_py(error, "payload is not JSON"))?;
        let failures = finstack_quant::schema::validate(artifact, &payload).map_err(core_to_py)?;
        pretty_json(&failures, "serialize report")
    })
}

fn pretty_json(value: &impl serde::Serialize, context: &str) -> PyResult<String> {
    serde_json::to_string_pretty(value).map_err(|error| serde_json_to_py(error, context))
}

/// Generate `index`, `get` and `validate` for a workspace or per-crate schema namespace.
///
/// # Arguments
///
/// * `$domain` - Optional registered umbrella schema domain name (for example
///   `"core"`, `"valuations"`, or `"factor_model"`). Omit for the merged
///   whole-workspace `finstack_quant.schema` namespace.
/// * `$module` - Public dotted path of the schema namespace
///   (`"finstack_quant.core.schema"`); the three docstrings come from its stub.
macro_rules! schema_registry_functions {
    ($module:literal) => {
        $crate::bindings::schema_registry::schema_registry_functions!(@emit None, $module);
    };
    ($domain:literal, $module:literal) => {
        $crate::bindings::schema_registry::schema_registry_functions!(@emit Some($domain), $module);
    };
    (@emit $domain:expr_2021, $module:literal) => {
        #[doc = $crate::bindings::pydoc::pydoc!($module, "index")]
        #[::pyo3::pyfunction]
        #[pyo3(text_signature = "()")]
        fn index(py: ::pyo3::Python<'_>) -> ::pyo3::PyResult<String> {
            $crate::bindings::schema_registry::index_json(py, $domain)
        }

        #[doc = $crate::bindings::pydoc::pydoc!($module, "get")]
        #[::pyo3::pyfunction]
        #[pyo3(signature = (selector, profile = "canonical"), text_signature = "(selector, profile='canonical')")]
        fn get(py: ::pyo3::Python<'_>, selector: &str, profile: &str) -> ::pyo3::PyResult<String> {
            $crate::bindings::schema_registry::get_json(py, $domain, selector, profile)
        }

        #[doc = $crate::bindings::pydoc::pydoc!($module, "validate")]
        #[::pyo3::pyfunction]
        #[pyo3(text_signature = "(selector, payload)")]
        fn validate(
            py: ::pyo3::Python<'_>,
            selector: &str,
            payload: &str,
        ) -> ::pyo3::PyResult<String> {
            $crate::bindings::schema_registry::validate_json(py, $domain, selector, payload)
        }

        /// Add `index`, `get` and `validate` to a schema namespace module.
        ///
        /// # Errors
        ///
        /// Returns a `PyErr` if any function cannot be registered.
        fn add_registry_functions(
            m: &::pyo3::Bound<'_, ::pyo3::types::PyModule>,
        ) -> ::pyo3::PyResult<()> {
            use ::pyo3::types::PyModuleMethods as _;
            m.add_function(::pyo3::wrap_pyfunction!(index, m)?)?;
            m.add_function(::pyo3::wrap_pyfunction!(get, m)?)?;
            m.add_function(::pyo3::wrap_pyfunction!(validate, m)?)?;
            Ok(())
        }
    };
}

/// Generate a complete standard `finstack_quant.<domain>.schema` binding module
/// exposing `get`, `index`, and `validate`.
macro_rules! domain_schema {
    ($domain:literal, $module:literal) => {
        $crate::bindings::schema_registry::schema_registry_functions!($domain, $module);

        /// Register the scoped Python schema namespace.
        pub fn register(
            _py: ::pyo3::Python<'_>,
            parent: &::pyo3::Bound<'_, ::pyo3::types::PyModule>,
        ) -> ::pyo3::PyResult<()> {
            $crate::bindings::schema_registry::register_schema_namespace(
                parent,
                $crate::bindings::pydoc::pydoc!($module, "__module__"),
                &["get", "index", "validate"],
                add_registry_functions,
            )
        }
    };
}

pub(crate) use domain_schema;
pub(crate) use schema_registry_functions;
