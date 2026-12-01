//! Python bindings for horizon total return analysis.

use crate::bindings::attribution::{extract_attribution_method, pnl_attribution::PyPnlAttribution};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_instrument;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::tabular_methods;
use crate::errors::{core_to_py, display_to_py, scenarios_to_py};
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

    let boxed = extract_instrument(instrument)?
        .into_parsed(None, None)
        .map_err(core_to_py)?;
    let instrument: Arc<dyn finstack_quant_valuations::instruments::Instrument> =
        Arc::from(boxed.into_boxed());

    // Owned copy so the compute can run without the GIL.
    let market_ctx = market.inner.clone();
    let date = crate::bindings::date_utils::py_to_date(as_of)?;
    let scenario = scenario.inner.clone();
    let attribution_method = method
        .filter(|value| !value.is_none())
        .map(|value| extract_attribution_method(value, "attribution method"))
        .transpose()?;
    let config = config.map(|config| config.inner.clone());

    // Run analysis with the GIL released: horizon attribution revalues the
    // instrument multiple times (potentially rayon-parallel) and can run for
    // seconds on large books.
    let result = py
        .detach(|| {
            finstack_quant_scenarios::compute_horizon_return(
                &instrument,
                &market_ctx,
                date,
                &scenario,
                attribution_method,
                config,
                calendar_id,
            )
        })
        .map_err(scenarios_to_py)?;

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
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.warnings")]
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.scenario_report.warnings)
    }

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

crate::bindings::macros::py_getters!(PyHorizonResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.attribution")]
    attribution -> PyPnlAttribution = PyPnlAttribution {
            inner: s.inner.attribution.clone(),
        };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.initial_value")]
    initial_value -> f64 = s.inner.initial_value.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.terminal_value")]
    terminal_value -> f64 = s.inner.terminal_value.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.currency")]
    currency -> String = s.inner.initial_value.currency().to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.horizon_days")]
    horizon_days -> Option<i64> = s.inner.horizon_days;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.total_return")]
    total_return -> f64 = s.inner.total_return();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.annualized_return")]
    annualized_return -> Option<f64> = s.inner.annualized_return();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.scenario_report")]
    scenario_report -> PyApplicationReport = PyApplicationReport::from_inner(s.inner.scenario_report.clone());
});

impl PyHorizonResult {
    fn encode_json(&self, py: Python<'_>) -> PyResult<String> {
        py.detach(|| serde_json::to_string(&self.inner.report()))
            .map_err(display_to_py)
    }

    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        let inner = py
            .detach(|| serde_json::from_str(json))
            .map_err(display_to_py)?;
        Ok(Self { inner })
    }
}

crate::bindings::macros::wire_methods!(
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
