//! Complete result of a deterministic structured-credit simulation.
use super::{PySimulationDiagnostics, PyTrancheCashflows};
use finstack_quant_valuations::instruments::fixed_income::structured_credit::SimulationRun;
use pyo3::prelude::*;
use std::collections::BTreeMap;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.simulation_run", "SimulationRun")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "SimulationRun",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PySimulationRun {
    /// Canonical Rust simulation result.
    pub(crate) inner: SimulationRun,
}

crate::bindings::macros::serde_repr!(PySimulationRun, "SimulationRun");
crate::bindings::macros::wire_methods!(
    PySimulationRun,
    SimulationRun,
    "SimulationRun",
    module = "finstack_quant.valuations.instruments._structured_credit.simulation_run"
);
#[pymethods]
impl PySimulationRun {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.simulation_run", "SimulationRun.tranches")]
    #[getter]
    fn tranches(&self) -> BTreeMap<String, PyTrancheCashflows> {
        self.inner
            .tranches
            .iter()
            .map(|(id, flows)| {
                (
                    id.clone(),
                    PyTrancheCashflows {
                        inner: flows.clone(),
                    },
                )
            })
            .collect()
    }
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.simulation_run", "SimulationRun.to_dict")]
    fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner)
    }
}

crate::bindings::macros::py_getters!(PySimulationRun |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.simulation_run", "SimulationRun.diagnostics")]
    diagnostics -> PySimulationDiagnostics = PySimulationDiagnostics {
            inner: s.inner.diagnostics.clone(),
        };
});
