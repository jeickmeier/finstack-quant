//! Python bindings for `finstack_quant.valuations.schema`.
//!
//! Every schema and validator exposed here routes through the process-wide
//! cache in `finstack_quant::schema`, so a Python process never compiles or
//! pins duplicate copies of the valuations schemas or validators.

use crate::bindings::pydoc::pydoc;
use crate::bindings::schema_registry::{register_schema_namespace, schema_registry_functions};
use pyo3::prelude::*;
use pyo3::types::PyModule;
use serde_json::Value;

use finstack_quant::schema as canonical;

use crate::errors::{core_to_py, serde_json_to_py};

/// Decode a caller-supplied payload before handing it to canonical validation.
fn parse_instance(instrument_json: &str) -> PyResult<Value> {
    serde_json::from_str(instrument_json)
        .map_err(|err| serde_json_to_py(err, "invalid instrument JSON"))
}

#[doc = pydoc!("finstack_quant.valuations.schema", "instrument_types")]
#[pyfunction]
#[pyo3(text_signature = "()")]
fn instrument_types() -> Vec<&'static str> {
    canonical::instrument_types().to_vec()
}

#[doc = pydoc!("finstack_quant.valuations.schema", "validate_instrument_envelope_json")]
#[pyfunction]
#[pyo3(text_signature = "(instrument_json)")]
fn validate_instrument_envelope_json(instrument_json: &Bound<'_, PyAny>) -> PyResult<String> {
    let instrument_json = crate::bindings::extract::envelope_json_text(instrument_json)?;
    let instance = parse_instance(&instrument_json)?;
    canonical::validate_instrument_envelope_json(&instance).map_err(core_to_py)?;
    canonical_json(&instance)
}

#[doc = pydoc!("finstack_quant.valuations.schema", "validate_instrument_type_json")]
#[pyfunction]
#[pyo3(text_signature = "(instrument_type, instrument_json)")]
fn validate_instrument_type_json(
    instrument_type: &str,
    instrument_json: &Bound<'_, PyAny>,
) -> PyResult<String> {
    let instrument_json = crate::bindings::extract::envelope_json_text(instrument_json)?;
    let instance = parse_instance(&instrument_json)?;
    canonical::validate_instrument_type_json(instrument_type, &instance).map_err(core_to_py)?;
    canonical_json(&instance)
}

/// Re-serialize a validated instance as canonical compact JSON.
fn canonical_json(instance: &Value) -> PyResult<String> {
    serde_json::to_string(instance).map_err(|err| {
        crate::errors::value_error(format!("failed to canonicalize instrument JSON: {err}"))
    })
}

schema_registry_functions!("valuations", "finstack_quant.valuations.schema");

/// Register the `finstack_quant.valuations.schema` Python namespace.
pub fn register(_py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let exports = [
        "get",
        "index",
        "instrument_types",
        "validate",
        "validate_instrument_envelope_json",
        "validate_instrument_type_json",
    ];
    register_schema_namespace(
        parent,
        pydoc!("finstack_quant.valuations.schema", "__module__"),
        &exports,
        |module| {
            add_registry_functions(module)?;
            module.add_function(wrap_pyfunction!(instrument_types, module)?)?;
            module.add_function(wrap_pyfunction!(validate_instrument_envelope_json, module)?)?;
            module.add_function(wrap_pyfunction!(validate_instrument_type_json, module)?)
        },
    )
}
