use pyo3::prelude::*;

use finstack_quant_factor::risk::{
    self as model_risk, PositionRiskBudget, PositionRiskReport, PositionRiskRequest,
    PositionRiskSource,
};

use super::budget::{PyRiskBudgetResult, target_shares};
use super::contributions::PyPositionRiskDecomposition;
use super::stress::PyStressAttribution;
use crate::bindings::dataframe_utils::{extract_numeric_rows, real, reals};
use crate::bindings::json_bridge::extract_typed_or_serde;
use crate::bindings::macros::{py_getters, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use pyo3::types::PyDict;
use std::collections::BTreeMap;

#[doc = pydoc!("finstack_quant.models.factor.risk._report", "PositionRiskSource")]
#[pyclass(
    name = "PositionRiskSource",
    module = "finstack_quant.models.factor.risk",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PyPositionRiskSource {
    pub(crate) inner: PositionRiskSource,
}

crate::bindings::macros::serde_repr!(PyPositionRiskSource, "PositionRiskSource");
crate::bindings::macros::wire_methods!(
    PyPositionRiskSource,
    PositionRiskSource,
    "PositionRiskSource",
    module = "finstack_quant.models.factor.risk._report"
);

py_getters!(PyPositionRiskSource("PositionRiskSource", module = "finstack_quant.models.factor.risk._report") |s| {
    kind -> &'static str = match s.inner {
        PositionRiskSource::Parametric { .. } => "parametric",
        PositionRiskSource::Historical { .. } => "historical",
    };
});

#[pymethods]
impl PyPositionRiskSource {
    #[doc = pydoc!("finstack_quant.models.factor.risk._report", "PositionRiskSource.parametric")]
    #[staticmethod]
    #[pyo3(signature = (weights, covariance, *, compute_incremental=false))]
    fn parametric(
        #[pyo3(from_py_with = reals)] weights: Vec<f64>,
        covariance: &Bound<'_, PyAny>,
        compute_incremental: bool,
    ) -> PyResult<Self> {
        let covariance = extract_numeric_rows(covariance, "covariance")?;
        let inner = PositionRiskSource::parametric(weights, covariance, compute_incremental)
            .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = pydoc!("finstack_quant.models.factor.risk._report", "PositionRiskSource.historical")]
    #[staticmethod]
    #[pyo3(signature = (pnls, *, scenario_ids=None), text_signature = "(pnls, *, scenario_ids=None)")]
    fn historical(pnls: &Bound<'_, PyAny>, scenario_ids: Option<Vec<String>>) -> PyResult<Self> {
        let pnls = extract_numeric_rows(pnls, "pnls")?;
        let inner = PositionRiskSource::historical(pnls, scenario_ids).map_err(core_to_py)?;
        Ok(Self { inner })
    }
}

#[doc = pydoc!("finstack_quant.models.factor.risk._report", "PositionRiskBudget")]
#[pyclass(
    name = "PositionRiskBudget",
    module = "finstack_quant.models.factor.risk",
    frozen
)]
#[derive(Clone)]
pub(super) struct PyPositionRiskBudget {
    inner: PositionRiskBudget,
}

crate::bindings::macros::serde_repr!(PyPositionRiskBudget, "PositionRiskBudget");
crate::bindings::macros::wire_methods!(
    PyPositionRiskBudget,
    PositionRiskBudget,
    "PositionRiskBudget",
    module = "finstack_quant.models.factor.risk._report"
);

py_getters!(PyPositionRiskBudget("PositionRiskBudget", module = "finstack_quant.models.factor.risk._report") |s| {
    targets -> BTreeMap<String, f64> = s.inner.targets.clone();
    utilization_threshold -> f64 = s.inner.utilization_threshold;
});

#[pymethods]
impl PyPositionRiskBudget {
    #[doc = pydoc!("finstack_quant.models.factor.risk._report", "PositionRiskBudget.__init__")]
    #[new]
    #[pyo3(signature = (targets, *, utilization_threshold))]
    fn new(
        #[pyo3(from_py_with = target_shares)] targets: BTreeMap<String, f64>,
        #[pyo3(from_py_with = real)] utilization_threshold: f64,
    ) -> PyResult<Self> {
        let inner = PositionRiskBudget::new(targets, utilization_threshold).map_err(core_to_py)?;
        Ok(Self { inner })
    }
}

#[doc = pydoc!("finstack_quant.models.factor.risk._report", "PositionRiskRequest")]
#[pyclass(
    name = "PositionRiskRequest",
    module = "finstack_quant.models.factor.risk",
    frozen
)]
pub(super) struct PyPositionRiskRequest {
    inner: PositionRiskRequest,
}

