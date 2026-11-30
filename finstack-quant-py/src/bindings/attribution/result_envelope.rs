//! `AttributionResultEnvelope` wrapper returned by `attribute_pnl_envelope`.

use crate::bindings::attribution::pnl_attribution::PyPnlAttribution;
use crate::bindings::macros::{py_getters, serde_getters, serde_repr, wire_methods};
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

py_getters!(PyAttributionResultEnvelope("AttributionResultEnvelope", module = "finstack_quant.attribution._result_envelope") |s| {
    attribution -> PyPnlAttribution = PyPnlAttribution {
        inner: s.inner.result.attribution.clone(),
    };
});
serde_getters!(
    PyAttributionResultEnvelope(
        "AttributionResultEnvelope",
        module = "finstack_quant.attribution._result_envelope"
    ) | s
        | {
            results_meta = &s.inner.result.results_meta;
        }
);
serde_repr!(PyAttributionResultEnvelope, "AttributionResultEnvelope");
wire_methods!(
    PyAttributionResultEnvelope,
    AttributionResultEnvelope,
    "AttributionResultEnvelope",
    module = "finstack_quant.attribution._result_envelope"
);
