//! Shared JSON (de)serialization helpers for PyO3 bindings.
//!
//! Result and spec types round-trip through serde JSON in many
//! `#[pyclass]` wrappers. Centralizing the error mapping keeps binding code
//! to type conversion + a single Rust call.

use crate::errors::{display_to_py, serde_json_to_py};
use pyo3::prelude::*;
use pyo3::types::PyCFunction;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

static DATETIME_DATE_CLASS: pyo3::sync::PyOnceLock<Py<PyAny>> = pyo3::sync::PyOnceLock::new();
static JSON_MODULE: pyo3::sync::PyOnceLock<Py<PyAny>> = pyo3::sync::PyOnceLock::new();

fn datetime_date_class<'py>(py: Python<'py>) -> PyResult<&'py Bound<'py, PyAny>> {
    DATETIME_DATE_CLASS
        .get_or_try_init(py, || Ok(py.import("datetime")?.getattr("date")?.unbind()))
        .map(|cls| cls.bind(py))
}

fn json_module<'py>(py: Python<'py>) -> PyResult<&'py Bound<'py, PyAny>> {
    JSON_MODULE
        .get_or_try_init(py, || Ok(py.import("json")?.into_any().unbind()))
        .map(|m| m.bind(py))
}

/// Deserialize a JSON string while releasing the GIL, prefixing a parse
/// failure with `context` (`"{context}: {serde error}"`).
pub(crate) fn deserialize_json_with_context<T: DeserializeOwned + Send>(
    json: &str,
    context: &str,
) -> PyResult<T> {
    Python::attach(|py| py.detach(|| serde_json::from_str(json)))
        .map_err(|err| serde_json_to_py(err, context))
}

/// Serialize a Rust type to compact JSON while releasing the GIL, prefixing a
/// failure with `context` (`"{context}: {serde error}"`).
pub(crate) fn serialize_json_with_context<T: Serialize + Sync>(
    value: &T,
    context: &str,
) -> PyResult<String> {
    Python::attach(|py| py.detach(|| serde_json::to_string(value)))
        .map_err(|err| serde_json_to_py(err, context))
}

/// Convert any `Serialize` value into a Python object via its canonical JSON
/// shape.
///
/// This is the shared escape hatch behind `to_dict()`-style accessors and
/// typed getters that surface nested serde structures (for example
/// [`finstack_quant_core::config::ResultsMeta`]) without hand-writing a
/// `PyDict` per field.
///
/// # Arguments
///
/// * `value` - Any serde-serializable value.
///
/// # Errors
///
/// Returns a `ValueError` if the value cannot be serialized, or propagates a
/// failure from Python's `json.loads`.
pub(crate) fn serde_to_py<'py, T>(py: Python<'py>, value: &T) -> PyResult<Bound<'py, PyAny>>
where
    T: Serialize + Sync,
{
    let json = py
        .detach(|| serde_json::to_string(value))
        .map_err(display_to_py)?;
    json_module(py)?.call_method1("loads", (json,))
}

/// Serialize an optional serde value as `dict | None` (or its wire JSON form).
pub(crate) fn opt_serde_to_py<'py, T: Serialize + Sync>(
    py: Python<'py>,
    value: Option<&T>,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    value.map(|v| serde_to_py(py, v)).transpose()
}

