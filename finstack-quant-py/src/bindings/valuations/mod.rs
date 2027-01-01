//! Python bindings for the `finstack-quant-valuations` crate.
//!
//! Exposes the [`PyValuationResult`] envelope for pricing output,
//! JSON-based instrument loading and the standard pricer pipeline.

pub(crate) mod composite;
pub(crate) mod convert;
pub(crate) mod instruments;
mod margin;
pub(crate) mod market;
mod schema;

mod result;
mod var;

use crate::bindings::pydoc::pydoc;
use pyo3::prelude::*;
use pyo3::types::PyList;
pub(crate) use result::PyValuationResult;

pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "valuations")?;
    m.setattr("__doc__", pydoc!("finstack_quant.valuations", "__module__"))?;

    m.add_class::<PyValuationResult>()?;
    margin::register(&m)?;
    var::register(&m)?;
    composite::register(py, &m)?;
    schema::register(py, &m)?;
    instruments::register(py, &m)?;
    market::register(py, &m)?;

    let all = PyList::new(
        py,
        [
            "ValuationResult",
            "VarResult",
            "calculate_schedule_im",
            "calculate_simm",
            "calculate_simm_with_model",
            "calculate_var",
            "composite",
            "instruments",
            "market",
            "schema",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;

    Ok(())
}
