//! Typed projected cashflows of one tranche (`TrancheCashflows`).

use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, tabular_methods, wire_methods,
};
use finstack_quant_valuations::instruments::fixed_income::structured_credit::TrancheCashflows;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_cashflows", "TrancheCashflows")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "TrancheCashflows",
    frozen
)]
#[derive(Clone)]
pub struct PyTrancheCashflows {
    /// Inner canonical Rust cashflows.
    pub(crate) inner: TrancheCashflows,
}

plot_accessor!(
    PyTrancheCashflows,
    "TrancheCashflows",
    module = "finstack_quant.valuations.instruments._structured_credit.tranche_cashflows"
);

wire_methods!(
    PyTrancheCashflows,
    TrancheCashflows,
    "TrancheCashflows",
    module = "finstack_quant.valuations.instruments._structured_credit.tranche_cashflows"
);

use crate::bindings::extract::date_money_to_py as flows_to_py;

#[pymethods]
impl PyTrancheCashflows {
    fn __repr__(&self) -> String {
        format!(
            "TrancheCashflows(tranche_id={:?}, payments={}, total_interest={}, total_principal={})",
            self.inner.tranche_id,
            self.inner.cashflows.len(),
            self.inner.total_interest.amount(),
            self.inner.total_principal.amount()
        )
    }
}

impl PyTrancheCashflows {
    pub(crate) fn to_arrow_table(&self) -> PyResult<crate::bindings::core::table::PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        crate::bindings::core::table::PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyTrancheCashflows,
    "TrancheCashflows",
    module = "finstack_quant.valuations.instruments._structured_credit.tranche_cashflows"
);

py_getters!(PyTrancheCashflows("TrancheCashflows", module = "finstack_quant.valuations.instruments._structured_credit.tranche_cashflows") |s| {
    tranche_id -> String = s.inner.tranche_id.clone();

    final_balance -> PyMoney = PyMoney::from_inner(s.inner.final_balance);

    total_interest -> PyMoney = PyMoney::from_inner(s.inner.total_interest);

    total_principal -> PyMoney = PyMoney::from_inner(s.inner.total_principal);

    total_pik -> PyMoney = PyMoney::from_inner(s.inner.total_pik);

    total_deferred -> PyMoney = PyMoney::from_inner(s.inner.total_deferred);

    total_writedown -> PyMoney = PyMoney::from_inner(s.inner.total_writedown);
});

py_py_getters!(PyTrancheCashflows("TrancheCashflows", module = "finstack_quant.valuations.instruments._structured_credit.tranche_cashflows") |s, py, 'py| {
    cashflows -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> = flows_to_py(py, &s.inner.cashflows);
    interest_flows -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> = flows_to_py(py, &s.inner.interest_flows);
    principal_flows -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> = flows_to_py(py, &s.inner.principal_flows);
    pik_flows -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> = flows_to_py(py, &s.inner.pik_flows);
    deferred_flows -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> = flows_to_py(py, &s.inner.deferred_flows);
    writedown_flows -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> = flows_to_py(py, &s.inner.writedown_flows);
});

serde_getters!(
    PyTrancheCashflows(
        "TrancheCashflows",
        module = "finstack_quant.valuations.instruments._structured_credit.tranche_cashflows"
    ) | s
        | {
            accrual_periods = &s.inner.accrual_periods;
            detailed_flows = &s.inner.detailed_flows;
        }
);
