//! Python bindings for horizon total return analysis.

use crate::bindings::attribution::pnl_attribution::PyPnlAttribution;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_instrument;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_getters, tabular_methods, wire_methods,
};
use crate::errors::{core_to_py, scenarios_to_py, serde_json_to_py};
use pyo3::prelude::*;

use super::engine::PyApplicationReport;
use super::spec::PyScenarioSpec;
use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::core::market_data::context::PyMarketContext;

// Keep scalar elections and method labels on the native Python path. Only
// structured method options require the general nested-object JSON bridge.
fn extract_controls(
    controls: &Bound<'_, PyAny>,
) -> PyResult<finstack_quant_scenarios::HorizonControls> {
    use pyo3::types::{PyBool, PyDict, PyFloat, PyInt};
    use serde_json::Value;
    let mut fields = serde_json::Map::new();
    for (key, value) in controls.cast::<PyDict>()?.iter() {
        let key = key.extract::<String>()?;
        let wire = if value.is_none() {
            Value::Null
        } else if value.is_instance_of::<PyBool>() {
            Value::Bool(value.extract()?)
        } else if value.is_instance_of::<PyFloat>() || value.is_instance_of::<PyInt>() {
            Value::Number(
                serde_json::Number::from_f64(value.extract()?).ok_or_else(|| {
                    crate::errors::value_error(format!("non-finite HorizonControls.{key}"))
                })?,
            )
        } else {
            crate::bindings::json_bridge::py_to_json_value(value.py(), &value, &key)?
        };
        fields.insert(key, wire);
    }
    serde_json::from_value(Value::Object(fields))
        .map_err(|error| serde_json_to_py(error, "invalid HorizonControls"))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "normalize_horizon_return")]
#[pyfunction]
fn normalize_horizon_return<'py>(
    initial_value: &PyMoney,
    total_pnl: &PyMoney,
    start: &Bound<'py, PyAny>,
    end: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let returns = finstack_quant_scenarios::normalize_horizon_return(
        initial_value.inner,
        total_pnl.inner,
        crate::bindings::date_utils::py_to_date(start)?,
        crate::bindings::date_utils::py_to_date(end)?,
    )
    .map_err(scenarios_to_py)?;
    crate::bindings::json_bridge::serde_to_py(start.py(), &returns)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "compute_horizon_return")]
