use super::contributions::PyPositionRiskDecomposition;
use crate::bindings::dataframe_utils::{real, reals};
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_factor::risk::{self as model_risk, PositionBudgetEntry, RiskBudgetResult};
use pyo3::prelude::*;
use pyo3::types::PyDict;
use std::collections::BTreeMap;

/// Read numeric shares without stringifying keys or coercing booleans.
///
/// # Arguments
///
/// * `obj` - Python dictionary keyed by exact string position IDs with real
///   decimal share values. The Rust risk engine validates values and coverage.
pub(super) fn target_shares(obj: &Bound<'_, PyAny>) -> PyResult<BTreeMap<String, f64>> {
    obj.cast::<PyDict>()?
        .iter()
        .map(|(id, share)| Ok((id.extract()?, real(&share)?)))
        .collect()
}

#[doc = pydoc!("finstack_quant.models.factor.risk._budget", "PositionBudgetEntry")]
#[pyclass(
    name = "PositionBudgetEntry",
    module = "finstack_quant.models.factor.risk",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyPositionBudgetEntry {
    pub(crate) inner: PositionBudgetEntry,
}

impl PyPositionBudgetEntry {
    fn from_inner(inner: PositionBudgetEntry) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyPositionBudgetEntry,
    PositionBudgetEntry,
    "PositionBudgetEntry",
    module = "finstack_quant.models.factor.risk._budget"
);

py_getters!(PyPositionBudgetEntry("PositionBudgetEntry", module = "finstack_quant.models.factor.risk._budget") |s| {
    position_id -> String = s.inner.position_id.as_str().to_owned();
    target_var_share -> f64 = s.inner.target_var_share;
    actual_component_var -> f64 = s.inner.actual_component_var;
    target_component_var -> f64 = s.inner.target_component_var;
    utilization -> f64 = s.inner.utilization;
    excess -> f64 = s.inner.excess;
    breach -> bool = s.inner.breach;
});

serde_repr!(PyPositionBudgetEntry, "PositionBudgetEntry");

tabular_methods!(
    PyPositionBudgetEntry,
    "PositionBudgetEntry",
    module = "finstack_quant.models.factor.risk._budget",
    table = to_table
);

#[doc = pydoc!("finstack_quant.models.factor.risk._budget", "RiskBudgetResult")]
#[pyclass(
    name = "RiskBudgetResult",
    module = "finstack_quant.models.factor.risk",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyRiskBudgetResult {
    pub(crate) inner: RiskBudgetResult,
}

impl PyRiskBudgetResult {
    pub(super) fn from_inner(inner: RiskBudgetResult) -> Self {
        Self { inner }
    }
}

plot_accessor!(
    PyRiskBudgetResult,
    "RiskBudgetResult",
    module = "finstack_quant.models.factor.risk._budget"
);

wire_methods!(
    PyRiskBudgetResult,
    RiskBudgetResult,
    "RiskBudgetResult",
    module = "finstack_quant.models.factor.risk._budget"
);

py_getters!(PyRiskBudgetResult("RiskBudgetResult", module = "finstack_quant.models.factor.risk._budget") |s| {
    portfolio_var -> f64 = s.inner.portfolio_var;
    total_overbudget -> f64 = s.inner.total_overbudget;
    has_breach -> bool = s.inner.has_breach;
    utilization_threshold -> f64 = s.inner.utilization_threshold;
    positions -> Vec<PyPositionBudgetEntry> = s
        .inner
        .positions
        .iter()
        .cloned()
        .map(PyPositionBudgetEntry::from_inner)
        .collect();
});

serde_repr!(PyRiskBudgetResult, "RiskBudgetResult");

tabular_methods!(
    PyRiskBudgetResult,
    "RiskBudgetResult",
    module = "finstack_quant.models.factor.risk._budget",
    table = to_table
);

#[doc = pydoc!("finstack_quant.models.factor.risk._budget", "evaluate_risk_budget")]
#[pyfunction]
pub(super) fn evaluate_risk_budget(
    py: Python<'_>,
    position_ids: Vec<String>,
    #[pyo3(from_py_with = reals)] actual_var: Vec<f64>,
    #[pyo3(from_py_with = reals)] target_var_share: Vec<f64>,
    #[pyo3(from_py_with = real)] portfolio_var: f64,
    #[pyo3(from_py_with = real)] utilization_threshold: f64,
) -> PyResult<PyRiskBudgetResult> {
    let result = py
        .detach(move || {
            model_risk::evaluate_risk_budget(
                position_ids,
                &actual_var,
                &target_var_share,
                portfolio_var,
                utilization_threshold,
            )
        })
        .map_err(core_to_py)?;

    Ok(PyRiskBudgetResult::from_inner(result))
}

#[doc = pydoc!("finstack_quant.models.factor.risk._budget", "evaluate_risk_budget_from_decomposition")]
#[pyfunction]
#[pyo3(signature = (decomp, target_var_share, utilization_threshold))]
pub(super) fn evaluate_risk_budget_from_decomposition(
    decomp: &PyPositionRiskDecomposition,
    #[pyo3(from_py_with = target_shares)] target_var_share: BTreeMap<String, f64>,
    #[pyo3(from_py_with = real)] utilization_threshold: f64,
) -> PyResult<PyRiskBudgetResult> {
    model_risk::evaluate_risk_budget_from_decomposition(
        &decomp.inner,
        &target_var_share,
        utilization_threshold,
    )
    .map(PyRiskBudgetResult::from_inner)
    .map_err(core_to_py)
}
