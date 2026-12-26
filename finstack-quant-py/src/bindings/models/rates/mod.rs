//! Python bindings for product-independent interest-rate models.

pub mod dtsm;
pub mod hull_white;

use crate::bindings::pydoc::pydoc;
use pyo3::prelude::*;

/// Register the `finstack_quant.models.rates` submodule.
pub fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::bindings::module_utils::register_submodule(
        parent,
        "rates",
        pydoc!("finstack_quant.models.rates", "__module__"),
        &["dtsm", "hull_white"],
        |m| {
            dtsm::register(m)?;
            hull_white::register(m)?;
            Ok(())
        },
    )
}
