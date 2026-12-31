//! Shared Python → Rust value coercions for the valuations bindings.
//!
//! Every typed instrument, leg spec and builder in this domain accepts the
//! same loose input forms, so the rules live here rather than being restated
//! per class:
//!
//! - rates: `float | int | Rate | Bps` (decimal, `0.05` = 5%), through the
//!   crate-wide `extract::extract_rate_decimal`
//! - money: a `finstack_quant.core.money.Money`, the one form every money input takes
//! - enums: canonical wire labels parsed by the shared binding extractors
//! - attributes: `Attributes | dict | None`, a `dict` being the serde form of
//!   `Attributes` (`{"tags": [...], "meta": {...}}`, as `to_dict()` returns it)

use pyo3::prelude::*;
use pyo3::types::PyDict;

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::types::PyAttributes;
use crate::bindings::date_utils::opt_date_to_py;
use crate::bindings::extract::extract_rate_decimal;
use crate::bindings::json_bridge::extract_typed_or_serde;
use crate::errors::{core_to_py, value_error};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::json_loader::{InstrumentEnvelope, InstrumentJson};

/// Coerce `Attributes | dict | None` to a Rust attribute bag.
///
/// A `dict` is deserialized as the serde form of
/// [`finstack_quant_core::types::Attributes`]: optional `"tags"` (list of
/// strings) and `"meta"` (string-to-string mapping), exactly what `to_dict()`
/// returns. Any other key or a non-string value is rejected, never coerced.
///
/// # Arguments
///
/// * `obj` - `finstack_quant.core.types.Attributes`, the serde `dict` form, or
///   `None` (an empty bag).
///
/// # Errors
///
/// `TypeError` for any other Python type; `ValueError` when the `dict` does not
/// match the `Attributes` serde shape (unknown key, non-string tag or value).
pub(crate) fn attributes_from_py(
    obj: &Bound<'_, PyAny>,
) -> PyResult<finstack_quant_core::types::Attributes> {
    if obj.is_none() {
        return Ok(finstack_quant_core::types::Attributes::new());
    }
    if let Ok(attrs) = obj.cast::<PyAttributes>() {
        return Ok(attrs.borrow().inner.clone());
    }
    if obj.cast::<PyDict>().is_err() {
        return Err(crate::errors::type_error(format!(
            "attributes: expected finstack_quant.core.types.Attributes or a dict with \"tags\" / \"meta\", got {}",
            obj.get_type().name()?
        )));
    }
    crate::bindings::json_bridge::py_to_serde(obj.py(), obj, "attributes")
}

/// Coerce a `(date, Money)` pair (an upfront payment quote) to Rust.
///
/// # Arguments
///
/// * `obj` - A two-element tuple `(payment_date, amount)` where the date is
///   any value accepted by `py_to_date` and the amount is a `Money`.
/// * `what` - Parameter name used in error messages.
pub(crate) fn dated_money_from_py(
    obj: &Bound<'_, PyAny>,
    what: &str,
) -> PyResult<(
    finstack_quant_core::dates::Date,
    finstack_quant_core::money::Money,
)> {
    let type_name = obj.get_type().name()?.to_string();
    let (date_obj, money_obj): (Bound<'_, PyAny>, Bound<'_, PyAny>) =
        obj.extract().map_err(|_| {
            crate::errors::type_error(format!(
                "{what}: expected a (date, Money) pair, got {type_name}"
            ))
        })?;
    let date = crate::bindings::date_utils::py_to_date(&date_obj)?;
    let money = money_obj
        .cast::<PyMoney>()
        .map(|m| m.borrow().inner)
        .map_err(|_| {
            crate::errors::type_error(format!(
                "{what}: expected finstack_quant.core.money.Money, got {}",
                money_obj
                    .get_type()
                    .name()
                    .map(|n| n.to_string())
                    .unwrap_or_default()
            ))
        })?;
    Ok((date, money))
}

/// Consume a wrapped builder, returning ValueError when build already consumed it.
///
/// # Arguments
///
/// * `inner` - Stored builder removed on success; an empty wrapper remains consumed.
pub(crate) fn take_builder<B>(inner: &mut Option<B>) -> PyResult<B> {
    inner
        .take()
        .ok_or_else(|| value_error("builder already consumed by build()"))
}

