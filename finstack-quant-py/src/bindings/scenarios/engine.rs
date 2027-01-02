//! Python wrappers for scenario engine application.

use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, tabular_methods, wire_methods,
};
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::{core_to_py, display_to_py, scenarios_to_py, serde_json_to_py};
use finstack_quant_scenarios::{ApplicationEnvelopeError, ApplicationReport, ApplicationResult};
use pyo3::prelude::*;
use pyo3::types::PyAny;

use super::spec::PyScenarioSpec;
use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::extract::extract_boxed_instruments;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport")]
#[pyclass(
    name = "ApplicationReport",
    module = "finstack_quant.scenarios",
    frozen
)]
#[derive(Clone)]
pub struct PyApplicationReport {
    pub(crate) inner: ApplicationReport,
}

impl PyApplicationReport {
    pub(crate) fn from_inner(inner: ApplicationReport) -> Self {
        Self { inner }
    }

    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

py_getters!(PyApplicationReport("ApplicationReport", module = "finstack_quant.scenarios._engine") |s| {
    scenario_id -> String = s.inner.scenario_id.clone();
    changed_actions -> usize = s.inner.changed_actions;
    unchanged_actions -> usize = s.inner.unchanged_actions;
    changed_effects -> usize = s.inner.changed_effects;
    operations_applied -> usize = s.inner.operations_applied;
    user_operations -> usize = s.inner.user_operations;
    expanded_operations -> usize = s.inner.expanded_operations;
    warning_count -> usize = s.inner.warning_count();
});
serde_getters!(
    PyApplicationReport(
        "ApplicationReport",
        module = "finstack_quant.scenarios._engine"
    ) | s
        | {
            actions = &s.inner.actions;
            statements = &s.inner.statements;
            warnings = &s.inner.warnings;
            meta = &s.inner.meta;
            changes = &s.inner.changes;
            applied_shocks = &s.inner.applied_shocks;
            template_lineage = &s.inner.template_lineage;
            hierarchy_selections = &s.inner.hierarchy_selections;
            time_roll = &s.inner.time_roll;
        }
);

#[pymethods]
impl PyApplicationReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.to_changes_table")]
    fn to_changes_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_changes_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.to_shocks_table")]
    fn to_shocks_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_shocks_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.to_warnings_table")]
    fn to_warnings_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_warnings_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.to_carry_table")]
    fn to_carry_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_carry_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.effective_as_of")]
    #[pyo3(text_signature = "($self, as_of)")]
    fn effective_as_of<'py>(
        &self,
        py: Python<'py>,
        as_of: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let as_of = crate::bindings::date_utils::py_to_date(as_of)?;
        crate::bindings::date_utils::date_to_py(py, self.inner.effective_as_of(as_of))
    }

    fn __repr__(&self) -> String {
        format!(
            "ApplicationReport(operations_applied={}, user_operations={}, expanded_operations={}, warnings={})",
            self.inner.operations_applied,
            self.inner.user_operations,
            self.inner.expanded_operations,
            self.inner.warnings.len(),
        )
    }
}

wire_methods!(
    PyApplicationReport,
    ApplicationReport,
    "ApplicationReport",
    module = "finstack_quant.scenarios._engine"
);

tabular_methods!(
    PyApplicationReport,
    "ApplicationReport",
    module = "finstack_quant.scenarios._engine"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationResult")]
#[pyclass(
    name = "ApplicationResult",
    module = "finstack_quant.scenarios",
    frozen
)]
pub struct PyApplicationResult {
    inner: ApplicationResult,
}

