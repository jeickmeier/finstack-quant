//! Python conversion for the dated credit allocation review.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::json_bridge::{py_to_serde, serde_to_py};
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, portfolio_to_py};
use finstack_quant_portfolio::credit_decision::{
    CreditAllocation, CreditAllocationSpec, CreditPoliciesSpec,
};
use pyo3::prelude::*;
use pyo3::types::PyAny;
use serde::de::DeserializeOwned;

#[doc = pydoc!("finstack_quant.portfolio._credit_allocation", "CreditAllocation")]
#[pyclass(name = "CreditAllocation", module = "finstack_quant.portfolio", frozen)]
struct PyCreditAllocation {
    inner: CreditAllocation,
}

serde_repr!(PyCreditAllocation, "CreditAllocation");

py_getters!(PyCreditAllocation("CreditAllocation", module = "finstack_quant.portfolio._credit_allocation") |s| {
    base_currency -> String = s.inner.base_currency.to_string();
    horizon_months -> u32 = s.inner.horizon_months;
    capital -> f64 = s.inner.capital;
    position_id -> String = s.inner.position_id.clone();
    action -> PyResult<String> = crate::bindings::extract::label(&s.inner.action);
    amount -> f64 = s.inner.amount;
    capacity -> f64 = s.inner.capacity;
    incremental_return -> f64 = s.inner.incremental_return;
    binding_limits -> Vec<String> = s.inner.binding_limits.clone();
});

py_py_getters!(PyCreditAllocation("CreditAllocation", module = "finstack_quant.portfolio._credit_allocation") |s, py, 'py| {
    as_of -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.as_of);
});

serde_getters!(
    PyCreditAllocation(
        "CreditAllocation",
        module = "finstack_quant.portfolio._credit_allocation"
    ) | s
        | {
            before = &s.inner.before;
            after = &s.inner.after;
            alternatives = &s.inner.alternatives;
        }
);

#[pymethods]
impl PyCreditAllocation {
    #[doc = pydoc!("finstack_quant.portfolio._credit_allocation", "CreditAllocation.to_book_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_book_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_book_table().map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.portfolio._credit_allocation", "CreditAllocation.to_position_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_position_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_position_table().map_err(core_to_py)?)
    }
}

wire_methods!(
    PyCreditAllocation,
    CreditAllocation,
    "CreditAllocation",
    module = "finstack_quant.portfolio._credit_allocation"
);

impl PyCreditAllocation {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_ticket_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyCreditAllocation,
    "CreditAllocation",
    module = "finstack_quant.portfolio._credit_allocation"
);

fn from_mapping<'py, T: DeserializeOwned + Send>(
    py: Python<'py>,
    spec: &Bound<'py, PyAny>,
    label: &str,
) -> PyResult<T> {
    if !super::parse::is_mapping(spec)? {
        return Err(crate::errors::type_error("spec must be a mapping"));
    }
    let normalized = super::parse::materialize_mappings(py, spec, label)?;
    py_to_serde(py, &normalized, label)
}

#[doc = pydoc!("finstack_quant.portfolio._credit_allocation", "credit_allocation")]
#[pyfunction]
fn credit_allocation<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyAny>,
) -> PyResult<PyCreditAllocation> {
    let spec: CreditAllocationSpec = from_mapping(py, spec, "CreditAllocationSpec")?;
    py.detach(|| finstack_quant_portfolio::credit_decision::credit_allocation(&spec))
        .map(|inner| PyCreditAllocation { inner })
        .map_err(portfolio_to_py)
}

#[doc = pydoc!("finstack_quant.portfolio._credit_allocation", "credit_policies")]
#[pyfunction]
fn credit_policies<'py>(py: Python<'py>, spec: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let spec: CreditPoliciesSpec = from_mapping(py, spec, "CreditPoliciesSpec")?;
    let policies = py
        .detach(|| finstack_quant_portfolio::credit_decision::credit_policies(&spec))
        .map_err(portfolio_to_py)?;
    serde_to_py(py, &policies)
}

/// Register the credit allocation class and entry points on the portfolio submodule.
pub(crate) fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyCreditAllocation>()?;
    m.add_function(wrap_pyfunction!(credit_allocation, m)?)?;
    m.add_function(wrap_pyfunction!(credit_policies, m)?)?;
    Ok(())
}
