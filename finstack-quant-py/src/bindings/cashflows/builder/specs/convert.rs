//! Decimal and date-money Python conversion helpers for cashflow builder specs.

use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use rust_decimal::Decimal;

use crate::bindings::core::money::{PyMoney, decimal_to_py, try_extract_exact_decimal};
use crate::bindings::core::types::{PyBps, PyRate};
use crate::bindings::dataframe_utils::is_bool_scalar;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::errors::core_to_py;

pub(crate) type DateMoneyRows<'py> = Vec<(Bound<'py, PyAny>, PyMoney)>;

/// Extract a `rust_decimal::Decimal` from `decimal.Decimal`, `float`, `int`,
/// or a numeric `str` (e.g. ``"0.05"``), rejecting `bool`.
///
/// Exact input types keep their full precision. Non-representable exact
/// amounts are rejected instead of converted to binary64.
pub(crate) fn decimal_from_any(obj: &Bound<'_, PyAny>) -> PyResult<Decimal> {
    if is_bool_scalar(obj) {
        return Err(crate::errors::type_error("value cannot be a bool"));
    }
    if let Some(value) = try_extract_exact_decimal(obj)? {
        return Ok(value);
    }
    let value: f64 = obj
        .extract()
        .map_err(|_| crate::errors::type_error("expected decimal.Decimal, float, int, or str"))?;
    finstack_quant_core::decimal::f64_to_decimal(value).map_err(|e| {
        crate::errors::value_error(format!(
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
    crate::bindings::module_utils::py_to_serde(py, normalized.as_any(), label)
}

/// Normalize unit-sensitive decimal fields without changing the caller's mapping.
pub(super) fn normalize_decimal_fields<'py>(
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

pub(crate) fn date_money_to_py<'py>(
    py: Python<'py>,
    items: &[(Date, Money)],
) -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> {
    items
        .iter()
        .map(|(d, m)| Ok((date_to_py(py, *d)?, PyMoney::from_inner(*m))))
        .collect()
}

pub(crate) fn decimal_opt_to_py<'py>(
    py: Python<'py>,
    value: Option<Decimal>,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    value.map(|v| decimal_to_py(py, v)).transpose()
}