// Encode one object `json.dumps` cannot serialize; the `default` hook.
//
// Typed wrappers serialize through their canonical form, standalone or
// nested inside lists and dicts:
//
// - `Tenor`, `DayCount`, `SifmaSettlementClass`, the schedule enums
//   (`BusinessDayConvention`, `StubKind`, `RollRule`,
//   `OvernightIndexConstraintApplication`, `FeeAccrualBasis`), feature op
//   enums (`TimeSeriesOp`, `CrossSectionalOp`, `PairwiseOp`), and the
//   statements/analytics/margin/portfolio/scenarios `label_enum!` wrappers give
//   their serde wire form (`{"count": 6, "unit": "months"}`, `"act_360"`,
//   `"short_front"`), the form those fields take; none carries `to_json`.
// - Wrappers with `to_dict` use it; the others use the `to_json` every
//   result and spec wrapper (and `Money`, `Currency`, `CashFlowAccrual`,
//   `FloatingLegCompounding`) exposes.
// - A `decimal.Decimal` gives its `str`, the wire form of every exact
//   decimal field (`"0.04"`, `"200"`).
// - A `datetime.date` gives its ISO-8601 string, the wire form of every
//   date field (a `datetime.datetime` gives a timestamp string, which date
//   fields reject).
// - NumPy arrays and scalars serialize through `tolist`.
//
// `Bps` raises `TypeError`: a mapping does not say whether its field takes a
// decimal rate or basis points, so either number could be wrong by 10,000.
//
// Anything else raises the standard `TypeError: Object of type ... is not
// JSON serializable`.
#[pyfunction]
pub(crate) fn json_default<'py>(
    py: Python<'py>,
    obj: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    use crate::bindings::cashflows::builder::specs::{
        PyFeeAccrualBasis, PyOvernightIndexConstraintApplication, PyPrincipalExchange, PyRollRule,
    };
    use crate::bindings::core::cashflow::PyCFKind;
    use crate::bindings::core::dates::calendar::PyBusinessDayConvention;
    use crate::bindings::core::dates::daycount::PyDayCount;
    use crate::bindings::core::dates::periods::PyPeriodKind;
    use crate::bindings::core::dates::schedule::{PyGridMode, PyStubKind};
    use crate::bindings::core::dates::sifma::PySifmaSettlementClass;
    use crate::bindings::core::dates::tenor::{PyTenor, PyTenorUnit};
    use crate::bindings::core::market_data::fx::PyFxConversionPolicy;
    use crate::bindings::core::money::is_python_decimal;
    use crate::bindings::core::table::{PyArrowTable, PyLabeledSeries};
    use crate::bindings::dataframe_utils::{
        is_pandas_dataframe, is_pandas_series, is_polars_dataframe, is_polars_series,
        table_to_py_records,
    };
    use crate::bindings::features::ops::{PyCrossSectionalOp, PyPairwiseOp, PyTimeSeriesOp};
    use crate::bindings::margin::types::{
        PyCollateralAssetClass, PyImMethodology, PyMarginCallType, PyMarginTenor,
    };
    use crate::bindings::portfolio::optimization::{
        PyInequality, PyMissingMetricPolicy, PyTradeDirection, PyTradeType, PyWeightingScheme,
    };
    use crate::bindings::scenarios::operation_spec::{
        PyCurveKind, PyTenorMatchMode, PyTimeRollMode,
    };
    use crate::bindings::statements::types::{PyForecastMethod, PyNodeType};
    use crate::bindings::statements_analytics::corkscrew::PyAccountType;
    use crate::bindings::statements_analytics::ecl::PyStage;
    use crate::bindings::statements_analytics::templates_real_estate::{
        PyLeaseGrowthConvention, PyManagementFeeBase,
    };

    /// Return the serde wire form of the first matching frozen wrapper.
    macro_rules! wire_of_wrapper {
        ($($wrapper:ty),+ $(,)?) => {
            $(
                if let Ok(value) = obj.cast::<$wrapper>() {
                    return serde_to_py(py, &value.get().inner);
                }
            )+
        };
    }
    wire_of_wrapper!(
        PyCFKind,
        PyTenor,
        PyTenorUnit,
        PyDayCount,
        PyBusinessDayConvention,
        PyPeriodKind,
        PyStubKind,
        PyGridMode,
        PySifmaSettlementClass,
        PyFxConversionPolicy,
        PyRollRule,
        PyPrincipalExchange,
        PyOvernightIndexConstraintApplication,
        PyFeeAccrualBasis,
        PyTimeSeriesOp,
        PyCrossSectionalOp,
        PyPairwiseOp,
        PyImMethodology,
        PyMarginTenor,
        PyMarginCallType,
        PyCollateralAssetClass,
        PyWeightingScheme,
        PyMissingMetricPolicy,
        PyInequality,
        PyTradeDirection,
        PyTradeType,
        PyCurveKind,
        PyTenorMatchMode,
        PyTimeRollMode,
        PyNodeType,
        PyForecastMethod,
        PyStage,
        PyAccountType,
        PyLeaseGrowthConvention,
        PyManagementFeeBase,
    );
    if is_python_decimal(obj)? {
        return Ok(obj.str()?.into_any());
    }
    if obj.is_instance_of::<crate::bindings::core::types::PyBps>() {
        return Err(crate::errors::type_error(
            "Bps is ambiguous in a dict or JSON input: pass the decimal rate, such as \
             \"0.06\", or for a basis-point field the number of basis points, such as \"600\"",
        ));
    }
    if is_polars_series(obj)? {
        return obj.call_method0("to_list");
    }
    if is_pandas_series(obj)? {
        return obj.call_method0("tolist");
    }
    if obj.is_instance_of::<PyLabeledSeries>() {
        return obj.call_method0("to_dict");
    }
    // Result wrappers that offer a table export still use their wire form.
    if (!obj.hasattr("to_arrow")?
        || obj.is_instance_of::<PyArrowTable>()
        || is_polars_dataframe(obj)?
        || is_pandas_dataframe(obj)?)
        && let Some(records) = table_to_py_records(py, obj)?
    {
        return Ok(records);
    }
    if obj.get_type().name()? == "datetime64" {
        let iso = crate::bindings::date_utils::py_to_date(obj)?.to_string();
        return Ok(iso.into_pyobject(py)?.into_any());
    }
    if obj.hasattr("to_dict")? {
        return obj.call_method0("to_dict");
    }
    let json_mod = json_module(py)?;
    if obj.hasattr("to_json")? {
        return json_mod.call_method1("loads", (obj.call_method0("to_json")?,));
    }
    if obj.is_instance(datetime_date_class(py)?)? {
        return obj.call_method0("isoformat");
    }
    crate::bindings::dataframe_utils::reject_active_mask(obj, "serialized input")?;
    if obj.hasattr("tolist")? {
        return obj.call_method0("tolist");
    }
    json_mod
        .getattr("JSONEncoder")?
        .call0()?
        .call_method1("default", (obj,))
}

