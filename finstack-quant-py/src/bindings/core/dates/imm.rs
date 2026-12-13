//! Python bindings for IMM, CDS-roll and third-Friday lattice dates.

use crate::bindings::dataframe_utils::integer;
use finstack_quant_core::dates::{
    is_cds_date, is_imm_date, next_cds_date, next_imm, next_semiannual_cds_maturity,
    next_third_friday, prev_cds_date, prev_cds_semiannual_roll, third_friday, third_wednesday,
};
use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::errors::core_to_py;

/// Public names registered by this module.
pub const EXPORTS: &[&str] = &[
    "third_wednesday",
    "third_friday",
    "next_imm",
    "is_imm_date",
    "is_cds_date",
    "next_cds_date",
    "prev_cds_date",
    "prev_cds_semiannual_roll",
    "next_semiannual_cds_maturity",
    "next_third_friday",
];

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._imm", "third_wednesday")]
#[pyfunction(name = "third_wednesday")]
#[pyo3(text_signature = "(month, year)")]
fn py_third_wednesday<'py>(
    py: Python<'py>,
    #[pyo3(from_py_with = integer)] month: u8,
    #[pyo3(from_py_with = integer)] year: i32,
) -> PyResult<Bound<'py, PyAny>> {
    date_to_py(
        py,
        third_wednesday(crate::bindings::date_utils::month_from_u8(month)?, year)
            .map_err(core_to_py)?,
    )
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._imm", "third_friday")]
#[pyfunction(name = "third_friday")]
#[pyo3(text_signature = "(month, year)")]
fn py_third_friday<'py>(
    py: Python<'py>,
    #[pyo3(from_py_with = integer)] month: u8,
    #[pyo3(from_py_with = integer)] year: i32,
) -> PyResult<Bound<'py, PyAny>> {
    date_to_py(
        py,
        third_friday(crate::bindings::date_utils::month_from_u8(month)?, year)
            .map_err(core_to_py)?,
    )
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._imm", "next_imm")]
#[pyfunction(name = "next_imm")]
#[pyo3(text_signature = "(date)")]
fn py_next_imm<'py>(py: Python<'py>, date: &Bound<'_, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    date_to_py(py, next_imm(py_to_date(date)?).map_err(core_to_py)?)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._imm", "is_imm_date")]
#[pyfunction(name = "is_imm_date")]
#[pyo3(text_signature = "(date)")]
fn py_is_imm_date(date: &Bound<'_, PyAny>) -> PyResult<bool> {
    Ok(is_imm_date(py_to_date(date)?))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._imm", "is_cds_date")]
#[pyfunction(name = "is_cds_date")]
#[pyo3(text_signature = "(date)")]
fn py_is_cds_date(date: &Bound<'_, PyAny>) -> PyResult<bool> {
    Ok(is_cds_date(py_to_date(date)?))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._imm", "next_cds_date")]
#[pyfunction(name = "next_cds_date")]
#[pyo3(text_signature = "(date)")]
fn py_next_cds_date<'py>(py: Python<'py>, date: &Bound<'_, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    date_to_py(py, next_cds_date(py_to_date(date)?).map_err(core_to_py)?)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._imm", "prev_cds_date")]
#[pyfunction(name = "prev_cds_date")]
#[pyo3(text_signature = "(date)")]
fn py_prev_cds_date<'py>(py: Python<'py>, date: &Bound<'_, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    date_to_py(py, prev_cds_date(py_to_date(date)?).map_err(core_to_py)?)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._imm", "prev_cds_semiannual_roll")]
#[pyfunction(name = "prev_cds_semiannual_roll")]
#[pyo3(text_signature = "(date)")]
fn py_prev_cds_semiannual_roll<'py>(
    py: Python<'py>,
    date: &Bound<'_, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    date_to_py(
        py,
        prev_cds_semiannual_roll(py_to_date(date)?).map_err(core_to_py)?,
    )
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._imm", "next_semiannual_cds_maturity")]
#[pyfunction(name = "next_semiannual_cds_maturity")]
#[pyo3(text_signature = "(date)")]
fn py_next_semiannual_cds_maturity<'py>(
    py: Python<'py>,
    date: &Bound<'_, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    date_to_py(
        py,
        next_semiannual_cds_maturity(py_to_date(date)?).map_err(core_to_py)?,
    )
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._imm", "next_third_friday")]
#[pyfunction(name = "next_third_friday")]
#[pyo3(text_signature = "(date)")]
fn py_next_third_friday<'py>(
    py: Python<'py>,
    date: &Bound<'_, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    date_to_py(
        py,
        next_third_friday(py_to_date(date)?).map_err(core_to_py)?,
    )
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(py_third_wednesday, module)?)?;
    module.add_function(wrap_pyfunction!(py_third_friday, module)?)?;
    module.add_function(wrap_pyfunction!(py_next_imm, module)?)?;
    module.add_function(wrap_pyfunction!(py_is_imm_date, module)?)?;
    module.add_function(wrap_pyfunction!(py_is_cds_date, module)?)?;
    module.add_function(wrap_pyfunction!(py_next_cds_date, module)?)?;
    module.add_function(wrap_pyfunction!(py_prev_cds_date, module)?)?;
    module.add_function(wrap_pyfunction!(py_prev_cds_semiannual_roll, module)?)?;
    module.add_function(wrap_pyfunction!(py_next_semiannual_cds_maturity, module)?)?;
    module.add_function(wrap_pyfunction!(py_next_third_friday, module)?)?;
    Ok(())
}
