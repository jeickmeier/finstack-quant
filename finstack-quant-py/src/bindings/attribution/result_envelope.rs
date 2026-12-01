//! `AttributionResultEnvelope` wrapper returned by `attribute_pnl_envelope`.

use crate::bindings::attribution::pnl_attribution::PyPnlAttribution;
use crate::bindings::json_bridge::serde_to_py;
use finstack_quant_attribution::AttributionResultEnvelope;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._result_envelope", "AttributionResultEnvelope")]
#[pyclass(
    name = "AttributionResultEnvelope",
    module = "finstack_quant.attribution",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub(crate) struct PyAttributionResultEnvelope {
    pub(crate) inner: AttributionResultEnvelope,
}

#[pymethods]
impl PyAttributionResultEnvelope {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._result_envelope", "AttributionResultEnvelope.results_meta")]
    #[getter]
    fn results_meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.result.results_meta)
    }

    fn __repr__(&self) -> String {
        format!(
            "AttributionResultEnvelope(total_pnl={})",
            self.inner.result.attribution.total_pnl
        )
    }
}

crate::bindings::macros::py_getters!(PyAttributionResultEnvelope |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.attribution._result_envelope", "AttributionResultEnvelope.attribution")]
    attribution -> PyPnlAttribution = PyPnlAttribution {
            inner: s.inner.result.attribution.clone(),
        };
});

crate::bindings::macros::wire_methods!(
    PyAttributionResultEnvelope,
    AttributionResultEnvelope,
    "AttributionResultEnvelope",
    module = "finstack_quant.attribution._result_envelope"
);
