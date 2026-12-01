//! Rate-binding spec wrapper.

use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::math::compounding::{PyCompounding, extract_compounding};
use crate::bindings::macros::{py_getters, serde_repr, wire_methods};
use crate::errors::scenarios_to_py;
use finstack_quant_core::types::CurveId;
use finstack_quant_scenarios::RateBindingSpec;
use finstack_quant_statements::types::NodeId;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.rate_binding", "RateBindingSpec")]
#[pyclass(
    name = "RateBindingSpec",
    module = "finstack_quant.scenarios",
    eq,
    frozen,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyRateBindingSpec {
    pub(crate) inner: RateBindingSpec,
}

#[pymethods]
impl PyRateBindingSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.rate_binding", "RateBindingSpec.__init__")]
    #[new]
    #[pyo3(signature = (node_id, curve_id, tenor, compounding=None, day_count=None))]
    fn new(
        node_id: &str,
        curve_id: &str,
        tenor: &str,
        compounding: Option<&Bound<'_, PyAny>>,
        day_count: Option<PyRef<'_, PyDayCount>>,
    ) -> PyResult<Self> {
        let compounding = compounding.map(extract_compounding).transpose()?;
        Ok(Self {
            inner: RateBindingSpec::new(
                NodeId::from(node_id),
                CurveId::from(curve_id),
                tenor.to_string(),
                compounding,
                day_count.map(|value| value.inner),
            ),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.rate_binding", "RateBindingSpec.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(scenarios_to_py)
    }
}

py_getters!(PyRateBindingSpec("RateBindingSpec", module = "finstack_quant.scenarios._operation_spec.rate_binding") |s| {
    node_id -> String = s.inner.node_id.as_str().to_string();
    curve_id -> String = s.inner.curve_id.as_str().to_string();
    tenor -> String = s.inner.tenor.clone();
    compounding -> PyCompounding = PyCompounding {
        inner: s.inner.compounding,
    };
    day_count -> Option<PyDayCount> = s.inner.day_count.map(PyDayCount::from_inner);
});
serde_repr!(PyRateBindingSpec, "RateBindingSpec");
wire_methods!(
    PyRateBindingSpec,
    RateBindingSpec,
    "RateBindingSpec",
    module = "finstack_quant.scenarios._operation_spec.rate_binding"
);
