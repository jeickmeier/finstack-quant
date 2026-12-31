//! Simulated structural Monte Carlo path Python wrapper.

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{plot_accessor, py_getters, tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::credit::SimulatedPaths;
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.models.credit._paths", "SimulatedPaths")]
#[pyclass(
    name = "SimulatedPaths",
    module = "finstack_quant.models.credit",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PySimulatedPaths {
    pub(crate) inner: SimulatedPaths,
}

impl PySimulatedPaths {
    pub(crate) fn from_inner(inner: SimulatedPaths) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PySimulatedPaths {
    #[doc = pydoc!("finstack_quant.models.credit._paths", "SimulatedPaths.to_numpy")]
    fn to_numpy<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, numpy::PyArray2<f64>>> {
        use numpy::{PyArray1, PyArrayMethods};
        PyArray1::from_vec(py, self.inner.asset_values.clone())
            .reshape([self.inner.num_paths, self.inner.values_per_path()])
    }

    #[doc = pydoc!("finstack_quant.models.credit._paths", "SimulatedPaths.terminal_values")]
    fn terminal_values<'py>(&self, py: Python<'py>) -> Bound<'py, numpy::PyArray1<f64>> {
        numpy::PyArray1::from_vec(py, self.inner.terminal_values())
    }

    #[doc = pydoc!("finstack_quant.models.credit._paths", "SimulatedPaths.get")]
    fn get(&self, path_idx: usize, time_idx: usize) -> Option<f64> {
        self.inner.get(path_idx, time_idx)
    }

    #[doc = pydoc!("finstack_quant.models.credit._paths", "SimulatedPaths.path")]
    fn path(&self, path_idx: usize) -> Option<Vec<f64>> {
        self.inner.path(path_idx).map(<[f64]>::to_vec)
    }

    #[doc = pydoc!("finstack_quant.models.credit._paths", "SimulatedPaths.statistics")]
    #[pyo3(text_signature = "($self, quantiles)")]
    fn statistics(&self, quantiles: Vec<f64>) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.statistics(&quantiles).map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.models.credit._paths", "SimulatedPaths.to_nested")]
    fn to_nested(&self) -> Vec<Vec<f64>> {
        self.inner.to_nested()
    }
}

crate::bindings::macros::serde_repr!(PySimulatedPaths, "SimulatedPaths");

py_getters!(PySimulatedPaths("SimulatedPaths", module = "finstack_quant.models.credit._paths") |s| {
    times -> Vec<f64> = s.inner.times.clone();
    asset_values -> Vec<f64> = s.inner.asset_values.clone();
    seed -> u64 = s.inner.seed;
    stream -> u64 = s.inner.stream;
    antithetic -> bool = s.inner.antithetic;
    num_paths -> usize = s.inner.num_paths;
    num_steps -> usize = s.inner.num_steps;
    values_per_path -> usize = s.inner.values_per_path();
});

tabular_methods!(
    PySimulatedPaths,
    "SimulatedPaths",
    module = "finstack_quant.models.credit._paths",
    table = to_table
);
plot_accessor!(
    PySimulatedPaths,
    "SimulatedPaths",
    module = "finstack_quant.models.credit._paths"
);

wire_methods!(
    PySimulatedPaths,
    SimulatedPaths,
    "SimulatedPaths",
    module = "finstack_quant.models.credit._paths"
);
