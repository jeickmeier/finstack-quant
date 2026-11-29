//! Shared utilities for registering Python submodules.
//!
//! The compiled extension is installed as `finstack_quant.finstack_quant`, but
//! its submodules are part of the public `finstack_quant` tree: every compiled
//! module is named by its public import path (`finstack_quant.models.credit.lgd`),
//! never by its location inside the extension.
//!
//! [`new_submodule`] creates a module with that name. The name is derived from
//! the parent's `__package__` (the root sets it to [`ROOT_PACKAGE`]) and set at
//! creation, so `__name__`, `__package__` and the `__module__` of every function
//! added afterwards are all the public path from the start.
//!
//! [`attach_submodule`] gives each compiled module a package spec and
//! registers it in `sys.modules` under its public import path.

use pyo3::prelude::*;
use serde_json::Value;

/// Canonical qualified name of the public Python package root.
pub(crate) const ROOT_PACKAGE: &str = "finstack_quant";

/// Create the compiled submodule `name` of `parent`, named by its public
/// import path.
///
/// The path is `parent.__package__` followed by `.name`; both `__name__` and
/// `__package__` of the new module are set to it, so its own submodules and
/// the functions added to it inherit the public path.
///
/// # Arguments
///
/// * `parent` - Compiled module the new module will be attached to; its
///   `__package__` must hold its public path (the root holds [`ROOT_PACKAGE`]).
/// * `name` - Attribute name of the new module under `parent`, without dots.
///
/// # Errors
///
/// Returns a `RuntimeError` when `parent.__package__` is not a string, and
/// propagates failures to create the module or set its attributes.
pub(crate) fn new_submodule<'py>(
    parent: &Bound<'py, PyModule>,
    name: &str,
) -> PyResult<Bound<'py, PyModule>> {
    let parent_path: String = parent.getattr("__package__")?.extract().map_err(|_| {
        crate::errors::runtime_error(format!(
            "cannot register compiled submodule {name:?}: parent module has no __package__"
        ))
    })?;
    let path = format!("{parent_path}.{name}");
    let module = PyModule::new(parent.py(), &path)?;
    module.setattr("__package__", &path)?;
    Ok(module)
}

/// Attach a compiled module to its parent and register its public import path.
///
/// The package spec uses an empty search path. The extension creates its
/// compiled descendants and registers them by their full names.
///
/// # Arguments
///
/// * `parent` - Module that receives `module` as an attribute named by the
///   last component of `module.__name__`.
/// * `module` - Compiled submodule created by [`new_submodule`].
///
/// # Errors
///
/// Propagates failures to set attributes, build the package spec, or update
/// `sys.modules`.
pub(crate) fn attach_submodule(
    parent: &Bound<'_, PyModule>,
    module: &Bound<'_, PyModule>,
) -> PyResult<()> {
    parent.add_submodule(module)?;
    let py = parent.py();
    let path = module.name()?;
    let kwargs = pyo3::types::PyDict::new(py);
    kwargs.set_item("is_package", true)?;
    let spec = PyModule::import(py, "importlib.machinery")?
        .getattr("ModuleSpec")?
        .call((&path, py.None()), Some(&kwargs))?;
    module.setattr("__path__", spec.getattr("submodule_search_locations")?)?;
    module.setattr("__spec__", spec)?;
    PyModule::import(py, "sys")?
        .getattr("modules")?
        .set_item(path, module)
}

/// Encode one object `json.dumps` cannot serialize; the ``default`` hook.
///
/// Typed wrappers serialize through their canonical form, standalone or
/// nested inside lists and dicts:
///
/// - `Tenor`, `DayCount` and the schedule enums (`BusinessDayConvention`,
///   `StubKind`, `RollRule`, `FloatingLegCompounding`,
///   `OvernightIndexConstraintApplication`, `FloatingRateFallback`,
///   `FeeAccrualBasis`) give their serde wire form (`{"count": 6, "unit":
///   "months"}`, `"act_360"`, `"short_front"`), the form those fields take;
///   none carries a ``to_json`` of its own. The statements enums
///   `NodeType`, `Stage` and `LeaseGrowthConvention` do the same (`"value"`,
///   `"stage2"`, `"per_period"`).
/// - Wrappers with ``to_dict`` use it; the others use the ``to_json`` every
///   result and spec wrapper (and `Money`, `Currency`) exposes.
/// - A ``decimal.Decimal`` gives its ``str``, the wire form of every exact
///   decimal field (``"0.04"``, ``"200"``).
/// - A ``datetime.date`` gives its ISO-8601 string, the wire form of every
///   date field (a ``datetime.datetime`` gives a timestamp string, which date
///   fields reject).
/// - NumPy arrays and scalars serialize through ``tolist``.
///
/// Anything else raises the standard ``TypeError: Object of type ... is not
/// JSON serializable``.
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

