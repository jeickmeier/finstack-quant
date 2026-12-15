//! Python conversion for the dated credit allocation review.

use crate::bindings::json_bridge::{py_to_serde, serde_to_py};
use crate::bindings::pydoc::pydoc;
use crate::errors::portfolio_to_py;
use finstack_quant_portfolio::CreditAllocationSpec;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.portfolio._credit_allocation", "credit_allocation")]
#[pyfunction]
pub(super) fn credit_allocation<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: CreditAllocationSpec = py_to_serde(py, spec.as_any(), "CreditAllocationSpec")?;
    let allocation = py
        .detach(|| finstack_quant_portfolio::credit_allocation(&spec))
        .map_err(portfolio_to_py)?;
    serde_to_py(py, &allocation)
}