/// Coerce `Sequence[P | dict]` to a list of Rust rows.
///
/// The iterable is walked item by
/// item, a typed `P` handing over its Rust row through `inner` and any other
/// item going through the serde round trip of
/// [`py_to_serde`](crate::bindings::json_bridge::py_to_serde). Typed rows and
/// dicts may be mixed.
///
/// # Arguments
///
/// * `py` - GIL token used for the serde round trip.
/// * `value` - The Python argument.
/// * `label` - Parameter name used in error messages.
/// * `inner` - Extracts the Rust row from a typed `P` wrapper.
///
/// # Errors
///
/// `ValueError` when `value` is a string, a mapping (it would iterate its
/// keys) or not iterable, or an item does not match the row shape.
pub(crate) fn typed_list_from_py<P, T>(
    py: Python<'_>,
    value: &Bound<'_, PyAny>,
    label: &str,
    inner: impl Fn(&P) -> T,
) -> PyResult<Vec<T>>
where
    P: pyo3::PyClass,
    T: serde::de::DeserializeOwned + Send,
{
    let not_a_sequence = || {
        let class = P::type_object(py)
            .name()
            .map_or_else(|_| "typed".to_string(), |name| name.to_string());
        let got = value
            .get_type()
            .name()
            .map_or_else(|_| "object".to_string(), |name| name.to_string());
        value_error(format!(
            "{label}: expected a sequence of {class} objects or dicts, got {got}"
        ))
    };
    if value.is_instance_of::<pyo3::types::PyString>()
        || value.is_instance_of::<pyo3::types::PyDict>()
    {
        return Err(not_a_sequence());
    }
    let items = value.try_iter().map_err(|_| not_a_sequence())?;
    items
        .map(|item| extract_typed_or_serde(&item?, label, &inner))
        .collect()
}

/// Parse a canonical typed-instrument envelope through the shared Rust path.
pub(crate) fn parse_typed_instrument_json<T>(json: &str) -> PyResult<T>
where
    T: TryFrom<InstrumentJson, Error = finstack_quant_core::Error> + Send,
{
    Python::attach(|py| {
        py.detach(|| finstack_quant_valuations::pricer::parse_typed_instrument_json(json))
    })
    .map_err(core_to_py)
}

/// Serialize a typed instrument as the canonical v1 persistence envelope.
pub(crate) fn serialize_typed_instrument_json(
    instrument: InstrumentJson,
    what: &str,
) -> PyResult<String> {
    crate::bindings::json_bridge::serialize_json_with_context(
        &InstrumentEnvelope::new(instrument),
        &format!("failed to serialize {what} instrument envelope"),
    )
}

/// Coerce `float | int | Rate | Bps` to a core `Rate` (decimal units).
pub(crate) fn rate_from_py(
    obj: &Bound<'_, PyAny>,
    what: &str,
) -> PyResult<finstack_quant_core::types::Rate> {
    extract_rate_decimal(obj, what).and_then(|value| {
        finstack_quant_core::types::Rate::from_decimal(value).map_err(crate::errors::core_to_py)
    })
}

/// Extract an authored rate spec, or build a fixed spec from a decimal rate.
///
/// # Arguments
///
/// * `value` - A canonical tagged fixed or floating rate dictionary, a
///   decimal annual rate, `Rate`, or `Bps`.
pub(crate) fn extract_rate_spec(
    value: &Bound<'_, PyAny>,
) -> PyResult<finstack_quant_cashflows::builder::RateSpec> {
    use crate::bindings::cashflows::builder::specs::PyFloatingRateSpec;
    use finstack_quant_cashflows::builder::RateSpec;
    if let Ok(floating) = value.cast::<PyFloatingRateSpec>() {
        Ok(RateSpec::Floating(floating.get().inner.clone()))
    } else if value.is_instance_of::<PyDict>() {
        crate::bindings::json_bridge::py_to_serde(value.py(), value, "rate")
    } else if value.is_instance_of::<pyo3::types::PyString>() {
        Err(crate::errors::type_error(
            "rate: expected a decimal rate, Rate, Bps, FloatingRateSpec or tagged dictionary, got str",
        ))
    } else {
        crate::bindings::extract::decimal_rate_from_any(value).map(|rate| RateSpec::Fixed { rate })
    }
}

/// A loan coupon as Python reads it: the decimal of a fixed rate, or the typed
/// `FloatingRateSpec` of a floating one; [`extract_rate_spec`] takes either back.
pub(crate) fn rate_spec_to_py<'py>(
    py: Python<'py>,
    rate: &finstack_quant_cashflows::builder::RateSpec,
) -> PyResult<Bound<'py, PyAny>> {
    use crate::bindings::cashflows::builder::specs::PyFloatingRateSpec;
    use finstack_quant_cashflows::builder::RateSpec;
    match rate {
        RateSpec::Fixed { rate } => crate::bindings::core::money::decimal_to_py(py, *rate),
        RateSpec::Floating(spec) => Ok(Bound::new(
            py,
            PyFloatingRateSpec {
                inner: spec.clone(),
            },
        )?
        .into_any()),
    }
}

/// `Instrument::expiry` as `datetime.date | None`.
pub(crate) fn instrument_expiry<'py>(
    py: Python<'py>,
    instrument: &dyn Instrument,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    opt_date_to_py(py, instrument.expiry())
}

/// Combined error returned from a `py.detach` closure that carries both core
/// errors and pre-existing Python conversion errors.
pub(crate) enum DetachError {
    Core(finstack_quant_core::Error),
    Py(PyErr),
}

impl From<finstack_quant_core::Error> for DetachError {
    fn from(err: finstack_quant_core::Error) -> Self {
        Self::Core(err)
    }
}

impl DetachError {
    pub(crate) fn into_py(self) -> PyErr {
        match self {
            Self::Core(err) => core_to_py(err),
            Self::Py(err) => err,
        }
    }
}
