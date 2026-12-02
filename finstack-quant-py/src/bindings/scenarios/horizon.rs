//! Python bindings for horizon total return analysis.

use crate::bindings::attribution::{extract_attribution_method, pnl_attribution::PyPnlAttribution};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_instrument;
use crate::bindings::macros::{py_getters, serde_getters, tabular_methods, wire_methods};
use crate::errors::{core_to_py, scenarios_to_py, serde_json_to_py};
use pyo3::prelude::*;

use super::engine::PyApplicationReport;
use super::spec::PyScenarioSpec;
use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::core::market_data::context::PyMarketContext;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "compute_horizon_return")]
#[pyfunction]
#[pyo3(signature = (instrument, market, as_of, scenario, method = None, config = None, calendar_id = None))]
pub(crate) fn compute_horizon_return<'py>(
    instrument: &Bound<'py, PyAny>,
    market: PyRef<'py, PyMarketContext>,
    as_of: &Bound<'py, PyAny>,
    scenario: PyRef<'py, PyScenarioSpec>,
    method: Option<&Bound<'py, PyAny>>,
    config: Option<PyRef<'py, PyFinstackConfig>>,
    calendar_id: Option<&str>,
) -> PyResult<PyHorizonResult> {
    let py = instrument.py();
    use std::sync::Arc;

    let instrument = extract_instrument(instrument)?;
    let market_ctx = &market.inner;
    let date = crate::bindings::date_utils::py_to_date(as_of)?;
    let scenario = &scenario.inner;
    let attribution_method = method
        .filter(|value| !value.is_none())
        .map(|value| extract_attribution_method(value, "attribution method"))
        .transpose()?;
    let config = config.map(|config| config.inner.clone());

    // Run analysis with the GIL released: horizon attribution revalues the
    // instrument multiple times (potentially rayon-parallel) and can run for
    // seconds on large books.
    enum HorizonComputeError {
        Core(finstack_quant_core::Error),
        Scenario(finstack_quant_scenarios::Error),
    }

    let result = py
        .detach(|| {
            let boxed = instrument
                .into_parsed(None, None)
                .map_err(HorizonComputeError::Core)?;
            let instrument: Arc<dyn finstack_quant_valuations::instruments::Instrument> =
                Arc::from(boxed.into_boxed());
            finstack_quant_scenarios::compute_horizon_return(
                &instrument,
                market_ctx,
                date,
                scenario,
                attribution_method,
                config,
                calendar_id,
            )
            .map_err(HorizonComputeError::Scenario)
        })
        .map_err(|error| match error {
            HorizonComputeError::Core(err) => core_to_py(err),
            HorizonComputeError::Scenario(err) => scenarios_to_py(err),
        })?;

    Ok(PyHorizonResult { inner: result })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult")]
#[pyclass(
    name = "HorizonResult",
    module = "finstack_quant.scenarios",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub(crate) struct PyHorizonResult {
    inner: finstack_quant_scenarios::HorizonResult,
}

#[pymethods]
impl PyHorizonResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.factor_contribution")]
    fn factor_contribution(&self, factor: &str) -> PyResult<f64> {
        use finstack_quant_attribution::AttributionFactor;
        let f: AttributionFactor = crate::bindings::extract::parse_label(factor, "factor")?;
        Ok(self.inner.factor_contribution(&f))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.explain")]
    fn explain(&self) -> String {
        self.inner.to_string()
    }

    fn __repr__(&self) -> String {
        format!(
            "HorizonResult(total_return={:.6}, horizon_days={})",
            self.inner.total_return(),
            self.inner
                .horizon_days
                .map_or_else(|| "None".to_string(), |d| d.to_string()),
        )
    }
}

py_getters!(PyHorizonResult("HorizonResult", module = "finstack_quant.scenarios._horizon") |s| {
    attribution -> PyPnlAttribution = PyPnlAttribution {
        inner: s.inner.attribution.clone(),
    };
    initial_value -> f64 = s.inner.initial_value.amount();
    terminal_value -> f64 = s.inner.terminal_value.amount();
    currency -> String = s.inner.initial_value.currency().to_string();
    horizon_days -> Option<i64> = s.inner.horizon_days;
    total_return -> f64 = s.inner.total_return();
    annualized_return -> Option<f64> = s.inner.annualized_return();
    scenario_report -> PyApplicationReport = PyApplicationReport::from_inner(s.inner.scenario_report.clone());
});
serde_getters!(
    PyHorizonResult(
        "HorizonResult",
        module = "finstack_quant.scenarios._horizon"
    ) | s
        | {
            warnings = &s.inner.scenario_report.warnings;
        }
);

impl PyHorizonResult {
    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| serde_json::to_string(&self.inner.report()))
            .map_err(|e| serde_json_to_py(e, "failed to serialize HorizonResult"))
    }

    fn decode_json(_py: Python<'_>, json: &str) -> PyResult<Self> {
        let inner = crate::bindings::json_bridge::deserialize_json_with_context(
            json,
            "invalid HorizonResult JSON",
        )?;
        Ok(Self { inner })
    }
}

wire_methods!(
    PyHorizonResult,
    "HorizonResult",
    module = "finstack_quant.scenarios._horizon",
    encode = encode_json,
    decode = decode_json
);

impl PyHorizonResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyHorizonResult,
    "HorizonResult",
    module = "finstack_quant.scenarios._horizon"
);

/// Register horizon functions on the scenarios submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyHorizonResult>()?;
    m.add_function(pyo3::wrap_pyfunction!(compute_horizon_return, m)?)?;
    Ok(())
}
