//! Shared argument extraction helpers for PyO3 bindings.
//!
//! A Python `str` argument is a value (a label, a code, a date), never a JSON
//! document. A parameter that takes a typed object is declared with its
//! `#[pyclass]` type, so no helper is needed for it; JSON text reaches such a
//! parameter through the class's own `from_json`.
//!
//! What remains here is the one input with two structured forms and the unit
//! coercers:
//!
//! - [`extract_instrument`]: a typed instrument instance (cloned, no JSON) or
//!   a canonical envelope `dict`. An envelope dict is the only form for an
//!   instrument that has no typed class.
//! - [`envelope_json_text`]: envelope `dict` or text, for the validators whose
//!   subject is the envelope document itself.

use pyo3::prelude::*;

use crate::bindings::valuations::instruments::extract_typed_instrument;
use crate::errors::core_to_py;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::pricer::ParsedInstrument;

// Instrument — typed-or-JSON extraction

/// An instrument argument: a typed instance's native payload, or canonical
/// envelope JSON text serialized from an envelope `dict`.
///
/// The typed arm skips the JSON round trip; the envelope arm parses through
/// the Rust envelope loader. Both prepare instruments identically: overrides
/// merge before validation, and validation runs once.
pub enum InstrumentArg {
    /// Clone of a typed instance's inner Rust instrument, not yet validated.
    Typed(Box<InstrumentJson>),
    /// Canonical `finstack_quant.instrument/1` envelope JSON text.
    Envelope(String),
}

impl InstrumentArg {
    /// Merge optional metric pricing overrides, validate, and box the
    /// instrument for pricing dispatch.
    ///
    /// # Arguments
    ///
    /// * `metric_pricing_overrides` - Optional `MetricPricingOverrides` JSON
    ///   patch merged before validation; `None` keeps stored controls.
    /// * `instrument_pricing_overrides` - Optional patch for instrument-owned
    ///   quotes and models, applied to the owned pricing copy.
    pub fn into_parsed(
        self,
        metric_pricing_overrides: Option<&str>,
        instrument_pricing_overrides: Option<&serde_json::Value>,
    ) -> finstack_quant_core::Result<ParsedInstrument> {
        match self {
            Self::Typed(instrument) => ParsedInstrument::from_instrument_json(
                *instrument,
                metric_pricing_overrides,
                instrument_pricing_overrides,
            ),
            Self::Envelope(json) => {
                finstack_quant_valuations::pricer::parse_boxed_instrument_from_json(
                    &json,
                    metric_pricing_overrides,
                    instrument_pricing_overrides,
                )
            }
        }
    }

    /// Validate the instrument and return its tagged payload.
    pub fn into_instrument_json(self) -> finstack_quant_core::Result<InstrumentJson> {
        match self {
            Self::Typed(instrument) => {
                instrument.validate_for_pricing()?;
                Ok(*instrument)
            }
            Self::Envelope(json) => {
                finstack_quant_valuations::pricer::parse_instrument_from_json(&json)
            }
        }
    }
}

/// Extract an instrument argument from a typed instrument object or an
/// envelope `dict`. A `str` is refused: envelope text loads with
/// `json.loads`, or with the instrument class's `from_json`.
///
pub fn extract_instrument(obj: &Bound<'_, PyAny>) -> PyResult<InstrumentArg> {
    if obj.is_instance_of::<pyo3::types::PyDict>() {
        return crate::bindings::module_utils::py_to_json_string(obj.py(), obj, "instrument")
            .map(InstrumentArg::Envelope);
    }
    if let Some(typed) = extract_typed_instrument(obj)? {
        return Ok(InstrumentArg::Typed(Box::new(typed)));
    }
    Err(crate::errors::type_error(
        "expected a typed instrument instance or a canonical instrument envelope dict",
    ))
}

