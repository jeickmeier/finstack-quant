//! Python bindings for published SIFMA settlement dates.

use crate::bindings::dataframe_utils::integer;
use finstack_quant_core::dates::{
    SifmaSettlementClass, next_sifma_settlement, sifma_settlement_date,
};
use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::macros::label_enum;
use crate::errors::core_to_py;

/// Public names registered by this module.
pub const EXPORTS: &[&str] = &[
    "SifmaSettlementClass",
    "sifma_settlement_date",
    "next_sifma_settlement",
];

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._sifma", "SifmaSettlementClass")]
#[pyclass(
    name = "SifmaSettlementClass",
    module = "finstack_quant.core.dates",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PySifmaSettlementClass {
    pub(crate) inner: SifmaSettlementClass,
}

label_enum!(PySifmaSettlementClass, SifmaSettlementClass, "SifmaSettlementClass", module = "finstack_quant.core.dates._sifma", {
    A => A,
    B => B,
    C => C,
    D => D,
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._sifma", "sifma_settlement_date")]
#[pyfunction(name = "sifma_settlement_date")]
#[pyo3(text_signature = "(month, year, settlement_class)")]
fn py_sifma_settlement_date<'py>(
    py: Python<'py>,
    #[pyo3(from_py_with = integer)] month: u8,
    #[pyo3(from_py_with = integer)] year: i32,
    settlement_class: PyRef<'_, PySifmaSettlementClass>,
) -> PyResult<Bound<'py, PyAny>> {
    date_to_py(
        py,
        sifma_settlement_date(
            crate::bindings::date_utils::month_from_u8(month)?,
            year,
            settlement_class.inner,
        )
        .map_err(core_to_py)?,
    )
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.core.dates._sifma", "next_sifma_settlement")]
#[pyfunction(name = "next_sifma_settlement")]
#[pyo3(text_signature = "(date, settlement_class)")]
fn py_next_sifma_settlement<'py>(
    py: Python<'py>,
    date: &Bound<'_, PyAny>,
    settlement_class: PyRef<'_, PySifmaSettlementClass>,
) -> PyResult<Bound<'py, PyAny>> {
    date_to_py(
        py,
        next_sifma_settlement(py_to_date(date)?, settlement_class.inner).map_err(core_to_py)?,
    )
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PySifmaSettlementClass>()?;
    module.add_function(wrap_pyfunction!(py_sifma_settlement_date, module)?)?;
    module.add_function(wrap_pyfunction!(py_next_sifma_settlement, module)?)?;
    Ok(())
}
