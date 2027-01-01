//! Deal-level accounting of a deterministic structured-credit simulation.

use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, tabular_methods, wire_methods,
};
use crate::errors::core_to_py;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::SimulationDiagnostics;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.diagnostics", "SimulationDiagnostics")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "SimulationDiagnostics",
    frozen
)]
#[derive(Clone)]
pub struct PySimulationDiagnostics {
    /// Inner canonical Rust diagnostics.
    pub(crate) inner: SimulationDiagnostics,
}

#[pymethods]
impl PySimulationDiagnostics {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.diagnostics", "SimulationDiagnostics.coverage_tests_table")]
    #[pyo3(text_signature = "($self)")]
    fn coverage_tests_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.coverage_tests_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __repr__(&self) -> String {
        format!(
            "SimulationDiagnostics(periods={}, draws_from_reserve={}, unfunded_draws={})",
            self.inner.periods.len(),
            self.inner.draws_from_reserve.amount(),
            self.inner.unfunded_draws.amount()
        )
    }
}

plot_accessor!(
    PySimulationDiagnostics,
    "SimulationDiagnostics",
    module = "finstack_quant.valuations.instruments._structured_credit.diagnostics"
);

wire_methods!(
    PySimulationDiagnostics,
    SimulationDiagnostics,
    "SimulationDiagnostics",
    module = "finstack_quant.valuations.instruments._structured_credit.diagnostics"
);

impl PySimulationDiagnostics {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PySimulationDiagnostics,
    "SimulationDiagnostics",
    module = "finstack_quant.valuations.instruments._structured_credit.diagnostics"
);

py_getters!(PySimulationDiagnostics("SimulationDiagnostics", module = "finstack_quant.valuations.instruments._structured_credit.diagnostics") |s| {
    draws_from_reserve -> PyMoney = PyMoney::from_inner(s.inner.draws_from_reserve);

    draws_from_principal -> PyMoney = PyMoney::from_inner(s.inner.draws_from_principal);

    unfunded_draws -> PyMoney = PyMoney::from_inner(s.inner.unfunded_draws);

    reserve_replenished -> PyMoney = PyMoney::from_inner(s.inner.reserve_replenished);

    early_amortization_reason -> Option<String> = s.inner.early_amortization_reason.clone();
});

py_py_getters!(PySimulationDiagnostics("SimulationDiagnostics", module = "finstack_quant.valuations.instruments._structured_credit.diagnostics") |s, py, 'py| {
    reserve_balance_path -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> =
        crate::bindings::extract::date_money_to_py(py, &s.inner.reserve_balance_path);
    reserve_interest_paid -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> =
        crate::bindings::extract::date_money_to_py(py, &s.inner.reserve_interest_paid);
    early_amortization_date -> PyResult<Option<Bound<'py, PyAny>>> =
        crate::bindings::date_utils::opt_date_to_py(py, s.inner.early_amortization_date);
    tranche_draws -> PyResult<Vec<(String, Bound<'py, PyAny>, PyMoney)>> = s
        .inner
        .tranche_draws
        .iter()
        .map(|(id, date, amount)| {
            Ok((
                id.clone(),
                date_to_py(py, *date)?,
                PyMoney::from_inner(*amount),
            ))
        })
        .collect();
});

serde_getters!(
    PySimulationDiagnostics(
        "SimulationDiagnostics",
        module = "finstack_quant.valuations.instruments._structured_credit.diagnostics"
    ) | s
        | {
            first_breaches = &s.inner.first_breaches;
            periods = &s.inner.periods;
        }
);