#[pyfunction]
#[pyo3(signature = (instrument, market, as_of, scenario, controls, config = None))]
pub(crate) fn compute_horizon_return<'py>(
    instrument: &Bound<'py, PyAny>,
    market: PyRef<'py, PyMarketContext>,
    as_of: &Bound<'py, PyAny>,
    scenario: PyRef<'py, PyScenarioSpec>,
    controls: &Bound<'py, PyAny>,
    config: Option<PyRef<'py, PyFinstackConfig>>,
) -> PyResult<PyHorizonResult> {
    let py = instrument.py();
    use std::sync::Arc;

    let instrument = extract_instrument(instrument)?;
    let market_ctx = &market.inner;
    let date = crate::bindings::date_utils::py_to_date(as_of)?;
    let scenario = &scenario.inner;
    let controls = extract_controls(controls)?;
    let config = config.map(|config| config.inner.clone());

    // Run analysis with the GIL released: horizon attribution revalues the
    // instrument multiple times (potentially rayon-parallel) and can run for
    // seconds on large books.
    let result = py
        .detach(|| {
            let boxed = instrument
                .into_parsed(None, None)
                .map_err(finstack_quant_scenarios::Error::from)?;
            let instrument: Arc<dyn finstack_quant_valuations::instruments::Instrument> =
                Arc::from(boxed.into_boxed());
            finstack_quant_scenarios::compute_horizon_return(
                &instrument,
                market_ctx,
                date,
                scenario,
                controls,
                config,
            )
        })
        .map_err(scenarios_to_py)?;

    Ok(PyHorizonResult { inner: result })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult")]
#[pyclass(name = "HorizonResult", module = "finstack_quant.scenarios", frozen)]
#[derive(Clone)]
pub(crate) struct PyHorizonResult {
    inner: finstack_quant_scenarios::HorizonResult,
}

#[pymethods]
impl PyHorizonResult {
    // json_default uses to_dict for nested inputs. The canonical Rust wire
    // excludes the presentation summary that to_json exports via report().
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.to_dict")]
    fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.factor_contribution")]
    fn factor_contribution(&self, factor: &str) -> PyResult<Option<f64>> {
        use finstack_quant_attribution::AttributionFactor;
        let f: AttributionFactor = crate::bindings::extract::parse_label(factor, "factor")?;
        Ok(self.inner.factor_contribution(&f))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.compare")]
    #[staticmethod]
    #[pyo3(text_signature = "(results)")]
    fn compare(results: Vec<PyRef<'_, Self>>) -> PyResult<PyArrowTable> {
        let table = finstack_quant_scenarios::HorizonResult::compare(
            results.iter().map(|result| &result.inner),
        )
        .map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonResult.explain")]
    fn explain(&self) -> String {
        self.inner.to_string()
    }

    fn __repr__(&self) -> String {
        format!(
            "HorizonResult(total_return={}, horizon_days={})",
            self.inner
                .total_return()
                .map_or_else(|| "None".to_string(), |rate| format!("{rate:.6}")),
            self.inner
                .get_horizon_days()
                .map_or_else(|| "None".to_string(), |d| d.to_string()),
        )
    }
}

py_getters!(PyHorizonResult("HorizonResult", module = "finstack_quant.scenarios._horizon") |s| {
    attribution -> PyPnlAttribution = PyPnlAttribution {
        inner: s.inner.get_attribution().clone(),
    };
    initial_value -> f64 = s.inner.get_initial_value().amount();
    terminal_value -> f64 = s.inner.get_terminal_value().amount();
    currency -> String = s.inner.get_initial_value().currency().to_string();
    horizon_days -> Option<i64> = s.inner.get_horizon_days();
    total_return -> Option<f64> = s.inner.total_return();
    annualized_return -> Option<f64> = s.inner.annualized_return();
    scenario_report -> PyApplicationReport = PyApplicationReport::from_inner(s.inner.get_scenario_report().clone());
});
serde_getters!(
    PyHorizonResult(
        "HorizonResult",
        module = "finstack_quant.scenarios._horizon"
    ) | s
        | {
            warnings = &s.inner.get_scenario_report().warnings;
            controls = s.inner.get_controls();
            settlement_cash = &s.inner.get_settlement_cash();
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

plot_accessor!(
    PyHorizonResult,
    "HorizonResult",
    module = "finstack_quant.scenarios._horizon"
);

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

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "HorizonBreakeven")]
#[pyclass(name = "HorizonBreakeven", module = "finstack_quant.scenarios", frozen)]
pub(crate) struct PyHorizonBreakeven {
    inner: finstack_quant_scenarios::HorizonBreakeven,
}

py_getters!(PyHorizonBreakeven("HorizonBreakeven", module = "finstack_quant.scenarios._horizon") |s| {
    shift_bp -> f64 = s.inner.get_shift_bp();
    result -> PyHorizonResult = PyHorizonResult {
        inner: s.inner.get_result().clone(),
    };
});

#[pymethods]
impl PyHorizonBreakeven {
    fn __repr__(&self) -> String {
        format!(
            "HorizonBreakeven(shift_bp={:.6})",
            self.inner.get_shift_bp()
        )
    }
}

wire_methods!(
    PyHorizonBreakeven,
    finstack_quant_scenarios::HorizonBreakeven,
    "HorizonBreakeven",
    module = "finstack_quant.scenarios._horizon"
);

impl PyHorizonBreakeven {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyHorizonBreakeven,
    "HorizonBreakeven",
    module = "finstack_quant.scenarios._horizon"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.scenarios._horizon", "horizon_breakeven")]
#[pyfunction]
#[pyo3(signature = (instrument, market, as_of, scenario, shift, controls, config = None))]
pub(crate) fn horizon_breakeven<'py>(
    instrument: &Bound<'py, PyAny>,
    market: PyRef<'py, PyMarketContext>,
    as_of: &Bound<'py, PyAny>,
    scenario: PyRef<'py, PyScenarioSpec>,
    shift: PyRef<'py, super::operation_spec::PyOperationSpec>,
    controls: &Bound<'py, PyAny>,
    config: Option<PyRef<'py, PyFinstackConfig>>,
) -> PyResult<PyHorizonBreakeven> {
    let py = instrument.py();
    let instrument = extract_instrument(instrument)?;
    let date = crate::bindings::date_utils::py_to_date(as_of)?;
    let controls = extract_controls(controls)?;
    let config = config.map(|config| config.inner.clone());
    let (market, scenario, shift) = (&market.inner, &scenario.inner, &shift.inner);
    py.detach(|| {
        let boxed = instrument
            .into_parsed(None, None)
            .map_err(finstack_quant_scenarios::Error::from)?;
        let instrument: std::sync::Arc<dyn finstack_quant_valuations::instruments::Instrument> =
            std::sync::Arc::from(boxed.into_boxed());
        finstack_quant_scenarios::horizon_breakeven(
            &instrument,
            market,
            date,
            scenario,
            shift,
            controls,
            config,
        )
    })
    .map(|inner| PyHorizonBreakeven { inner })
    .map_err(scenarios_to_py)
}

/// Register horizon functions on the scenarios submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyHorizonResult>()?;
    m.add_class::<PyHorizonBreakeven>()?;
    m.add_function(pyo3::wrap_pyfunction!(compute_horizon_return, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(normalize_horizon_return, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(horizon_breakeven, m)?)?;
    Ok(())
}