py_getters!(PyApplicationResult("ApplicationResult", module = "finstack_quant.scenarios._engine") |s| {
    market -> PyMarketContext = PyMarketContext::from_inner(s.inner.market.clone());
    model -> Option<PyFinancialModelSpec> = s.inner.model.as_ref().map(|inner| PyFinancialModelSpec {
        inner: inner.clone(),
    });
    report -> PyApplicationReport = PyApplicationReport::from_inner(s.inner.report.clone());
});
py_py_getters!(PyApplicationResult("ApplicationResult", module = "finstack_quant.scenarios._engine") |s, py, 'py| {
    instruments -> PyResult<Option<Vec<Bound<'py, PyAny>>>> = s
        .inner
        .instruments
        .as_ref()
        .map(|inventory| {
            finstack_quant_valuations::instruments::json_loader::instrument_envelopes(inventory)
                .map_err(display_to_py)?
                .iter()
                .map(|envelope| serde_to_py(py, envelope))
                .collect()
        })
        .transpose();
});

#[pymethods]
impl PyApplicationResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationResult.replay")]
    fn replay(&self, py: Python<'_>, build_id: &str) -> PyResult<Self> {
        py.detach(|| self.inner.replay(build_id))
            .map(|inner| Self { inner })
            .map_err(scenarios_to_py)
    }

    fn __repr__(&self) -> String {
        format!(
            "ApplicationResult(operations_applied={}, user_operations={}, expanded_operations={}, warnings={}, model={})",
            self.inner.report.operations_applied,
            self.inner.report.user_operations,
            self.inner.report.expanded_operations,
            self.inner.report.warnings.len(),
            crate::bindings::repr_support::py_bool(self.inner.model.is_some()),
        )
    }
}

impl PyApplicationResult {
    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| serde_json::to_string(self.inner.to_envelope()))
            .map_err(|err| serde_json_to_py(err, "failed to serialize ApplicationResult"))
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        let inner =
            py.detach(|| ApplicationResult::from_json(json))
                .map_err(|error| match error {
                    ApplicationEnvelopeError::Evidence(error) => scenarios_to_py(error),
                    ApplicationEnvelopeError::Json(error) => {
                        serde_json_to_py(error, "invalid ApplicationResult JSON")
                    }
                    ApplicationEnvelopeError::Instrument(error) => crate::errors::core_to_py(error),
                    ApplicationEnvelopeError::Model(error) => {
                        crate::errors::contract_to_py(py, error)
                    }
                })?;
        Ok(Self { inner })
    }
}

crate::bindings::macros::wire_methods!(
    PyApplicationResult,
    "ApplicationResult",
    module = "finstack_quant.scenarios._engine",
    encode = encode_json,
    decode = decode_json
);

impl PyApplicationResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.report.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyApplicationResult,
    "ApplicationResult",
    module = "finstack_quant.scenarios._engine"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "apply_scenario")]
#[pyfunction]
#[pyo3(signature = (scenario, market, as_of, model=None, instruments=None, config=None, options=None))]
fn apply_scenario(
    scenario: PyRef<'_, PyScenarioSpec>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    model: Option<PyRef<'_, PyFinancialModelSpec>>,
    instruments: Option<Vec<Bound<'_, PyAny>>>,
    config: Option<PyRef<'_, PyFinstackConfig>>,
    options: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyApplicationResult> {
    let py = scenario.py();
    let options = crate::bindings::json_bridge::opt_py_to_serde(py, options, "ScenarioOptions")?;
    let spec = &scenario.inner;
    let market = market.inner.clone();
    let model = model.map(|model| model.inner.clone());
    let date = crate::bindings::date_utils::py_to_date(as_of)?;
    let instruments = extract_boxed_instruments(instruments)?;
    let config = config.map(|config| config.inner.clone());

    // Release the GIL for scenario application: shifts + re-pricing can run for seconds.
    let inner = py
        .detach(|| {
            finstack_quant_scenarios::apply_scenario(
                spec,
                market,
                date,
                model,
                instruments,
                config,
                options,
            )
        })
        .map_err(scenarios_to_py)?;
    Ok(PyApplicationResult { inner })
}

/// Register engine functions.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyApplicationReport>()?;
    m.add_class::<PyApplicationResult>()?;
    m.add_function(pyo3::wrap_pyfunction!(apply_scenario, m)?)?;
    Ok(())
}
