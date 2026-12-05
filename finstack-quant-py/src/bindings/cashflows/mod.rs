//! Python bindings for the `finstack-quant-cashflows` crate.

pub(crate) mod accrual;
pub(crate) mod aggregation;
pub(crate) mod builder;
pub(crate) mod fixings;
mod schedule_json;
mod schema;
mod sculpting;

use crate::bindings::pydoc::pydoc;
use pyo3::prelude::*;
use pyo3::types::{PyList, PyModule};
use schedule_json::build_cashflow_schedule;
use sculpting::{PySculptedDebtResult, sculpt_debt};

/// Register the `finstack_quant.cashflows` Python namespace.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "cashflows")?;
    m.setattr("__doc__", pydoc!("finstack_quant.cashflows", "__module__"))?;

    builder::register(py, &m)?;
    accrual::register(py, &m)?;
    aggregation::register(py, &m)?;
    schema::register(py, &m)?;
    fixings::register(py, &m)?;

    m.add_function(wrap_pyfunction!(build_cashflow_schedule, &m)?)?;
    m.add_function(wrap_pyfunction!(sculpt_debt, &m)?)?;
    m.add_class::<PySculptedDebtResult>()?;

    let all = PyList::new(
        py,
        [
            "SculptedDebtResult",
            "accrual",
            "aggregation",
            "build_cashflow_schedule",
            "builder",
            "fixings",
            "schema",
            "sculpt_debt",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;

    Ok(())
}
