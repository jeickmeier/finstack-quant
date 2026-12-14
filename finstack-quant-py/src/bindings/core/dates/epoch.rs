//! Epoch-day conversion Python entry points.

use crate::bindings::dataframe_utils::integer;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._epoch", "days_since_epoch")]
#[pyfunction]
#[pyo3(name = "days_since_epoch", text_signature = "(date)")]
pub(super) fn py_days_since_epoch(date: &Bound<'_, PyAny>) -> PyResult<i32> {
    let d = crate::bindings::date_utils::py_to_date(date)?;
    Ok(finstack_quant_core::dates::days_since_epoch(d))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._epoch", "date_from_epoch_days")]
#[pyfunction]
#[pyo3(name = "date_from_epoch_days", text_signature = "(days)")]
pub(super) fn py_date_from_epoch_days<'py>(
    py: Python<'py>,
    #[pyo3(from_py_with = integer)] days: i32,
) -> PyResult<Bound<'py, PyAny>> {
    let date = finstack_quant_core::dates::date_from_epoch_days(days)
        .map_err(crate::errors::core_to_py)?;
    crate::bindings::date_utils::date_to_py(py, date)
}
