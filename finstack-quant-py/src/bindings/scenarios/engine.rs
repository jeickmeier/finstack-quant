//! Python wrappers for scenario engine application.

use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::tabular_methods;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::{core_to_py, display_to_py, scenarios_to_py};
use finstack_quant_scenarios::{
    ApplicationEnvelope, ApplicationEnvelopeError, ApplicationReport, ApplicationResult,
};
use pyo3::prelude::*;
use pyo3::types::PyAny;

use super::spec::PyScenarioSpec;
use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::extract::extract_boxed_instruments;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport")]
#[pyclass(
    name = "ApplicationReport",
    module = "finstack_quant.scenarios",
    frozen,
    skip_from_py_object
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

#[pymethods]
impl PyApplicationReport {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.warnings")]
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.warnings)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.meta")]
    #[getter]
    fn meta<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .meta
            .as_ref()
            .map(|meta| serde_to_py(py, meta))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.changes")]
    #[getter]
    fn changes<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.changes)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.applied_shocks")]
    #[getter]
    fn applied_shocks<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.applied_shocks)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.time_roll")]
    #[getter]
    fn time_roll<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .time_roll
            .as_ref()
            .map(|roll| serde_to_py(py, roll))
            .transpose()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.to_changes_table")]
    fn to_changes_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_changes_table().map_err(core_to_py)?;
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

crate::bindings::macros::py_getters!(PyApplicationReport |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.operations_applied")]
    operations_applied -> usize = s.inner.operations_applied;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.user_operations")]
    user_operations -> usize = s.inner.user_operations;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.expanded_operations")]
    expanded_operations -> usize = s.inner.expanded_operations;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationReport.warning_count")]
    warning_count -> usize = s.inner.warning_count();
});

crate::bindings::macros::wire_methods!(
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
    frozen,
    skip_from_py_object
)]
pub struct PyApplicationResult {
    inner: ApplicationResult,
}

#[pymethods]
impl PyApplicationResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationResult.instruments")]
    #[getter]
    fn instruments<'py>(&self, py: Python<'py>) -> PyResult<Option<Vec<Bound<'py, PyAny>>>> {
        self.inner
            .instruments
            .as_ref()
            .map(|inventory| {
                finstack_quant_scenarios::instrument_envelopes(inventory)
                    .map_err(display_to_py)?
                    .iter()
                    .map(|envelope| serde_to_py(py, envelope))
                    .collect()
            })
            .transpose()
    }

    fn __repr__(&self) -> String {
        format!(
            "ApplicationResult(operations_applied={}, user_operations={}, expanded_operations={}, warnings={}, model={})",
            self.inner.report.operations_applied,
            self.inner.report.user_operations,
            self.inner.report.expanded_operations,
            self.inner.report.warnings.len(),
            if self.inner.model.is_some() {
                "True"
            } else {
                "False"
            },
        )
    }
}

crate::bindings::macros::py_getters!(PyApplicationResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationResult.market")]
    market -> PyMarketContext = PyMarketContext::from_inner(s.inner.market.clone());
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationResult.model")]
    model -> Option<PyFinancialModelSpec> = s.inner.model.as_ref().map(|inner| PyFinancialModelSpec {
            inner: inner.clone(),
        });
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "ApplicationResult.report")]
    report -> PyApplicationReport = PyApplicationReport::from_inner(s.inner.report.clone());
});

impl PyApplicationResult {
    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| {
            let envelope = ApplicationEnvelope::from_contexts(
                self.inner.report.clone(),
                &self.inner.market,
                self.inner.model.as_ref(),
                self.inner.instruments.as_deref(),
            )?;
            serde_json::to_string(&envelope)
        })
        .map_err(display_to_py)
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        let envelope: ApplicationEnvelope = py
            .detach(|| serde_json::from_str(json))
            .map_err(display_to_py)?;
        let inner = py
            .detach(|| envelope.into_contexts())
            .map_err(|error| match error {
                ApplicationEnvelopeError::Json(error) => display_to_py(error),
                ApplicationEnvelopeError::Instrument(error) => crate::errors::core_to_py(error),
                ApplicationEnvelopeError::Model(error) => crate::errors::contract_to_py(py, error),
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
        PyApplicationReport::from_inner(self.inner.report.clone()).to_arrow_table()
    }
}

tabular_methods!(
    PyApplicationResult,
    "ApplicationResult",
    module = "finstack_quant.scenarios._engine"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._engine", "apply_scenario")]
#[pyfunction]
#[pyo3(signature = (scenario, market, as_of, model=None, instruments=None, config=None))]
fn apply_scenario(
    py: Python<'_>,
    scenario: PyRef<'_, PyScenarioSpec>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    model: Option<PyRef<'_, PyFinancialModelSpec>>,
    instruments: Option<Vec<Bound<'_, PyAny>>>,
    config: Option<PyRef<'_, PyFinstackConfig>>,
) -> PyResult<PyApplicationResult> {
    let spec = scenario.inner.clone();
    let market = market.inner.clone();
    let model = model.map(|model| model.inner.clone());
    let date = crate::bindings::date_utils::py_to_date(as_of)?;
    let instruments = extract_boxed_instruments(instruments)?;
    let config = config.map(|config| config.inner.clone());

    // Release the GIL for scenario application: shifts + re-pricing can run for seconds.
    let inner = py
        .detach(|| {
            finstack_quant_scenarios::apply_scenario(
                &spec,
                market,
                date,
                model,
                instruments,
                config,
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