/// Build a validated runtime instrument from a typed wrapper or an envelope
/// dictionary. Envelope parsing uses pricing's size and depth limits.
pub(crate) fn extract_boxed_instrument(obj: &Bound<'_, PyAny>) -> PyResult<Box<dyn Instrument>> {
    extract_instrument(obj)?
        .into_parsed(None, None)
        .map(ParsedInstrument::into_boxed)
        .map_err(core_to_py)
}

/// Extract an optional collection of validated runtime instruments.
pub(crate) fn extract_boxed_instruments(
    objs: Option<Vec<Bound<'_, PyAny>>>,
) -> PyResult<Option<Vec<Box<dyn Instrument>>>> {
    objs.map(|objs| objs.iter().map(extract_boxed_instrument).collect())
        .transpose()
}

/// Canonical instrument-envelope JSON text from an envelope `dict` (as
/// returned by `instrument_envelope_from_spec`) or pre-serialized JSON `str`.
///
/// Only for the validators whose subject is the envelope document itself
/// (`validate_instrument_json` and its siblings). A `str` is passed through
/// unchanged so the Rust parser reports its own errors; a `dict` is serialized
/// with `json.dumps`.
///
/// # Errors
///
/// Raises `TypeError` for any other Python type and `ValueError` when a
/// `dict` is not JSON-serializable.
pub fn envelope_json_text(obj: &Bound<'_, PyAny>) -> PyResult<String> {
    if let Ok(text) = obj.extract::<String>() {
        return Ok(text);
    }
    if obj.is_instance_of::<pyo3::types::PyDict>() {
        return crate::bindings::module_utils::py_to_json_string(obj.py(), obj, "instrument");
    }
    Err(crate::errors::type_error(
        "expected a canonical instrument envelope as a dict or JSON string",
    ))
}

// Rate / spread — typed-or-float unit extraction

/// Extract a decimal rate from a `float | int | Rate | Bps`.
///
/// The one rate coercer of the bindings. A `Rate` wrapper contributes
/// `Rate::as_decimal()`; `Bps` is converted through `as_decimal()`. A bare
/// number is taken as an already-decimal rate (`0.05` for 5%). No percent/bp
/// coercion is applied to bare numbers — a caller holding basis points should
/// pass a `Bps`. Percent quotes should be converted with `Rate::from_percent`
/// before extraction.
///
/// # Arguments
///
/// * `obj` - A Python `float`/`int` in decimal form, a
///   `finstack_quant.core.types.Rate` or a `finstack_quant.core.types.Bps`.
/// * `what` - Parameter name used in the `TypeError` message.
///
/// # Errors
///
/// Returns `TypeError` when `obj` is neither numeric nor a `Rate`/`Bps`.
pub fn extract_rate_decimal(obj: &Bound<'_, PyAny>, what: &str) -> PyResult<f64> {
    if let Ok(rate) = obj.cast::<crate::bindings::core::types::PyRate>() {
        return Ok(rate.borrow().inner.as_decimal());
    }
    if let Ok(bps) = obj.cast::<crate::bindings::core::types::PyBps>() {
        return Ok(bps.borrow().inner.as_decimal());
    }
    obj.extract::<f64>().map_err(|_| {
        crate::errors::type_error(format!(
            "{what}: expected a decimal rate (float, e.g. 0.05 for 5%) or a Rate/Bps \
             instance, got {}",
            obj.get_type()
                .name()
                .map(|n| n.to_string())
                .unwrap_or_default()
        ))
    })
}