crate::bindings::macros::serde_repr!(PyPositionRiskRequest, "PositionRiskRequest");
crate::bindings::macros::wire_methods!(
    PyPositionRiskRequest,
    PositionRiskRequest,
    "PositionRiskRequest",
    module = "finstack_quant.models.factor.risk._report"
);

py_getters!(PyPositionRiskRequest("PositionRiskRequest", module = "finstack_quant.models.factor.risk._report") |s| {
    position_ids -> Vec<String> = s.inner.position_ids.clone();
    source -> PyPositionRiskSource = PyPositionRiskSource {
        inner: s.inner.source.clone(),
    };
    confidence -> f64 = s.inner.confidence;
    horizon_years -> f64 = s.inner.horizon_years;
    units -> String = s.inner.units.clone();
    budget -> Option<PyPositionRiskBudget> = s
        .inner
        .budget
        .clone()
        .map(|inner| PyPositionRiskBudget { inner });
});

#[pymethods]
impl PyPositionRiskRequest {
    #[doc = pydoc!("finstack_quant.models.factor.risk._report", "PositionRiskRequest.__init__")]
    #[new]
    #[pyo3(signature = (position_ids, source, *, confidence, horizon_years, units, budget=None))]
    fn new(
        position_ids: Vec<String>,
        source: &PyPositionRiskSource,
        #[pyo3(from_py_with = real)] confidence: f64,
        #[pyo3(from_py_with = real)] horizon_years: f64,
        units: String,
        budget: Option<&PyPositionRiskBudget>,
    ) -> PyResult<Self> {
        let inner = PositionRiskRequest::new(
            position_ids,
            source.inner.clone(),
            confidence,
            horizon_years,
            units,
            budget.map(|budget| budget.inner.clone()),
        )
        .map_err(core_to_py)?;
        Ok(Self { inner })
    }
}

#[doc = pydoc!("finstack_quant.models.factor.risk._report", "PositionRiskReport")]
#[pyclass(
    name = "PositionRiskReport",
    module = "finstack_quant.models.factor.risk",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyPositionRiskReport {
    pub(crate) inner: PositionRiskReport,
}

wire_methods!(
    PyPositionRiskReport,
    PositionRiskReport,
    "PositionRiskReport",
    module = "finstack_quant.models.factor.risk._report"
);

py_getters!(PyPositionRiskReport("PositionRiskReport", module = "finstack_quant.models.factor.risk._report") |s| {
    decomposition -> PyPositionRiskDecomposition =
        PyPositionRiskDecomposition::from_inner(s.inner.decomposition.clone());
    horizon_years -> f64 = s.inner.horizon_years;
    units -> String = s.inner.units.clone();
    budget -> Option<PyRiskBudgetResult> =
        s.inner.budget.clone().map(PyRiskBudgetResult::from_inner);
    stress -> Option<PyStressAttribution> =
        s.inner.stress.clone().map(PyStressAttribution::from_inner);
});

crate::bindings::macros::serde_repr!(PyPositionRiskReport, "PositionRiskReport");

#[doc = pydoc!("finstack_quant.models.factor.risk._report", "position_risk_report")]
#[pyfunction]
#[pyo3(signature = (request))]
pub(super) fn position_risk_report(
    py: Python<'_>,
    request: &Bound<'_, PyAny>,
) -> PyResult<PyPositionRiskReport> {
    // Python's JSON encoder stringifies integer dictionary keys. Check IDs
    // before serialization so that 1 cannot silently allocate to "1".
    if let Ok(fields) = request.cast::<PyDict>()
        && let Some(budget) = fields.get_item("budget")?
        && let Ok(budget) = budget.cast::<PyDict>()
        && let Some(targets) = budget.get_item("targets")?
        && let Ok(targets) = targets.cast::<PyDict>()
        && targets
            .iter()
            .any(|(id, _)| !id.is_instance_of::<pyo3::types::PyString>())
    {
        return Err(pyo3::exceptions::PyTypeError::new_err(
            "budget target IDs must be strings",
        ));
    }
    let request = extract_typed_or_serde(
        request,
        "PositionRiskRequest",
        |request: &PyPositionRiskRequest| request.inner.clone(),
    )?;
    let inner = py
        .detach(move || model_risk::position_risk_report(&request))
        .map_err(core_to_py)?;
    Ok(PyPositionRiskReport { inner })
}