pub(crate) fn encode_python_json(py: Python<'_>, obj: &Bound<'_, PyAny>) -> PyResult<String> {
    encode_with_default(py, obj, wrap_pyfunction!(json_default, py)?)
}

fn encode_with_default(
    py: Python<'_>,
    obj: &Bound<'_, PyAny>,
    default: Bound<'_, PyCFunction>,
) -> PyResult<String> {
    let kwargs = pyo3::types::PyDict::new(py);
    kwargs.set_item("default", default)?;
    kwargs.set_item("allow_nan", false)?;
    json_module(py)?
        .call_method("dumps", (obj,), Some(&kwargs))?
        .extract()
}

fn non_finite_input_error(error: &PyErr, label: &str) -> Option<PyErr> {
    error.to_string().contains("Out of range float").then(|| {
        crate::errors::value_error(format!(
            "invalid {label}: non-finite float ({error}); float fields must be finite"
        ))
    })
}

/// Convert a Python object (e.g. dict or string) to a `serde_json::Value`.
///
/// A Python `str` is a **string value** (`serde_json::Value::String`), never
/// JSON text. That is what externally-tagged serde enums expect for unit
/// variants, e.g. a bare `"parallel"` for a unit-variant method.
pub(crate) fn py_to_json_value<'py>(
    py: Python<'py>,
    obj: &Bound<'py, PyAny>,
    label: &str,
) -> PyResult<Value> {
    if let Ok(text) = obj.extract::<String>() {
        return Ok(Value::String(text));
    }

    let json = encode_python_json(py, obj).map_err(|error| {
        non_finite_input_error(&error, label)
            .unwrap_or_else(|| crate::errors::value_error(format!("invalid {label}: {error}")))
    })?;
    serde_json::from_str(&json)
        .map_err(|e| crate::errors::value_error(format!("invalid {label} JSON: {e}")))
}

