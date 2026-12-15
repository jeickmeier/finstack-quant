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

use pyo3::prelude::*;
use pyo3::types::{PyDict, PyInt};
use rust_decimal::Decimal;

use crate::bindings::core::money::{
    PyMoney, decimal_to_py, is_python_decimal, try_extract_exact_decimal,
};
use crate::bindings::core::types::{PyBps, PyRate};
use crate::bindings::dataframe_utils::{extract_real_f64, is_bool_scalar};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::valuations::instruments::extract_typed_instrument;
use crate::errors::{core_to_py, type_error, value_error};
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::pricer::{InstrumentEnvelopeInput, ParsedInstrument};

/// Reject deferred callback results before converting or discarding them.
///
/// # Arguments
///
/// * `result` - Returned Python object. An ordinary function may still return a
///   generator or awaitable. Close native coroutines without running their bodies.
/// * `name` - Public callback parameter named in the resulting type error.
pub(crate) fn require_synchronous(result: &Bound<'_, PyAny>, name: &str) -> PyResult<()> {
    if result.is_none() {
        return Ok(());
    }
    let inspect = result.py().import("inspect")?;
    if inspect
        .call_method1("isawaitable", (result,))?
        .is_truthy()?
        || inspect
            .call_method1("isgenerator", (result,))?
            .is_truthy()?
        || inspect.call_method1("isasyncgen", (result,))?.is_truthy()?
    {
        // Releasing an unstarted native coroutine otherwise emits an unawaited
        // coroutine warning. Never poll it or execute the async callback body.
        if inspect
            .call_method1("iscoroutine", (result,))?
            .is_truthy()?
        {
            result.call_method0("close")?;
        }
        return Err(type_error(format!(
            "{name} must be synchronous, received an awaitable, generator or async generator"
        )));
    }
    Ok(())
}

// Instrument — typed-or-JSON extraction

/// An instrument argument: a typed instance's native payload, or a parsed
/// envelope mapping.
///
/// The typed arm skips the JSON round trip; the envelope arm parses through
/// the Rust envelope loader. Both prepare instruments identically: overrides
/// merge before validation, and validation runs once.
pub enum InstrumentArg {
    /// Clone of a typed instance's inner Rust instrument, not yet validated.
    Typed(Box<InstrumentJson>),
    /// Decoded `finstack_quant.instrument/1` envelope mapping.
    Envelope(serde_json::Value),
}

impl InstrumentArg {
    /// Merge optional metric pricing overrides, validate, and box the
    /// instrument for pricing dispatch.
    ///
    /// # Arguments
    ///
    /// * `metric_pricing_overrides` - Optional decoded `MetricPricingOverrides`
    ///   JSON patch merged before validation; `None` keeps stored controls.
    /// * `instrument_pricing_overrides` - Optional patch for instrument-owned
    ///   quotes and models, applied to the owned pricing copy.
    pub fn into_parsed(
        self,
        metric_pricing_overrides: Option<&serde_json::Map<String, serde_json::Value>>,
        instrument_pricing_overrides: Option<&serde_json::Value>,
    ) -> finstack_quant_core::Result<ParsedInstrument> {
        match self {
            Self::Typed(instrument) => ParsedInstrument::from_instrument_json(
                *instrument,
                metric_pricing_overrides,
                instrument_pricing_overrides,
            ),
            Self::Envelope(document) => InstrumentEnvelopeInput::Mapping(document)
                .into_parsed(metric_pricing_overrides, instrument_pricing_overrides),
        }
    }

