//! Sector accounts, trade, satellite flows and production networks.

use super::input::estimate;
use crate::bindings::pydoc::pydoc;
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[doc = pydoc!("finstack_quant.econ._accounts", "footprint")]
#[pyfunction]
pub(super) fn footprint<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "FootprintSpec", econ::footprint)
}

#[doc = pydoc!("finstack_quant.econ._accounts", "incidence")]
#[pyfunction]
pub(super) fn incidence<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "IncidenceSpec", econ::incidence)
}

#[doc = pydoc!("finstack_quant.econ._accounts", "inspect_io")]
#[pyfunction]
pub(super) fn inspect_io<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "IoReadSpec", econ::inspect_io)
}

#[doc = pydoc!("finstack_quant.econ._accounts", "io_catalogue")]
#[pyfunction]
pub(super) fn io_catalogue<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "IoCatalogueSpec", econ::io_catalogue)
}

#[doc = pydoc!("finstack_quant.econ._accounts", "network_equilibrium")]
#[pyfunction]
pub(super) fn network_equilibrium<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "NetworkSpec", econ::network_equilibrium)
}

#[doc = pydoc!("finstack_quant.econ._accounts", "read_io")]
#[pyfunction]
pub(super) fn read_io<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "IoReadSpec", econ::read_io)
}

#[doc = pydoc!("finstack_quant.econ._accounts", "regional")]
#[pyfunction]
pub(super) fn regional<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "RegionalSpec", econ::regional)
}

#[doc = pydoc!("finstack_quant.econ._accounts", "sparse_io")]
#[pyfunction]
pub(super) fn sparse_io<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "SparseIoSpec", econ::sparse_io)
}

#[doc = pydoc!("finstack_quant.econ._accounts", "value_chain")]
#[pyfunction]
pub(super) fn value_chain<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    estimate(py, spec, "ValueChainSpec", econ::value_chain)
}
