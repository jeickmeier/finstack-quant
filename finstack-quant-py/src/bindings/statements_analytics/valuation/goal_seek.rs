//! DCF goal seek: solve one valuation input for a target output.

use super::inputs::PyCorporateDcfRequest;
use super::sensitivity::PyCorporateValuationResult;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::macros::{py_getters, py_py_getters, serde_getters, serde_repr, wire_methods};
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::bindings::statements_analytics::analysis::goal_value_to_py;
use crate::errors::statements_to_py;
use finstack_quant_statements_analytics::analysis::{self, DcfGoalSeekResult, DcfGoalSeekSpec};
use pyo3::prelude::*;

#[pyclass(
    name = "DcfGoalSeekSpec",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.goal_seek", "DcfGoalSeekSpec")]
#[derive(Clone)]
pub(super) struct PyDcfGoalSeekSpec {
    inner: DcfGoalSeekSpec,
}

serde_repr!(PyDcfGoalSeekSpec, "DcfGoalSeekSpec", field_order);

#[pymethods]
impl PyDcfGoalSeekSpec {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, driver, target, target_value, target_tolerance, driver_tolerance, max_iterations, search=None)"
    )]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.goal_seek", "DcfGoalSeekSpec.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: DcfGoalSeekSpec =
            crate::bindings::json_bridge::fields_from_py(py, fields, "DcfGoalSeekSpec")?;
        inner.validate().map_err(statements_to_py)?;
        Ok(Self { inner })
    }
}

py_getters!(PyDcfGoalSeekSpec("DcfGoalSeekSpec", module = "finstack_quant.statements_analytics._valuation.goal_seek") |s| {
    driver_tolerance -> f64 = s.inner.driver_tolerance;
    max_iterations -> u32 = s.inner.max_iterations;
});

serde_getters!(
    PyDcfGoalSeekSpec(
        "DcfGoalSeekSpec",
        module = "finstack_quant.statements_analytics._valuation.goal_seek"
    ) | s
        | {
            driver = &s.inner.driver;
            target = &s.inner.target;
            search = &s.inner.search;
        }
);

py_py_getters!(PyDcfGoalSeekSpec("DcfGoalSeekSpec", module = "finstack_quant.statements_analytics._valuation.goal_seek") |s, py, 'py| {
    target_value -> PyResult<Bound<'py, PyAny>> = goal_value_to_py(py, s.inner.target_value);
    target_tolerance -> PyResult<Bound<'py, PyAny>> = goal_value_to_py(py, s.inner.target_tolerance);
});

wire_methods!(
    PyDcfGoalSeekSpec,
    DcfGoalSeekSpec,
    "DcfGoalSeekSpec",
    module = "finstack_quant.statements_analytics._valuation.goal_seek",
    validate_with = statements_to_py
);

#[pyclass(
    name = "DcfGoalSeekResult",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.goal_seek", "DcfGoalSeekResult")]
#[derive(Clone)]
pub(super) struct PyDcfGoalSeekResult {
    inner: DcfGoalSeekResult,
}

#[pymethods]
impl PyDcfGoalSeekResult {
    fn __repr__(&self) -> String {
        let result = &self.inner;
        format!(
            "DcfGoalSeekResult(driver=\"{}\", solved_value={}, target=\"{}\", achieved_value={})",
            result.driver.as_str(),
            result.solved_value,
            result.target.as_str(),
            result.achieved_value.value()
        )
    }
}

py_getters!(PyDcfGoalSeekResult("DcfGoalSeekResult", module = "finstack_quant.statements_analytics._valuation.goal_seek") |s| {
    solved_value -> f64 = s.inner.solved_value;
    driver_tolerance -> f64 = s.inner.driver_tolerance;
    evaluations -> usize = s.inner.evaluations;
    valuation -> PyCorporateValuationResult = PyCorporateValuationResult {
        inner: s.inner.valuation.clone(),
    };
});

serde_getters!(
    PyDcfGoalSeekResult(
        "DcfGoalSeekResult",
        module = "finstack_quant.statements_analytics._valuation.goal_seek"
    ) | s
        | {
            driver = &s.inner.driver;
            target = &s.inner.target;
            search = &s.inner.search;
        }
);

py_py_getters!(PyDcfGoalSeekResult("DcfGoalSeekResult", module = "finstack_quant.statements_analytics._valuation.goal_seek") |s, py, 'py| {
    target_value -> PyResult<Bound<'py, PyAny>> = goal_value_to_py(py, s.inner.target_value);
    achieved_value -> PyResult<Bound<'py, PyAny>> = goal_value_to_py(py, s.inner.achieved_value);
    residual -> PyResult<Bound<'py, PyAny>> = goal_value_to_py(py, s.inner.residual);
    target_tolerance -> PyResult<Bound<'py, PyAny>> = goal_value_to_py(py, s.inner.target_tolerance);
});

wire_methods!(
    PyDcfGoalSeekResult,
    DcfGoalSeekResult,
    "DcfGoalSeekResult",
    module = "finstack_quant.statements_analytics._valuation.goal_seek"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._valuation.goal_seek", "dcf_goal_seek")]
#[pyfunction]
#[pyo3(signature = (model, request, spec, market=None))]
pub(super) fn dcf_goal_seek(
    py: Python<'_>,
    model: PyRef<'_, PyFinancialModelSpec>,
    request: &PyCorporateDcfRequest,
    spec: &PyDcfGoalSeekSpec,
    market: Option<PyRef<'_, PyMarketContext>>,
) -> PyResult<PyDcfGoalSeekResult> {
    let model = &model.inner;
    let request = &request.inner;
    let spec = &spec.inner;
    let market = market.as_ref().map(|market| &market.inner);
    let inner = py
        .detach(move || analysis::dcf_goal_seek(model, request, spec, market))
        .map_err(statements_to_py)?;
    Ok(PyDcfGoalSeekResult { inner })
}