/// Serialize a Python object to JSON via `json.dumps`, then deserialize into `T`.
///
/// Releases the GIL for the serde step. Prefer this over re-declaring a local
/// copy per binding module: the conversion and its error shape are the same
/// everywhere, and duplicates drift. JSON carries only finite floats, so a
/// ``nan`` or ``inf`` anywhere in `obj` raises ``ValueError`` "invalid
/// {label}: ... non-finite float" before Rust sees it.
pub(crate) fn py_to_serde<'py, T: DeserializeOwned + Send>(
    py: Python<'py>,
    obj: &Bound<'py, PyAny>,
    label: &str,
) -> PyResult<T> {
    py_to_serde_with_default(py, obj, label, wrap_pyfunction!(json_default, py)?)
}

/// Apply a domain's JSON default hook during the encoder's own recursive traversal.
pub(crate) fn py_to_serde_with_default<T: DeserializeOwned + Send>(
    py: Python<'_>,
    obj: &Bound<'_, PyAny>,
    label: &str,
    default: Bound<'_, PyCFunction>,
) -> PyResult<T> {
    let json_str = encode_with_default(py, obj, default)
        .map_err(|error| non_finite_input_error(&error, label).unwrap_or(error))?;
    py.detach(move || serde_json::from_str(&json_str))
        .map_err(|e| serde_json_to_py(e, &format!("invalid {label}")))
}

/// Extract a Rust value from its native Python wrapper or its serde form.
///
/// # Arguments
///
/// * `value` - A wrapper of type `P` or a Python value in `T`'s wire format.
/// * `label` - Input field name used in conversion errors.
/// * `inner` - Copies or clones the native value without serializing it.
pub(crate) fn extract_typed_or_serde<P, T>(
    value: &Bound<'_, PyAny>,
    label: &str,
    inner: impl FnOnce(&P) -> T,
) -> PyResult<T>
where
    P: pyo3::PyClass,
    T: DeserializeOwned + Send,
{
    match value.cast::<P>() {
        Ok(typed) => {
            let value = typed.try_borrow()?;
            Ok(inner(&value))
        }
        Err(_) => py_to_serde(value.py(), value, label),
    }
}

/// Read the keyword-only fields of a data-class constructor into its serde
/// struct.
///
/// The constructor takes ``**fields``; the mapping (an empty one when no
/// keyword was given) goes through [`py_to_serde`], so every field takes its
/// wire form or a typed wrapper the [`json_default`] hook encodes, the Rust
/// struct supplies the defaults, and its `deny_unknown_fields` rejects an
/// unknown keyword (`ValueError` "invalid {label}: …").
pub(crate) fn fields_from_py<T: DeserializeOwned + Send>(
    py: Python<'_>,
    fields: Option<&Bound<'_, pyo3::types::PyDict>>,
    label: &str,
) -> PyResult<T> {
    match fields {
        Some(fields) => py_to_serde(py, fields.as_any(), label),
        None => py_to_serde(py, pyo3::types::PyDict::new(py).as_any(), label),
    }
}

/// [`py_to_serde`] for an optional argument: an omitted argument or `None`
/// yields `None`.
pub(crate) fn opt_py_to_serde<T: DeserializeOwned + Send>(
    py: Python<'_>,
    obj: Option<&Bound<'_, PyAny>>,
    label: &str,
) -> PyResult<Option<T>> {
    match obj {
        Some(value) if !value.is_none() => py_to_serde(py, value, label).map(Some),
        _ => Ok(None),
    }
}
