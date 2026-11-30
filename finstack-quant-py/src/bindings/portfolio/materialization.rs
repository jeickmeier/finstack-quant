//! Python wrappers for strict portfolio materialization.

use std::borrow::Cow;
use std::sync::Arc;

use finstack_quant_core::contract::LoadLimits;
use finstack_quant_portfolio::{
    Portfolio as RustPortfolio, materialization::InstrumentArtifactCache,
    materialization::MaterializationReport,
};
use pyo3::prelude::*;
use pyo3::types::{PyByteArray, PyBytes, PyDict, PyModule, PyString};

use super::container::PyPortfolio;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::{diagnostics_to_py, materialization_to_py, type_error};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._materialization", "InstrumentArtifactCache")]
#[pyclass(
    name = "InstrumentArtifactCache",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyInstrumentArtifactCache {
    inner: Arc<InstrumentArtifactCache>,
}

#[pymethods]
impl PyInstrumentArtifactCache {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._materialization", "InstrumentArtifactCache.__init__")]
    #[new]
    #[pyo3(signature = (capacity = None))]
    fn new(capacity: Option<usize>) -> Self {
        Self {
            inner: Arc::new(capacity.map_or_else(
                InstrumentArtifactCache::default,
                InstrumentArtifactCache::with_capacity,
            )),
        }
    }

    fn __len__(&self) -> usize {
        self.inner.len()
    }

    fn __repr__(&self) -> String {
        format!(
            "InstrumentArtifactCache(size={}, decode_count={})",
            self.inner.len(),
            self.inner.decode_count()
        )
    }
}

py_getters!(PyInstrumentArtifactCache("InstrumentArtifactCache", module = "finstack_quant.portfolio._materialization") |s| {
    size -> usize = s.inner.len();
    decode_count -> usize = s.inner.decode_count();
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._materialization", "MaterializationReport")]
#[pyclass(
    name = "MaterializationReport",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyMaterializationReport {
    inner: Arc<MaterializationReport>,
}

impl PyMaterializationReport {
    fn from_inner(inner: MaterializationReport) -> Self {
        Self {
            inner: Arc::new(inner),
        }
    }
}

py_getters!(PyMaterializationReport("MaterializationReport", module = "finstack_quant.portfolio._materialization") |s| {
    truncated -> bool = s.inner.report.truncated;
    unique_instruments -> usize = s.inner.unique_instruments;
    positions -> usize = s.inner.positions;
    dependencies -> usize = s.inner.dependencies;
    cache_hits -> usize = s.inner.cache_hits;
    input_bytes -> usize = s.inner.input_bytes;
    timing_available -> bool = s.inner.timing_available;
});
py_py_getters!(PyMaterializationReport("MaterializationReport", module = "finstack_quant.portfolio._materialization") |s, py, 'py| {
    diagnostics -> PyResult<Py<PyAny>> = diagnostics_to_py(py, &s.inner.report);
    phase_nanos -> PyResult<Py<PyAny>> = {
        let phases = PyDict::new(py);
        phases.set_item("parse", s.inner.phase_nanos.parse)?;
        phases.set_item(
            "validate_versions",
            s.inner.phase_nanos.validate_versions,
        )?;
        phases.set_item(
            "decode_instruments",
            s.inner.phase_nanos.decode_instruments,
        )?;
        phases.set_item("build_positions", s.inner.phase_nanos.build_positions)?;
        phases.set_item("index_build", s.inner.phase_nanos.index_build)?;
        Ok(phases.into_any().unbind())
    };
});
serde_repr!(PyMaterializationReport, "MaterializationReport");
wire_methods!(
    PyMaterializationReport,
    MaterializationReport,
    "MaterializationReport",
    module = "finstack_quant.portfolio._materialization",
    arc
);

impl PyMaterializationReport {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyMaterializationReport,
    "MaterializationReport",
    module = "finstack_quant.portfolio._materialization"
);

#[pymethods]
impl PyPortfolio {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.from_materialization")]
    #[staticmethod]
    #[pyo3(signature = (bundle, cache = None))]
    fn from_materialization(
        py: Python<'_>,
        bundle: &Bound<'_, PyAny>,
        cache: Option<&PyInstrumentArtifactCache>,
    ) -> PyResult<(PyPortfolio, PyMaterializationReport)> {
        let bytes = extract_bundle_bytes(bundle)?;
        let cache = cache
            .map(|value| Arc::clone(&value.inner))
            .unwrap_or_else(|| Arc::new(InstrumentArtifactCache::default()));
        let limits = LoadLimits::default();
        let (portfolio, report) = py
            .detach(move || RustPortfolio::from_materialization(&bytes, &cache, &limits))
            .map_err(|error| materialization_to_py(py, error))?;
        Ok((
            PyPortfolio::from_inner(portfolio),
            PyMaterializationReport::from_inner(report),
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._container", "Portfolio.validate_materialization")]
    #[staticmethod]
    #[pyo3(signature = (bundle, cache = None))]
    fn validate_materialization(
        py: Python<'_>,
        bundle: &Bound<'_, PyAny>,
        cache: Option<&PyInstrumentArtifactCache>,
    ) -> PyResult<Py<PyAny>> {
        let bytes = extract_bundle_bytes(bundle)?;
        let cache = cache
            .map(|value| Arc::clone(&value.inner))
            .unwrap_or_else(|| Arc::new(InstrumentArtifactCache::default()));
        let limits = LoadLimits::default();
        match py.detach(move || RustPortfolio::validate_materialization(&bytes, &cache, &limits)) {
            Ok(report) => Ok(PyMaterializationReport::from_inner(report)
                .into_pyobject(py)?
                .into_any()
                .unbind()),
            Err(finstack_quant_portfolio::Error::MaterializationFailed(report)) => {
                Ok(crate::bindings::json_bridge::serde_to_py(py, &*report)?.unbind())
            }
            Err(error) => Err(materialization_to_py(py, error)),
        }
    }
}

fn extract_bundle_bytes(bundle: &Bound<'_, PyAny>) -> PyResult<Vec<u8>> {
    if bundle.cast::<PyString>().is_ok() {
        return bundle.extract::<String>().map(|value| value.into_bytes());
    }
    if bundle.cast::<PyBytes>().is_ok() || bundle.cast::<PyByteArray>().is_ok() {
        let bytes: Cow<'_, [u8]> = bundle.extract()?;
        return Ok(bytes.into_owned());
    }
    Err(type_error("bundle must be bytes, bytearray, or str"))
}

/// Register portfolio materialization classes.
pub fn register(_py: Python<'_>, module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyInstrumentArtifactCache>()?;
    module.add_class::<PyMaterializationReport>()?;
    Ok(())
}