    /// Validate the instrument and return its tagged payload.
    pub fn into_instrument_json(self) -> finstack_quant_core::Result<InstrumentJson> {
        match self {
            Self::Typed(instrument) => {
                instrument.validate_for_pricing()?;
                Ok(*instrument)
            }
            Self::Envelope(document) => {
                InstrumentEnvelopeInput::Mapping(document).into_instrument()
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
        return crate::bindings::json_bridge::py_to_json_value(obj.py(), obj, "instrument")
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
    extract_real_f64(obj, what).map_err(|err| {
        if !err.is_instance_of::<pyo3::exceptions::PyTypeError>(obj.py()) {
            return err;
        }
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
    extract_real_f64(obj, what).map_err(|err| {
        if !err.is_instance_of::<pyo3::exceptions::PyTypeError>(obj.py()) {
            return err;
        }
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
    use crate::bindings::json_bridge::py_to_serde;
    if obj.is_instance_of::<pyo3::types::PyString>() {
        return Err(crate::errors::type_error(format!(
            "{label} must be a list, a dict or a DataFrame, not a string; load JSON text with json.loads"
        )));
    }
    py_to_serde(py, obj, label).map_err(|error| {
        if error.is_instance_of::<pyo3::exceptions::PyTypeError>(py) {
            crate::errors::value_error(format!("invalid {label}: {error}"))
        } else {
            error
        }
    })
}

/// Extract a typed PyO3 wrapper or fall back to [`extract_records`].
///
/// Rejects raw JSON strings with `TypeError` just like [`extract_records`].
pub(crate) fn extract_typed_or_records<P, T>(
    py: Python<'_>,
    value: &Bound<'_, PyAny>,
    label: &str,
    inner: impl FnOnce(&P) -> T,
) -> PyResult<T>
where
    P: pyo3::PyClass,
    T: serde::de::DeserializeOwned + Send,
{
    match value.cast::<P>() {
        Ok(typed) => {
            let borrowed = typed.try_borrow()?;
            Ok(inner(&borrowed))
        }
        Err(_) => extract_records(py, value, label),
    }
}

// Exact Decimal, scalar, and dated-money coercions

/// Python sequence of `(date-like, Money)` pairs.
pub(crate) type DateMoneyRows<'py> = Vec<(Bound<'py, PyAny>, PyMoney)>;

/// Extract an `f64` observation from a `float`, `int` or `decimal.Decimal`
/// (rejecting `bool`).
///
/// A `Decimal` converts to `f64` with ``Decimal.__float__`` and is rejected
/// when non-finite.
pub(crate) fn extract_f64(value: &Bound<'_, PyAny>, field: &str) -> PyResult<f64> {
    if is_bool_scalar(value) {
        return Err(type_error(format!(
            "{field} must be float, int, or decimal.Decimal, not bool"
        )));
    }
    if is_python_decimal(value)? {
        let parsed = value.call_method0("__float__")?.extract::<f64>()?;
        if !parsed.is_finite() {
            return Err(core_to_py(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::NonFiniteValue {
                    kind: finstack_quant_core::NonFiniteKind::classify(parsed),
                },
            )));
        }
        return Ok(parsed);
    }
    extract_real_f64(value, field).map_err(|err| {
        if err.is_instance_of::<pyo3::exceptions::PyTypeError>(value.py()) {
            type_error(format!("{field} must be float, int, or decimal.Decimal"))
        } else {
            err
        }
    })
}

/// Extract a non-negative rounding scale (`int` in `0..=28`, rejecting `bool`).
pub(crate) fn extract_scale(scale: &Bound<'_, PyAny>, label: &str) -> PyResult<u32> {
    if is_bool_scalar(scale) {
        return Err(type_error(format!("{label} must be an integer, not bool")));
    }
    if !scale.is_instance_of::<PyInt>() {
        return Err(type_error(format!("{label} must be an int")));
    }
    let requested: i64 = scale.extract()?;
    u32::try_from(requested)
        .map_err(|_| value_error(format!("{label} must be in 0..=28, got {requested}")))
}

/// Extract a `rust_decimal::Decimal` from `decimal.Decimal`, `float`, `int`,
/// or a numeric `str` (e.g. ``"0.05"``), rejecting `bool`.
///
/// Exact input types keep their full precision. Non-representable exact
/// amounts are rejected instead of converted to binary64.
pub(crate) fn decimal_from_any(obj: &Bound<'_, PyAny>) -> PyResult<Decimal> {
    if let Some(value) = try_extract_exact_decimal(obj)? {
        return Ok(value);
    }
    let value = extract_real_f64(obj, "value")?;
    finstack_quant_core::decimal::f64_to_decimal(value).map_err(|e| {
        value_error(format!(
            "value {value} is not representable as Decimal: {e}"
        ))
    })
}

/// Normalize a contractual decimal rate in its declared units.
pub(crate) fn decimal_rate_from_any(obj: &Bound<'_, PyAny>) -> PyResult<Decimal> {
    if let Ok(rate) = obj.cast::<PyRate>() {
        return finstack_quant_core::decimal::f64_to_decimal(rate.borrow().inner.as_decimal())
            .map_err(core_to_py);
    }
    if let Ok(bps) = obj.cast::<PyBps>() {
        return Ok(Decimal::new(i64::from(bps.borrow().inner.as_bp()), 4));
    }
    decimal_from_any(obj)
}

/// Normalize a contractual quote expressed in basis points.
pub(crate) fn decimal_bps_from_any(obj: &Bound<'_, PyAny>) -> PyResult<Decimal> {
    if let Ok(bps) = obj.cast::<PyBps>() {
        return Ok(Decimal::from(bps.borrow().inner.as_bp()));
    }
    if let Ok(rate) = obj.cast::<PyRate>() {
        return rate.borrow().inner.as_bp_decimal().map_err(core_to_py);
    }
    decimal_from_any(obj)
}

type DecimalConverter = fn(&Bound<'_, PyAny>) -> PyResult<Decimal>;

/// Read keyword arguments after normalizing the declared decimal fields.
pub(crate) fn fields_with_decimal_from_py<T: serde::de::DeserializeOwned + Send>(
    py: Python<'_>,
    fields: Option<&Bound<'_, PyDict>>,
    label: &str,
    conversions: &[(&str, DecimalConverter)],
) -> PyResult<T> {
    let normalized = normalize_decimal_fields(py, fields, conversions)?;
    crate::bindings::json_bridge::py_to_serde(py, normalized.as_any(), label)
}

/// Normalize unit-sensitive decimal fields without changing the caller's mapping.
pub(crate) fn normalize_decimal_fields<'py>(
    py: Python<'py>,
    fields: Option<&Bound<'py, PyDict>>,
    conversions: &[(&str, DecimalConverter)],
) -> PyResult<Bound<'py, PyDict>> {
    let normalized = match fields {
        Some(fields) => fields.copy()?,
        None => PyDict::new(py),
    };
    for &(field, convert) in conversions {
        if let Some(value) = normalized.get_item(field)?
            && !value.is_none()
        {
            normalized.set_item(field, convert(&value)?.to_string())?;
        }
    }
    Ok(normalized)
}

/// Extract a list of `(date, Decimal)` pairs.
pub(crate) fn date_decimal_pairs(
    items: Vec<(Bound<'_, PyAny>, Bound<'_, PyAny>)>,
) -> PyResult<Vec<(Date, Decimal)>> {
    items
        .iter()
        .map(|(d, v)| Ok((py_to_date(d)?, decimal_from_any(v)?)))
        .collect()
}

/// Convert Python ``[(date, Money), ...]`` into Rust dated flows.
pub(crate) fn extract_dated_flows(
    flows: Vec<(Bound<'_, PyAny>, PyMoney)>,
) -> PyResult<Vec<(Date, Money)>> {
    flows
        .iter()
        .map(|(d, m)| Ok((py_to_date(d)?, m.inner)))
        .collect()
}

/// Convert Rust `(Date, Money)` pairs into Python `(datetime.date, Money)` pairs.
pub(crate) fn date_money_to_py<'py>(
    py: Python<'py>,
    items: &[(Date, Money)],
) -> PyResult<DateMoneyRows<'py>> {
    items
        .iter()
        .map(|&(d, m)| Ok((date_to_py(py, d)?, PyMoney::from_inner(m))))
        .collect()
}

/// Convert an optional `Decimal` into `decimal.Decimal | None`.
pub(crate) fn decimal_opt_to_py<'py>(
    py: Python<'py>,
    value: Option<Decimal>,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    value.map(|v| decimal_to_py(py, v)).transpose()
}
