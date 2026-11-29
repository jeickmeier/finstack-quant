//! Deal-level accounting of a deterministic structured-credit simulation.

use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::json_bridge::serde_to_py;
use crate::errors::core_to_py;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::SimulationDiagnostics;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.diagnostics", "SimulationDiagnostics")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "SimulationDiagnostics",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PySimulationDiagnostics {
    /// Inner canonical Rust diagnostics.
    pub(crate) inner: SimulationDiagnostics,
}

#[pymethods]
impl PySimulationDiagnostics {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.diagnostics", "SimulationDiagnostics.reserve_balance_path")]
    #[getter]
    fn reserve_balance_path<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> {
        self.inner
            .reserve_balance_path
            .iter()
            .map(|(date, amount)| Ok((date_to_py(py, *date)?, PyMoney::from_inner(*amount))))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.diagnostics", "SimulationDiagnostics.reserve_interest_paid")]
    #[getter]
    fn reserve_interest_paid<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> {
        self.inner
            .reserve_interest_paid
            .iter()
            .map(|(date, amount)| Ok((date_to_py(py, *date)?, PyMoney::from_inner(*amount))))
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.diagnostics", "SimulationDiagnostics.early_amortization_date")]
    #[getter]
    fn early_amortization_date<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .early_amortization_date
            .map(|date| date_to_py(py, date))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.diagnostics", "SimulationDiagnostics.tranche_draws")]
    #[getter]
    fn tranche_draws<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Vec<(String, Bound<'py, PyAny>, PyMoney)>> {
        self.inner
            .tranche_draws
            .iter()
            .map(|(id, date, amount)| {
                Ok((
                    id.clone(),
                    date_to_py(py, *date)?,
                    PyMoney::from_inner(*amount),
                ))
            })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.diagnostics", "SimulationDiagnostics.first_breaches")]
    #[getter]
    fn first_breaches<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.first_breaches)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.diagnostics", "SimulationDiagnostics.periods")]
    #[getter]
    fn periods<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.periods)
    }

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

crate::bindings::macros::wire_methods!(
    PySimulationDiagnostics,
    SimulationDiagnostics,
    "SimulationDiagnostics",
    module = "finstack_quant.valuations.instruments._structured_credit.diagnostics",
    to_dict
);

impl PySimulationDiagnostics {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

crate::bindings::macros::tabular_methods!(
    PySimulationDiagnostics,
    "SimulationDiagnostics",
    module = "finstack_quant.valuations.instruments._structured_credit.diagnostics"
);

crate::bindings::macros::py_getters!(PySimulationDiagnostics |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.diagnostics", "SimulationDiagnostics.draws_from_reserve")]
    draws_from_reserve -> PyMoney = PyMoney::from_inner(s.inner.draws_from_reserve);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.diagnostics", "SimulationDiagnostics.draws_from_principal")]
    draws_from_principal -> PyMoney = PyMoney::from_inner(s.inner.draws_from_principal);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.diagnostics", "SimulationDiagnostics.unfunded_draws")]
    unfunded_draws -> PyMoney = PyMoney::from_inner(s.inner.unfunded_draws);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.diagnostics", "SimulationDiagnostics.reserve_replenished")]
    reserve_replenished -> PyMoney = PyMoney::from_inner(s.inner.reserve_replenished);
});