/// Extract a basis-point spread from a `float | int | Bps | Rate`.
///
/// The one basis-point coercer of the bindings. A `Bps` wrapper contributes
/// its integer basis points as `f64`; a bare number is taken as already in
/// basis points (`25.0` for 25 bp). A `Rate` reports its fractional basis
/// points through the Rust `as_bp_f64` accessor, so a caller holding a decimal
/// rate never has to rescale by hand.
///
/// # Arguments
///
/// * `obj` - A Python `float`/`int` in basis points, a
///   `finstack_quant.core.types.Bps` or a `finstack_quant.core.types.Rate`.
/// * `what` - Parameter name used in the `TypeError` message.
///
/// # Errors
///
/// Returns `TypeError` when `obj` is neither numeric nor a `Bps`/`Rate`.
pub fn extract_basis_points(obj: &Bound<'_, PyAny>, what: &str) -> PyResult<f64> {
    if let Ok(bps) = obj.cast::<crate::bindings::core::types::PyBps>() {
        return Ok(f64::from(bps.borrow().inner.as_bp()));
    }
    if let Ok(rate) = obj.cast::<crate::bindings::core::types::PyRate>() {
        return rate
            .borrow()
            .inner
            .as_bp()
            .map_err(crate::errors::core_to_py);
    }
    obj.extract::<f64>().map_err(|_| {
        crate::errors::type_error(format!(
            "{what}: expected a spread in basis points (float, e.g. 25.0) or a Bps/Rate \
             instance, got {}",
            obj.get_type()
                .name()
                .map(|n| n.to_string())
                .unwrap_or_default()
        ))
    })
}

/// Parse a canonical serde wire label into a Rust value.
///
/// # Arguments
///
/// * `label` - Exact wire name supplied by the Python caller.
/// * `what` - Argument name used in the validation message.
///
/// # Errors
///
/// Returns `ValueError` when `label` is not one of `T`'s serde labels.
pub(crate) fn parse_label<T: serde::de::DeserializeOwned>(label: &str, what: &str) -> PyResult<T> {
    finstack_quant_core::wire::serde_parse_with_context(&format!("invalid {what}"), label, label)
        .map_err(crate::errors::core_to_py)
}

/// Render `value` as its canonical serde wire label.
///
/// # Arguments
///
/// * `value` - Rust value whose canonical serde representation must be a string.
///
/// # Errors
///
/// Returns `RuntimeError` when `value` does not serialize to a string label.
pub(crate) fn label<T: serde::Serialize>(value: &T) -> PyResult<String> {
    finstack_quant_core::wire::serde_label(value).map_err(crate::errors::core_to_py)
}

/// Read the canonical serde tag of a Rust enum variant.
///
/// # Arguments
///
/// * `value` - The externally tagged enum value whose variant name is needed.
///
/// # Errors
///
/// Returns the mapped core error when the serialized value lacks a unique tag.
pub(crate) fn tag<T: serde::Serialize>(value: &T) -> PyResult<String> {
    finstack_quant_core::wire::serde_tag(value).map_err(crate::errors::core_to_py)
}

// Records — dict | list | DataFrame

/// Read structured Python records directly into their native Rust type.
///
/// Dict and sequence fields keep the canonical Serde shape. DataFrame rows
/// become records before decoding, and typed wrappers can appear within them.
///
/// # Errors
///
/// Returns `TypeError` for a string and `ValueError` when the records
/// cannot be converted to the expected wire type.
pub(crate) fn extract_records<T: serde::de::DeserializeOwned + Send>(
    py: Python<'_>,
    obj: &Bound<'_, PyAny>,
    label: &str,
) -> PyResult<T> {
    use crate::bindings::module_utils::py_to_serde;
    if obj.is_instance_of::<pyo3::types::PyString>() {
        return Err(crate::errors::type_error(format!(
            "{label} must be a list, a dict or a DataFrame, not a string; load JSON text with json.loads"
        )));
    }
    let records = crate::bindings::dataframe_utils::table_to_py_records(py, obj)?;
    py_to_serde(py, records.as_ref().unwrap_or(obj), label).map_err(|error| {
        if error.is_instance_of::<pyo3::exceptions::PyTypeError>(py) {
            crate::errors::value_error(format!("invalid {label}: {error}"))
        } else {
            error
        }
    })
}