#[pyfunction]
fn json_default<'py>(py: Python<'py>, obj: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    use crate::bindings::cashflows::builder::specs::{
        PyFeeAccrualBasis, PyFloatingLegCompounding, PyFloatingRateFallback,
        PyOvernightIndexConstraintApplication, PyRollRule,
    };
    use crate::bindings::core::dates::calendar::PyBusinessDayConvention;
    use crate::bindings::core::dates::daycount::PyDayCount;
    use crate::bindings::core::dates::schedule::PyStubKind;
    use crate::bindings::core::dates::tenor::PyTenor;
    use crate::bindings::core::money::is_python_decimal;
    use crate::bindings::core::table::{PyArrowTable, PyLabeledSeries};
    use crate::bindings::dataframe_utils::{
        is_pandas_dataframe, is_pandas_series, is_polars_dataframe, is_polars_series,
        table_to_py_records,
    };
    use crate::bindings::json_bridge::serde_to_py;
    use crate::bindings::statements::types::PyNodeType;
    use crate::bindings::statements_analytics::ecl::PyStage;
    use crate::bindings::statements_analytics::templates_real_estate::PyLeaseGrowthConvention;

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
        crate::bindings::core::cashflow::PyCashFlowAccrual,
        crate::bindings::core::money::PyMoney,
        crate::bindings::statements_analytics::valuation::PyStatementValuationCut,
        PyTenor,
        PyDayCount,
        PyBusinessDayConvention,
        PyStubKind,
        PyRollRule,
        PyFloatingLegCompounding,
        PyOvernightIndexConstraintApplication,
        PyFloatingRateFallback,
        PyFeeAccrualBasis,
        PyNodeType,
        PyStage,
        PyLeaseGrowthConvention,
    );
    if is_python_decimal(obj)? {
        return Ok(obj.str()?.into_any());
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
    if (obj.is_instance_of::<PyArrowTable>()
        || !obj.hasattr("to_arrow")?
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
    if obj.hasattr("tolist")? {
        return obj.call_method0("tolist");
    }
    json_mod
        .getattr("JSONEncoder")?
        .call0()?
        .call_method1("default", (obj,))
}

fn encode_python_json(py: Python<'_>, obj: &Bound<'_, PyAny>) -> PyResult<String> {
    let kwargs = pyo3::types::PyDict::new(py);
    kwargs.set_item("default", wrap_pyfunction!(json_default, py)?)?;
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

/// Serialize a Python object to a compact JSON string.
///
/// Accepts dicts and lists (via ``json.dumps``). A ``str`` is encoded as a
/// JSON string value, not read as JSON text.
pub(crate) fn py_to_json_string<'py>(
    py: Python<'py>,
    obj: &Bound<'py, PyAny>,
    label: &str,
) -> PyResult<String> {
    let value = py_to_json_value(py, obj, label)?;
    serde_json::to_string(&value)
        .map_err(|e| crate::errors::value_error(format!("failed to serialize {label}: {e}")))
}

/// Serialize a Python object to JSON via `json.dumps`, then deserialize into `T`.
///
/// Releases the GIL for the serde step. Prefer this over re-declaring a local
/// copy per binding module: the conversion and its error shape are the same
/// everywhere, and duplicates drift. JSON carries only finite floats, so a
/// ``nan`` or ``inf`` anywhere in `obj` raises ``ValueError`` "invalid
/// {label}: ... non-finite float" before Rust sees it.
pub(crate) fn py_to_serde<'py, T: serde::de::DeserializeOwned + Send>(
    py: Python<'py>,
    obj: &Bound<'py, PyAny>,
    label: &str,
) -> PyResult<T> {
    let json_str = encode_python_json(py, obj)
        .map_err(|error| non_finite_input_error(&error, label).unwrap_or(error))?;
    py.detach(move || serde_json::from_str(&json_str))
        .map_err(|e| crate::errors::serde_json_to_py(e, &format!("invalid {label}")))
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
    T: serde::de::DeserializeOwned + Send,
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
pub(crate) fn fields_from_py<T: serde::de::DeserializeOwned + Send>(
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
pub(crate) fn opt_py_to_serde<T: serde::de::DeserializeOwned + Send>(
    py: Python<'_>,
    obj: Option<&Bound<'_, PyAny>>,
    label: &str,
) -> PyResult<Option<T>> {
    match obj {
        Some(value) if !value.is_none() => py_to_serde(py, value, label).map(Some),
        _ => Ok(None),
    }
}

/// Parse an ISO-4217 code into a [`Currency`], mapping failures to `ValueError`.
pub(crate) fn parse_currency(code: &str) -> PyResult<finstack_quant_core::currency::Currency> {
    code.parse().map_err(crate::errors::core_to_py)
}
