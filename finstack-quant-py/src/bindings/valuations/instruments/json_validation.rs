//! Canonical instrument JSON validation and envelope helpers.

use finstack_quant_valuations::pricer::InstrumentEnvelopeInput;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyString};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._json_validation", "validate_instrument_json")]
#[pyfunction]
#[pyo3(signature = (json, metric_pricing_overrides=None, type_tag=None))]
pub(super) fn validate_instrument_json(
    py: Python<'_>,
    json: &Bound<'_, PyAny>,
    metric_pricing_overrides: Option<&Bound<'_, PyDict>>,
    type_tag: Option<&str>,
) -> PyResult<String> {
    let text = json
        .cast::<PyString>()
        .ok()
        .and_then(|text| text.to_str().ok());
    let envelope = if let Some(text) = text {
        InstrumentEnvelopeInput::Json(text)
    } else if json.is_instance_of::<PyDict>() {
        InstrumentEnvelopeInput::Mapping(crate::bindings::module_utils::py_to_json_value(
            py,
            json,
            "instrument",
        )?)
    } else {
        return Err(crate::errors::type_error(
            "expected a canonical instrument envelope as a dict or JSON string",
        ));
    };
    let overrides = metric_pricing_overrides
        .map(|patch| {
            crate::bindings::module_utils::py_to_serde(
                py,
                patch.as_any(),
                "metric_pricing_overrides",
            )
        })
        .transpose()?;
    py.detach(|| envelope.validate(overrides.as_ref(), type_tag))
        .map_err(crate::errors::core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._json_validation", "instrument_envelope_from_spec")]
#[pyfunction]
#[pyo3(text_signature = "(type_tag, spec)")]
pub(super) fn instrument_envelope_from_spec<'py>(
    py: Python<'py>,
    type_tag: &str,
    spec: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec = crate::bindings::module_utils::py_to_json_value(py, spec, "spec")?;
    let envelope = finstack_quant_valuations::pricer::instrument_envelope_from_spec(type_tag, spec)
        .map_err(crate::errors::core_to_py)?;
    crate::bindings::json_bridge::serde_to_py(py, &envelope)
}
