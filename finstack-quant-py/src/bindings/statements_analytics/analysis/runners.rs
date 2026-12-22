//! Sensitivity, variance, scenario, backtest, and goal-seek Python runners.

use super::{
    PyBridgeChart, PyScenarioDiff, PyScenarioResults, PyScenarioSet, PySensitivityConfig,
    PySensitivityResult, PyTornadoEntry, PyVarianceConfig, PyVarianceReport,
};
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyLabeledSeries;
use crate::bindings::macros::{py_getters, py_py_getters, serde_getters, serde_repr, wire_methods};
use crate::bindings::statements::evaluator::PyStatementResult;
use crate::bindings::statements::parse_period_id;
use crate::bindings::statements::types::PyFinancialModelSpec;
use crate::errors::statements_to_py;
use finstack_quant_statements_analytics::analysis::{self, ForecastMetrics, GoalSeekResult};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.runners", "run_sensitivity")]
#[pyfunction]
#[pyo3(signature = (model, config, market=None, as_of=None, observation_cutoff=None))]
pub(super) fn run_sensitivity(
    py: Python<'_>,
    model: PyRef<'_, PyFinancialModelSpec>,
    config: PyRef<'_, PySensitivityConfig>,
    market: Option<PyRef<'_, PyMarketContext>>,
    as_of: Option<&Bound<'_, PyAny>>,
    observation_cutoff: Option<&Bound<'_, PyAny>>,
) -> PyResult<PySensitivityResult> {
    let as_of = crate::bindings::date_utils::opt_py_to_date(as_of)?;
    let cutoff = observation_cutoff
        .map(crate::bindings::statements::evaluator::extract_observation_cutoff)
        .transpose()?;
    let model = &model.inner;
    let config = &config.inner;
    let market = market.as_ref().map(|market| &market.inner);
    py.detach(move || {
        let inner = finstack_quant_statements_analytics::analysis::run_sensitivity(
            model, config, market, as_of, cutoff,
        )
        .map_err(statements_to_py)?;
        Ok(PySensitivityResult { inner })
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.runners", "generate_tornado_entries")]
#[pyfunction]
#[pyo3(text_signature = "(result, metric_node, period)")]
pub(super) fn generate_tornado_entries(
    py: Python<'_>,
    result: PyRef<'_, PySensitivityResult>,
    metric_node: &str,
    period: &str,
) -> PyResult<Option<Vec<PyTornadoEntry>>> {
    let result = &result.inner;
    let period_id = parse_period_id(period)?;
    let entries = py
        .detach(|| analysis::generate_tornado_entries(result, metric_node, period_id))
        .map_err(statements_to_py)?;
    Ok(entries.map(|entries| {
        entries
            .into_iter()
            .map(PyTornadoEntry::from_inner)
            .collect()
    }))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.runners", "run_variance")]
#[pyfunction]
pub(super) fn run_variance(
    py: Python<'_>,
    base: PyRef<'_, PyStatementResult>,
    comparison: PyRef<'_, PyStatementResult>,
    config: PyRef<'_, PyVarianceConfig>,
) -> PyResult<PyVarianceReport> {
    let base = &base.inner;
    let comparison = &comparison.inner;
    let config = &config.inner;
    py.detach(move || {
        let inner =
            finstack_quant_statements_analytics::analysis::run_variance(base, comparison, config)
                .map_err(statements_to_py)?;
        Ok(PyVarianceReport { inner })
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.runners", "evaluate_scenario_set")]
#[pyfunction]
#[pyo3(signature = (model, scenario_set, market=None, as_of=None, observation_cutoff=None))]
pub(super) fn evaluate_scenario_set(
    py: Python<'_>,
    model: PyRef<'_, PyFinancialModelSpec>,
    scenario_set: PyRef<'_, PyScenarioSet>,
    market: Option<PyRef<'_, PyMarketContext>>,
    as_of: Option<&Bound<'_, PyAny>>,
    observation_cutoff: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyScenarioResults> {
    let as_of = crate::bindings::date_utils::opt_py_to_date(as_of)?;
    let cutoff = observation_cutoff
        .map(crate::bindings::statements::evaluator::extract_observation_cutoff)
        .transpose()?;
    let model = &model.inner;
    let scenario_set = &scenario_set.inner;
    let market = market.as_ref().map(|market| &market.inner);
    let inner = py
        .detach(|| analysis::evaluate_scenario_set(model, scenario_set, market, as_of, cutoff))
        .map_err(statements_to_py)?;
    Ok(PyScenarioResults { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.runners", "scenario_diff")]
#[pyfunction]
#[pyo3(text_signature = "(results, baseline, comparison, metrics, periods)")]
pub(super) fn scenario_diff(
    py: Python<'_>,
    results: PyRef<'_, PyScenarioResults>,
    baseline: &str,
    comparison: &str,
    metrics: Vec<String>,
    periods: Vec<String>,
) -> PyResult<PyScenarioDiff> {
    let results = &results.inner;
    let periods = periods
        .iter()
        .map(|period| parse_period_id(period))
        .collect::<PyResult<Vec<_>>>()?;
    py.detach(move || {
        let inner = analysis::scenario_diff(results, baseline, comparison, &metrics, &periods)
            .map_err(statements_to_py)?;
        Ok(PyScenarioDiff { inner })
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.runners", "variance_bridge")]
#[pyfunction]
#[pyo3(
    text_signature = "(base, comparison, target_metric, period, drivers, baseline_label, comparison_label)"
)]
pub(super) fn variance_bridge(
    base: PyRef<'_, PyStatementResult>,
    comparison: PyRef<'_, PyStatementResult>,
    target_metric: &str,
    period: &str,
    drivers: Vec<String>,
    baseline_label: &str,
    comparison_label: &str,
) -> PyResult<PyBridgeChart> {
    let py = base.py();
    let base = &base.inner;
    let comparison = &comparison.inner;
    let period = parse_period_id(period)?;
    py.detach(|| {
        let driver_refs: Vec<&str> = drivers.iter().map(String::as_str).collect();
        let inner = analysis::variance_bridge(
            base,
            comparison,
            target_metric,
            period,
            &driver_refs,
            baseline_label,
            comparison_label,
        )
        .map_err(statements_to_py)?;
        Ok(PyBridgeChart { inner })
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.runners", "ForecastMetrics")]
#[pyclass(
    name = "ForecastMetrics",
    module = "finstack_quant.statements_analytics",
    eq,
    frozen,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyForecastMetrics {
    pub(crate) inner: ForecastMetrics,
}

serde_repr!(PyForecastMetrics, "ForecastMetrics", field_order);

#[pymethods]
impl PyForecastMetrics {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.runners", "ForecastMetrics.summary")]
    fn summary(&self) -> String {
        self.inner.summary()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.runners", "ForecastMetrics.to_series")]
    fn to_series(&self) -> PyResult<PyLabeledSeries> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyLabeledSeries::from_envelope(&table)
    }
}

py_getters!(PyForecastMetrics("ForecastMetrics", module = "finstack_quant.statements_analytics._analysis.runners") |s| {
    mae -> f64 = s.inner.mae;
    mape -> Option<f64> = s.inner.mape;
    mape_effective_n -> usize = s.inner.mape_effective_n;
    smape -> Option<f64> = s.inner.smape;
    rmse -> f64 = s.inner.rmse;
    n -> usize = s.inner.n;
});

wire_methods!(
    PyForecastMetrics,
    ForecastMetrics,
    "ForecastMetrics",
    module = "finstack_quant.statements_analytics._analysis.runners"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.runners", "backtest_forecast")]
#[pyfunction]
#[pyo3(text_signature = "(actual, forecast)")]
pub(super) fn backtest_forecast(
    py: Python<'_>,
    actual: Vec<f64>,
    forecast: Vec<f64>,
) -> PyResult<PyForecastMetrics> {
    let inner = py
        .detach(|| analysis::backtest_forecast(&actual, &forecast))
        .map_err(statements_to_py)?;
    Ok(PyForecastMetrics { inner })
}

#[pyclass(
    name = "GoalSeekSpec",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.runners", "GoalSeekSpec")]
#[derive(Clone)]
pub(super) struct PyGoalSeekSpec {
    inner: finstack_quant_statements_analytics::analysis::GoalSeekSpec,
}

serde_repr!(PyGoalSeekSpec, "GoalSeekSpec");

#[pymethods]
impl PyGoalSeekSpec {
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, driver, target, target_value, target_tolerance, driver_tolerance, max_iterations, search, as_of, observed_through, update_model)"
    )]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.runners", "GoalSeekSpec.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: finstack_quant_statements_analytics::analysis::GoalSeekSpec =
            crate::bindings::json_bridge::fields_from_py(py, fields, "GoalSeekSpec")?;
        inner.validate().map_err(statements_to_py)?;
        Ok(Self { inner })
    }
}

py_getters!(PyGoalSeekSpec("GoalSeekSpec", module = "finstack_quant.statements_analytics._analysis.runners") |s| {
    driver_tolerance -> f64 = s.inner.driver_tolerance;
    max_iterations -> u32 = s.inner.max_iterations;
    update_model -> bool = s.inner.update_model;
});

serde_getters!(
    PyGoalSeekSpec(
        "GoalSeekSpec",
        module = "finstack_quant.statements_analytics._analysis.runners"
    ) | s
        | {
            driver = &s.inner.driver;
            target = &s.inner.target;
            search = &s.inner.search;
        }
);

py_py_getters!(PyGoalSeekSpec("GoalSeekSpec", module = "finstack_quant.statements_analytics._analysis.runners") |s, py, 'py| {
    target_value -> PyResult<Bound<'py, PyAny>> = goal_value_to_py(py, s.inner.target_value);
    target_tolerance -> PyResult<Bound<'py, PyAny>> = goal_value_to_py(py, s.inner.target_tolerance);
    as_of -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.as_of);
    observed_through -> PyResult<Bound<'py, PyAny>> = crate::bindings::date_utils::date_to_py(py, s.inner.observed_through);
});

wire_methods!(
    PyGoalSeekSpec,
    finstack_quant_statements_analytics::analysis::GoalSeekSpec,
    "GoalSeekSpec",
    module = "finstack_quant.statements_analytics._analysis.runners",
    validate_with = statements_to_py
);

#[pyclass(
    name = "GoalSeekResult",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.runners", "GoalSeekResult")]
#[derive(Clone)]
pub struct PyGoalSeekResult {
    pub(crate) inner: GoalSeekResult,
}

serde_repr!(PyGoalSeekResult, "GoalSeekResult");

pub(in crate::bindings::statements_analytics) fn goal_value_to_py<'py>(
    py: Python<'py>,
    value: finstack_quant_statements::types::AmountOrScalar,
) -> PyResult<Bound<'py, PyAny>> {
    use finstack_quant_statements::types::AmountOrScalar;
    match value {
        AmountOrScalar::Amount(amount) => Ok(Bound::new(
            py,
            crate::bindings::core::money::PyMoney::from_inner(amount),
        )?
        .into_any()),
        AmountOrScalar::Scalar(scalar) => Ok(pyo3::types::PyFloat::new(py, scalar).into_any()),
    }
}

py_getters!(PyGoalSeekResult("GoalSeekResult", module = "finstack_quant.statements_analytics._analysis.runners") |s| {
    driver_tolerance -> f64 = s.inner.driver_tolerance;
    evaluations -> usize = s.inner.evaluations;
    market_hash -> &str = &s.inner.market_hash;
    model -> Option<PyFinancialModelSpec> = s
        .inner
        .model
        .clone()
        .map(PyFinancialModelSpec::from_inner);
});

py_py_getters!(PyGoalSeekResult("GoalSeekResult", module = "finstack_quant.statements_analytics._analysis.runners") |s, py, 'py| {
    solved_value -> PyResult<Bound<'py, PyAny>> = goal_value_to_py(py, s.inner.solved_value);
    target_value -> PyResult<Bound<'py, PyAny>> = goal_value_to_py(py, s.inner.target_value);
    achieved_value -> PyResult<Bound<'py, PyAny>> = goal_value_to_py(py, s.inner.achieved_value);
    residual -> PyResult<Bound<'py, PyAny>> = goal_value_to_py(py, s.inner.residual);
    target_tolerance -> PyResult<Bound<'py, PyAny>> = goal_value_to_py(py, s.inner.target_tolerance);
});

serde_getters!(
    PyGoalSeekResult(
        "GoalSeekResult",
        module = "finstack_quant.statements_analytics._analysis.runners"
    ) | s
        | {
            original_run = &s.inner.original_run;
            solved_run = &s.inner.solved_run;
        }
);

impl PyGoalSeekResult {
    fn decode_json(py: Python<'_>, json: &str) -> PyResult<Self> {
        py.detach(|| GoalSeekResult::from_json(json))
            .map(|inner| Self { inner })
            .map_err(statements_to_py)
    }
}

wire_methods!(
    PyGoalSeekResult,
    "GoalSeekResult",
    module = "finstack_quant.statements_analytics._analysis.runners",
    decode = decode_json
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.runners", "goal_seek")]
#[pyfunction]
#[pyo3(signature = (model, spec, market=None))]
pub(super) fn goal_seek(
    py: Python<'_>,
    model: PyRef<'_, PyFinancialModelSpec>,
    spec: &PyGoalSeekSpec,
    market: Option<PyRef<'_, PyMarketContext>>,
) -> PyResult<PyGoalSeekResult> {
    let model = &model.inner;
    let spec = &spec.inner;
    let empty_market;
    let market = match market.as_ref() {
        Some(context) => &context.inner,
        None => {
            empty_market = finstack_quant_core::market_data::context::MarketContext::default();
            &empty_market
        }
    };
    let inner = py
        .detach(move || {
            finstack_quant_statements_analytics::analysis::goal_seek(model, spec, market)
        })
        .map_err(statements_to_py)?;
    Ok(PyGoalSeekResult { inner })
}
