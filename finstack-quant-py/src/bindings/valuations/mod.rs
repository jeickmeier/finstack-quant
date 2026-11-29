//! Python bindings for the `finstack-quant-valuations` crate.
//!
//! Exposes the [`PyValuationResult`] envelope for pricing output,
//! JSON-based instrument loading and the standard pricer pipeline.

pub(crate) mod composite;
pub(crate) mod convert;
pub(crate) mod instruments;
mod margin;
pub(crate) mod market;
mod metadata;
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
    register_market(py, &m)?;

    let all = PyList::new(
        py,
        [
            "ValuationResult",
            "VarResult",
            "calculate_simm",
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

fn register_market(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "market")?;
    m.setattr(
        "__doc__",
        pydoc!("finstack_quant.valuations.market", "__module__"),
    )?;

    market::register(py, &m)?;
    let mut exports = market::EXPORTS.to_vec();
    exports.sort_unstable();
    let all = PyList::new(py, exports)?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;
    Ok(())
}
