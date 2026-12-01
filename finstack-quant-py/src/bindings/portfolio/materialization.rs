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
use crate::bindings::macros::tabular_methods;
use crate::errors::{diagnostics_to_py, display_to_py, materialization_to_py, type_error};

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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._materialization", "InstrumentArtifactCache.size")]
    #[getter]
    fn size(&self) -> usize {
        self.inner.len()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._materialization", "InstrumentArtifactCache.decode_count")]
    #[getter]
    fn decode_count(&self) -> usize {
        self.inner.decode_count()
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

#[pymethods]
impl PyMaterializationReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._materialization", "MaterializationReport.diagnostics")]
    #[getter]
    fn diagnostics(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        diagnostics_to_py(py, &self.inner.report)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._materialization", "MaterializationReport.truncated")]
    #[getter]
    fn truncated(&self) -> bool {
        self.inner.report.truncated
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._materialization", "MaterializationReport.unique_instruments")]
    #[getter]
    fn unique_instruments(&self) -> usize {
        self.inner.unique_instruments
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._materialization", "MaterializationReport.positions")]
    #[getter]
    fn positions(&self) -> usize {
        self.inner.positions
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._materialization", "MaterializationReport.dependencies")]
    #[getter]
    fn dependencies(&self) -> usize {
        self.inner.dependencies
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._materialization", "MaterializationReport.cache_hits")]
    #[getter]
    fn cache_hits(&self) -> usize {
        self.inner.cache_hits
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._materialization", "MaterializationReport.input_bytes")]
    #[getter]
    fn input_bytes(&self) -> usize {
        self.inner.input_bytes
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._materialization", "MaterializationReport.timing_available")]
    #[getter]
    fn timing_available(&self) -> bool {
        self.inner.timing_available
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._materialization", "MaterializationReport.phase_nanos")]
    #[getter]
    fn phase_nanos(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let phases = PyDict::new(py);
        phases.set_item("parse", self.inner.phase_nanos.parse)?;
        phases.set_item(
            "validate_versions",
            self.inner.phase_nanos.validate_versions,
        )?;
        phases.set_item(
            "decode_instruments",
            self.inner.phase_nanos.decode_instruments,
        )?;
        phases.set_item("build_positions", self.inner.phase_nanos.build_positions)?;
        phases.set_item("index_build", self.inner.phase_nanos.index_build)?;
        Ok(phases.into_any().unbind())
    }

    fn __repr__(&self) -> String {
        format!(
            "MaterializationReport(unique_instruments={}, positions={}, dependencies={}, cache_hits={}, input_bytes={})",
            self.inner.unique_instruments,
            self.inner.positions,
            self.inner.dependencies,
            self.inner.cache_hits,
            self.inner.input_bytes
        )
    }
}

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

impl PyMaterializationReport {
    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| serde_json::to_string(self.inner.as_ref()))
            .map_err(display_to_py)
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        let inner = py
            .detach(|| serde_json::from_str(json))
            .map_err(display_to_py)?;
        Ok(Self::from_inner(inner))
    }
}

crate::bindings::macros::wire_methods!(
    PyMaterializationReport,
    "MaterializationReport",
    module = "finstack_quant.portfolio._materialization",
    encode = encode_json,
    decode = decode_json
);
