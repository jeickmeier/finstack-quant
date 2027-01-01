use super::functions::extract_pnl_input;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_factor::risk::{
    self as model_risk, StressAttribution, StressPositionEntry, TailScenarioBreakdown,
};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.models.factor.risk._stress", "StressPositionEntry")]
#[pyclass(
    name = "StressPositionEntry",
    module = "finstack_quant.models.factor.risk",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyStressPositionEntry {
    pub(crate) inner: StressPositionEntry,
}

impl PyStressPositionEntry {
    fn from_inner(inner: StressPositionEntry) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyStressPositionEntry,
    StressPositionEntry,
    "StressPositionEntry",
    module = "finstack_quant.models.factor.risk._stress"
);

py_getters!(PyStressPositionEntry("StressPositionEntry", module = "finstack_quant.models.factor.risk._stress") |s| {
    position_id -> String = s.inner.position_id.as_str().to_owned();
    avg_tail_pnl -> f64 = s.inner.avg_tail_pnl;
    tail_loss_share -> Option<f64> = s.inner.tail_loss_share;
    worst_scenario_pnl -> f64 = s.inner.worst_scenario_pnl;
});

serde_repr!(PyStressPositionEntry, "StressPositionEntry");

tabular_methods!(
    PyStressPositionEntry,
    "StressPositionEntry",
    module = "finstack_quant.models.factor.risk._stress",
    table = to_table
);

#[doc = pydoc!("finstack_quant.models.factor.risk._stress", "TailScenarioBreakdown")]
#[pyclass(
    name = "TailScenarioBreakdown",
    module = "finstack_quant.models.factor.risk",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyTailScenarioBreakdown {
    pub(crate) inner: TailScenarioBreakdown,
}

wire_methods!(
    PyTailScenarioBreakdown,
    TailScenarioBreakdown,
    "TailScenarioBreakdown",
    module = "finstack_quant.models.factor.risk._stress"
);

py_getters!(PyTailScenarioBreakdown("TailScenarioBreakdown", module = "finstack_quant.models.factor.risk._stress") |s| {
    weight -> f64 = s.inner.weight;
    scenario_index -> usize = s.inner.scenario_index;
    scenario_id -> Option<String> = s.inner.scenario_id.clone();
    portfolio_pnl -> f64 = s.inner.portfolio_pnl;
    position_pnls -> Vec<f64> = s.inner.position_pnls.clone();
    position_ids -> Option<Vec<String>> = s.inner.get_position_ids().map(|ids| ids.to_vec());
});

serde_repr!(PyTailScenarioBreakdown, "TailScenarioBreakdown");

tabular_methods!(
    PyTailScenarioBreakdown,
    "TailScenarioBreakdown",
    module = "finstack_quant.models.factor.risk._stress",
    builder = to_arrow_table_with_ids,
    arg = (position_ids: Option<Vec<String>> = None)
);

impl PyTailScenarioBreakdown {
    fn to_arrow_table_with_ids(&self, position_ids: Option<Vec<String>>) -> PyResult<PyArrowTable> {
        let table = self
            .inner
            .to_table(position_ids.as_deref())
            .map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

#[doc = pydoc!("finstack_quant.models.factor.risk._stress", "StressAttribution")]
#[pyclass(
    name = "StressAttribution",
    module = "finstack_quant.models.factor.risk",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub(super) struct PyStressAttribution {
    pub(crate) inner: StressAttribution,
}

impl PyStressAttribution {
    pub(super) fn from_inner(inner: StressAttribution) -> Self {
        Self { inner }
    }
}

plot_accessor!(
    PyStressAttribution,
    "StressAttribution",
    module = "finstack_quant.models.factor.risk._stress"
);

wire_methods!(
    PyStressAttribution,
    StressAttribution,
    "StressAttribution",
    module = "finstack_quant.models.factor.risk._stress"
);

py_getters!(PyStressAttribution("StressAttribution", module = "finstack_quant.models.factor.risk._stress") |s| {
    n_scenarios -> usize = s.inner.n_scenarios;
    confidence -> f64 = s.inner.confidence;
    portfolio_tail_mean -> f64 = s.inner.portfolio_tail_mean;
    var_threshold -> f64 = s.inner.var_threshold;
    tail_mass -> f64 = s.inner.tail_mass;
    n_tail_scenarios -> usize = s.inner.n_tail_scenarios;
    position_ids -> Vec<String> = s
        .inner
        .position_ids
        .iter()
        .map(|id| id.as_str().to_owned())
        .collect();
    position_contributions -> Vec<PyStressPositionEntry> = s
        .inner
        .position_contributions
        .iter()
        .cloned()
        .map(PyStressPositionEntry::from_inner)
        .collect();
    tail_scenarios -> Vec<PyTailScenarioBreakdown> = s
        .inner
        .tail_scenarios_with_position_ids()
        .into_iter()
        .map(|inner| PyTailScenarioBreakdown { inner })
        .collect();
});

serde_repr!(PyStressAttribution, "StressAttribution");

#[pymethods]
impl PyStressAttribution {
    #[doc = pydoc!("finstack_quant.models.factor.risk._stress", "StressAttribution.to_scenario_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_scenario_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_scenario_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyStressAttribution,
    "StressAttribution",
    module = "finstack_quant.models.factor.risk._stress",
    table = to_table
);

#[doc = pydoc!("finstack_quant.models.factor.risk._stress", "build_stress_attribution")]
#[pyfunction]
#[pyo3(signature = (position_ids, position_pnls, confidence))]
pub(super) fn build_stress_attribution(
    py: Python<'_>,
    position_ids: Option<Vec<String>>,
    position_pnls: &Bound<'_, PyAny>,
    confidence: f64,
) -> PyResult<PyStressAttribution> {
    let (position_ids, position_pnls) = extract_pnl_input(py, position_ids, position_pnls)?;
    let n_positions = position_ids.len();
    let n_scenarios = position_pnls.n_scenarios();
    let result = py
        .detach(move || {
            let flat = position_pnls.into_scenario_major(n_positions);
            model_risk::build_stress_attribution(&position_ids, &flat, n_scenarios, confidence)
        })
        .map_err(core_to_py)?;
    Ok(PyStressAttribution::from_inner(result))
}
