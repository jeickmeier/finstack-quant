//! Python bindings for the `finstack-quant-core` crate.

pub(crate) mod cashflow;
pub(crate) mod config;
pub(crate) mod currency;
pub mod dates;
pub mod market_data;
pub(crate) mod math;
pub(crate) mod money;
pub(crate) mod rating_scales;
mod schema;
pub(crate) mod table;
pub(crate) mod types;

use pyo3::prelude::*;
use pyo3::types::PyList;

/// Register the `core` submodule on the parent module.
pub fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let m = crate::bindings::module_utils::new_submodule(parent, "core")?;
    m.setattr(
        "__doc__",
        crate::bindings::pydoc::pydoc!("finstack_quant.core", "__module__"),
    )?;

    config::register(py, &m)?;
    cashflow::register(py, &m)?;
    types::register(py, &m)?;
    currency::register(py, &m)?;
    money::register(py, &m)?;
    math::register(py, &m)?;
    dates::register(py, &m)?;
    market_data::register(py, &m)?;
    rating_scales::register(py, &m)?;
    table::register(py, &m)?;

    // `FinstackError` is declared with `module = finstack_quant.core`, so this
    // is its canonical home. Exporting it here is what makes that declaration
    // true: without it `repr()` names an unreachable module and pickling an
    // exception instance cannot resolve the class.
    m.setattr(
        "FinstackError",
        py.get_type::<crate::errors::FinstackError>(),
    )?;

    schema::register(py, &m)?;

    let all = PyList::new(
        py,
        [
            "FinstackError",
            "cashflow",
            "config",
            "currency",
            "dates",
            "market_data",
            "math",
            "money",
            "rating_scales",
            "schema",
            "table",
            "types",
        ],
    )?;
    m.setattr("__all__", all)?;
    crate::bindings::module_utils::attach_submodule(parent, &m)?;
    Ok(())
}
