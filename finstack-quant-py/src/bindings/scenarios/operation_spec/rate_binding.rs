//! Rate-binding spec wrapper.

use crate::bindings::core::dates::daycount::{PyDayCount, PyDayCountContext};
use crate::bindings::core::math::compounding::{PyCompounding, extract_compounding};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::macros::{py_getters, py_py_getters, serde_getters, serde_repr, wire_methods};
use crate::errors::scenarios_to_py;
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
    #[pyo3(signature = (node_id, source, start, end, compounding, day_count, context=None))]
    fn new(
        node_id: &str,
        source: &Bound<'_, PyAny>,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        compounding: &Bound<'_, PyAny>,
        day_count: PyRef<'_, PyDayCount>,
        context: Option<PyRef<'_, PyDayCountContext>>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: RateBindingSpec {
                node_id: NodeId::from(node_id),
                source: crate::bindings::json_bridge::py_to_serde(source.py(), source, "source")?,
                start: py_to_date(start)?,
                end: py_to_date(end)?,
                compounding: extract_compounding(compounding)?,
                day_count: day_count.inner,
                context: context.map(|value| value.inner.clone()).unwrap_or_default(),
            },
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._operation_spec.rate_binding", "RateBindingSpec.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(scenarios_to_py)
    }
}

py_getters!(PyRateBindingSpec("RateBindingSpec", module = "finstack_quant.scenarios._operation_spec.rate_binding") |s| {
    node_id -> String = s.inner.node_id.as_str().to_string();
    compounding -> PyCompounding = PyCompounding {
        inner: s.inner.compounding,
    };
    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);
    context -> PyDayCountContext = PyDayCountContext::from_inner(s.inner.context.clone());
});
serde_getters!(
    PyRateBindingSpec(
        "RateBindingSpec",
        module = "finstack_quant.scenarios._operation_spec.rate_binding"
    ) | s
        | {
            source = &s.inner.source;
        }
);
py_py_getters!(PyRateBindingSpec("RateBindingSpec", module = "finstack_quant.scenarios._operation_spec.rate_binding") |s, py, 'py| {
    start -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.start);
    end -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.end);
});
serde_repr!(PyRateBindingSpec, "RateBindingSpec");
wire_methods!(
    PyRateBindingSpec,
    RateBindingSpec,
    "RateBindingSpec",
    module = "finstack_quant.scenarios._operation_spec.rate_binding"
);
