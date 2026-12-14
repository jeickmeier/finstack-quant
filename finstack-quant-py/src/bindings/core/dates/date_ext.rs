//! Python bindings for the [`finstack_quant_core::dates::DateExt`] helpers,
//! exposed as free functions over ``datetime.date`` (or ISO strings).

use crate::bindings::core::dates::calendar::extract_calendar;
use crate::bindings::core::dates::periods::PyFiscalConfig;
use crate::bindings::dataframe_utils::integer;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::errors::core_to_py;
use finstack_quant_core::dates::DateExt;
use pyo3::prelude::*;
use pyo3::types::PyModule;

/// Public names registered by this module.
pub const EXPORTS: &[&str] = &[
    "add_business_days",
    "add_months",
    "add_weekdays",
    "end_of_month",
    "fiscal_year",
    "is_weekend",
    "months_until",
    "quarter",
];

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._date_ext", "add_business_days")]
#[pyfunction(name = "add_business_days")]
#[pyo3(text_signature = "(date, n, calendar)")]
fn py_add_business_days<'py>(
    py: Python<'py>,
    date: &Bound<'py, PyAny>,
    #[pyo3(from_py_with = integer)] n: i32,
    calendar: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let cal = extract_calendar(calendar)?;
    let shifted = py_to_date(date)?
        .add_business_days(n, cal)
        .map_err(core_to_py)?;
    date_to_py(py, shifted)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._date_ext", "add_weekdays")]
#[pyfunction(name = "add_weekdays")]
#[pyo3(text_signature = "(date, n)")]
fn py_add_weekdays<'py>(
    py: Python<'py>,
    date: &Bound<'py, PyAny>,
    #[pyo3(from_py_with = integer)] n: i32,
) -> PyResult<Bound<'py, PyAny>> {
    date_to_py(py, py_to_date(date)?.add_weekdays(n).map_err(core_to_py)?)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._date_ext", "add_months")]
#[pyfunction(name = "add_months")]
#[pyo3(text_signature = "(date, months)")]
fn py_add_months<'py>(
    py: Python<'py>,
    date: &Bound<'py, PyAny>,
    #[pyo3(from_py_with = integer)] months: i32,
) -> PyResult<Bound<'py, PyAny>> {
    date_to_py(
        py,
        py_to_date(date)?.add_months(months).map_err(core_to_py)?,
    )
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._date_ext", "end_of_month")]
#[pyfunction(name = "end_of_month")]
#[pyo3(text_signature = "(date)")]
fn py_end_of_month<'py>(py: Python<'py>, date: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    date_to_py(py, py_to_date(date)?.end_of_month())
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._date_ext", "is_weekend")]
#[pyfunction(name = "is_weekend")]
#[pyo3(text_signature = "(date)")]
fn py_is_weekend(date: &Bound<'_, PyAny>) -> PyResult<bool> {
    Ok(py_to_date(date)?.is_weekend())
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._date_ext", "quarter")]
#[pyfunction(name = "quarter")]
#[pyo3(text_signature = "(date)")]
fn py_quarter(date: &Bound<'_, PyAny>) -> PyResult<u8> {
    Ok(py_to_date(date)?.quarter())
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._date_ext", "fiscal_year")]
#[pyfunction(name = "fiscal_year")]
#[pyo3(text_signature = "(date, config)")]
fn py_fiscal_year(date: &Bound<'_, PyAny>, config: &PyFiscalConfig) -> PyResult<i32> {
    Ok(py_to_date(date)?.fiscal_year(config.inner))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._date_ext", "months_until")]
#[pyfunction(name = "months_until")]
#[pyo3(text_signature = "(date, other)")]
fn py_months_until(date: &Bound<'_, PyAny>, other: &Bound<'_, PyAny>) -> PyResult<u32> {
    py_to_date(date)?
        .months_until(py_to_date(other)?)
        .map_err(crate::errors::core_to_py)
}

/// Register the date-extension free functions on the dates module.
pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(py_add_business_days, module)?)?;
    module.add_function(wrap_pyfunction!(py_add_weekdays, module)?)?;
    module.add_function(wrap_pyfunction!(py_add_months, module)?)?;
    module.add_function(wrap_pyfunction!(py_end_of_month, module)?)?;
    module.add_function(wrap_pyfunction!(py_is_weekend, module)?)?;
    module.add_function(wrap_pyfunction!(py_quarter, module)?)?;
    module.add_function(wrap_pyfunction!(py_fiscal_year, module)?)?;
    module.add_function(wrap_pyfunction!(py_months_until, module)?)?;
    Ok(())
}
