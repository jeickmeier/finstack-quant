//! `ModelSpec`: the declarative model specification.

use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::macros::{serde_repr, wire_methods};
use crate::errors::{contract_to_py, core_to_py};
use finstack_quant_core::contract::LoadLimits;
use finstack_quant_curve_fit::ModelSpec;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._spec", "ModelSpec")]
#[pyclass(
    name = "ModelSpec",
    module = "finstack_quant.curve_fit",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, Debug, PartialEq)]
pub struct PyModelSpec {
    /// Inner validated spec.
    pub(crate) inner: ModelSpec,
}

impl PyModelSpec {
    pub(crate) fn from_inner(inner: ModelSpec) -> Self {
        Self { inner }
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        py.detach(|| ModelSpec::from_slice_strict(json.as_bytes(), &LoadLimits::default()))
            .map(Self::from_inner)
            .map_err(|error| contract_to_py(py, error))
    }
}

#[pymethods]
impl PyModelSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.curve_fit._spec", "ModelSpec.__init__")]
    #[new]
    #[pyo3(signature = (spec), text_signature = "(spec)")]
    fn new(py: Python<'_>, spec: &Bound<'_, PyAny>) -> PyResult<Self> {
        let inner: ModelSpec = py_to_serde(py, spec, "model spec")?;
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }
}

serde_repr!(PyModelSpec, "ModelSpec");
wire_methods!(
    PyModelSpec,
    "ModelSpec",
    module = "finstack_quant.curve_fit._spec",
    decode = decode_json
);
