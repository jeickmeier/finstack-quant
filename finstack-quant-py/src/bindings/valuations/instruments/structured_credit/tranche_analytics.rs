//! Structured-credit tranche analytics: DM, break-even CDR, OAS, metrics,
//! scenario table.
//!
//! These take a tranche id, so they are not reachable through
//! `price_instrument`. Signatures mirror the WASM facade. The
//! OAS, metrics, and scenario-table entry points return the typed
//! `OasResult` / `TrancheMetrics` / `ScenarioTable` wrapper classes defined
//! in this module; each wrapper's `to_json` still yields the wire payload,
//! and `from_json` decodes it back.

use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_instrument;
use crate::bindings::json_bridge::{opt_py_to_serde, py_to_serde};
use crate::bindings::valuations::convert::DetachError;
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    self as sc, OasConfig, OasResult, ScenarioGrid, ScenarioTable, StructuredCredit, TrancheMetrics,
};
use finstack_quant_valuations::metrics::MetricId;
use pyo3::prelude::*;
use pyo3::types::PyModule;
use std::collections::BTreeMap;

fn with_deal<T, F>(
    py: Python<'_>,
    instrument: &Bound<'_, PyAny>,
    as_of: &Bound<'_, PyAny>,
    f: F,
) -> PyResult<T>
where
    T: Send,
    F: FnOnce(&StructuredCredit, finstack_quant_core::dates::Date) -> Result<T, DetachError> + Send,
{
    let instrument = extract_instrument(instrument)?;
    let as_of = crate::bindings::date_utils::py_to_date(as_of);
    py.detach(|| {
        let deal = StructuredCredit::try_from(
            instrument
                .into_instrument_json()
                .map_err(DetachError::Core)?,
        )
        .map_err(DetachError::Core)?;
        let as_of = as_of.map_err(DetachError::Py)?;
        f(&deal, as_of)
    })
    .map_err(DetachError::into_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_analytics", "tranche_discount_margin")]
#[pyfunction]
#[pyo3(
    name = "tranche_discount_margin",
    text_signature = "(instrument, tranche_id, market, as_of, market_price_pct)"
)]
fn tranche_discount_margin(
    py: Python<'_>,
    instrument: &Bound<'_, PyAny>,
    tranche_id: &str,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    market_price_pct: f64,
) -> PyResult<f64> {
    let market = &market.inner;
    with_deal(py, instrument, as_of, |deal, as_of| {
        sc::tranche_discount_margin(deal, tranche_id, market, as_of, market_price_pct)
            .map_err(DetachError::Core)
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_analytics", "tranche_breakeven_cdr")]
#[pyfunction]
#[pyo3(
    name = "tranche_breakeven_cdr",
    text_signature = "(instrument, tranche_id, market, as_of, config)"
)]
fn tranche_breakeven_cdr<'py>(
    py: Python<'py>,
    instrument: &Bound<'_, PyAny>,
    tranche_id: &str,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    config: &Bound<'_, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let market = &market.inner;
    let config: PyResult<sc::BreakevenCdrConfig> = py_to_serde(py, config, "BreakevenCdrConfig");
    let outcome = with_deal(py, instrument, as_of, |deal, as_of| {
        let config = config.map_err(DetachError::Py)?;
        sc::tranche_breakeven_cdr(deal, tranche_id, market, as_of, &config)
            .map_err(DetachError::Core)
    })?;
    crate::bindings::json_bridge::serde_to_py(py, &outcome)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_analytics", "calculate_yield_risk")]
#[pyfunction]
#[pyo3(
    name = "calculate_yield_risk",
    text_signature = "(cashflows, settlement, yield_rate, frequency, day_count)"
)]
fn calculate_yield_risk<'py>(
    py: Python<'py>,
    cashflows: Vec<(
        Bound<'_, PyAny>,
        PyRef<'_, crate::bindings::core::money::PyMoney>,
    )>,
    settlement: &Bound<'_, PyAny>,
    yield_rate: f64,
    frequency: u32,
    day_count: &Bound<'_, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let flows: Vec<(
        finstack_quant_core::dates::Date,
        finstack_quant_core::money::Money,
    )> = cashflows
        .iter()
        .map(|(date, amount)| Ok((crate::bindings::date_utils::py_to_date(date)?, amount.inner)))
        .collect::<PyResult<_>>()?;
    let settlement = crate::bindings::date_utils::py_to_date(settlement)?;
    let day_count = crate::bindings::core::dates::daycount::extract_day_count(day_count)?;
    let result = sc::calculate_yield_risk(&flows, settlement, yield_rate, frequency, day_count)
        .map_err(crate::errors::core_to_py)?;
    crate::bindings::json_bridge::serde_to_py(py, &result)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_analytics", "tranche_oas")]
#[pyfunction]
#[pyo3(
    name = "tranche_oas",
    signature = (instrument, tranche_id, market, as_of, market_price_pct, config=None),
    text_signature = "(instrument, tranche_id, market, as_of, market_price_pct, config=None)"
)]
fn tranche_oas(
    py: Python<'_>,
    instrument: &Bound<'_, PyAny>,
    tranche_id: &str,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    market_price_pct: f64,
    config: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyOasResult> {
    let market = &market.inner;
    let config: PyResult<Option<OasConfig>> = opt_py_to_serde(py, config, "OAS config");
    let inner = with_deal(py, instrument, as_of, |deal, as_of| {
        let config = config.map_err(DetachError::Py)?.unwrap_or_default();
        sc::tranche_oas(deal, tranche_id, market, as_of, market_price_pct, &config)
            .map_err(DetachError::Core)
    })?;
    Ok(PyOasResult { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_analytics", "tranche_metrics")]
#[pyfunction]
#[pyo3(
    name = "tranche_metrics",
    signature = (instrument, tranche_id, market, as_of, market_price_pct=None, metrics=None),
    text_signature = "(instrument, tranche_id, market, as_of, market_price_pct=None, metrics=None)"
)]
fn tranche_metrics(
    py: Python<'_>,
    instrument: &Bound<'_, PyAny>,
    tranche_id: &str,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    market_price_pct: Option<f64>,
    metrics: Option<Vec<String>>,
) -> PyResult<PyTrancheMetrics> {
    let market = &market.inner;
    let metrics = metrics.unwrap_or_default();
    let inner = with_deal(py, instrument, as_of, |deal, as_of| {
        let metric_ids = metrics
            .iter()
            .map(|id| MetricId::parse_strict(id))
            .collect::<finstack_quant_core::Result<Vec<_>>>()
            .map_err(DetachError::Core)?;
        sc::tranche_metrics(
            deal,
            tranche_id,
            market,
            as_of,
            market_price_pct,
            &metric_ids,
        )
        .map_err(DetachError::Core)
    })?;
    Ok(PyTrancheMetrics { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_analytics", "tranche_scenario_table")]
#[pyfunction]
#[pyo3(
    name = "tranche_scenario_table",
    text_signature = "(instrument, tranche_id, market, as_of, grid)"
)]
fn tranche_scenario_table(
    py: Python<'_>,
    instrument: &Bound<'_, PyAny>,
    tranche_id: &str,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    grid: &Bound<'_, PyAny>,
) -> PyResult<PyScenarioTable> {
    let market = &market.inner;
    let grid: PyResult<ScenarioGrid> = py_to_serde(py, grid, "scenario grid");
    let inner = with_deal(py, instrument, as_of, |deal, as_of| {
        let grid = grid.map_err(DetachError::Py)?;
        sc::tranche_scenario_table(deal, tranche_id, market, as_of, &grid)
            .map_err(DetachError::Core)
    })?;
    Ok(PyScenarioTable { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_analytics", "OasResult")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "OasResult",
    frozen
)]
#[derive(Clone)]
pub struct PyOasResult {
    pub(crate) inner: OasResult,
}

#[pymethods]
impl PyOasResult {
    fn __repr__(&self) -> String {
        format!(
            "OasResult(oas={}, model_price={}, market_price={})",
            self.inner.oas, self.inner.model_price, self.inner.market_price
        )
    }
}

crate::bindings::macros::wire_methods!(
    PyOasResult,
    OasResult,
    "OasResult",
    module = "finstack_quant.valuations.instruments._structured_credit.tranche_analytics"
);

impl PyOasResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

crate::bindings::macros::tabular_methods!(
    PyOasResult,
    "OasResult",
    module = "finstack_quant.valuations.instruments._structured_credit.tranche_analytics"
);

crate::bindings::macros::py_getters!(PyOasResult("OasResult", module = "finstack_quant.valuations.instruments._structured_credit.tranche_analytics") |s| {
    oas -> f64 = s.inner.oas;

    model_price -> f64 = s.inner.model_price;

    market_price -> f64 = s.inner.market_price;

    num_paths -> usize = s.inner.num_paths;

    price_std_error -> Option<f64> = s.inner.price_std_error;

    residual -> f64 = s.inner.residual;

    physical_paths -> usize = s.inner.physical_paths;

    antithetic -> bool = s.inner.antithetic;

    compounding -> crate::bindings::core::math::compounding::PyCompounding =
        crate::bindings::core::math::compounding::PyCompounding::from_inner(s.inner.compounding);
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_analytics", "TrancheMetrics")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "TrancheMetrics",
    frozen
)]
#[derive(Clone)]
pub struct PyTrancheMetrics {
    pub(crate) inner: TrancheMetrics,
}

#[pymethods]
impl PyTrancheMetrics {
    fn __repr__(&self) -> String {
        format!(
            "TrancheMetrics(tranche_id={:?}, pv={}, clean_price_pct={:?})",
            self.inner.tranche_id, self.inner.pv, self.inner.clean_price_pct
        )
    }
}

crate::bindings::macros::wire_methods!(
    PyTrancheMetrics,
    TrancheMetrics,
    "TrancheMetrics",
    module = "finstack_quant.valuations.instruments._structured_credit.tranche_analytics"
);

impl PyTrancheMetrics {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(crate::errors::core_to_py)?)
    }
}

crate::bindings::macros::tabular_methods!(
    PyTrancheMetrics,
    "TrancheMetrics",
    module = "finstack_quant.valuations.instruments._structured_credit.tranche_analytics"
);

crate::bindings::macros::py_getters!(PyTrancheMetrics("TrancheMetrics", module = "finstack_quant.valuations.instruments._structured_credit.tranche_analytics") |s| {
    tranche_id -> &str = &s.inner.tranche_id;

    currency -> String = s.inner.currency.to_string();

    metrics -> BTreeMap<String, f64> = s
        .inner
        .metrics
        .iter()
        .map(|(id, value)| (id.to_string(), *value))
        .collect();

    pv -> f64 = s.inner.pv;

    clean_price_pct -> Option<f64> = s.inner.clean_price_pct;

    dirty_price_pct -> Option<f64> = s.inner.dirty_price_pct;

    accrued -> f64 = s.inner.accrued;

    factor -> f64 = s.inner.factor;

    wal -> Option<f64> = s.inner.wal;

    ytm -> Option<f64> = s.inner.ytm;

    z_spread_bp -> f64 = s.inner.z_spread_bp;

    cs01 -> f64 = s.inner.cs01;

    spread_duration -> f64 = s.inner.spread_duration;

    spread_convexity -> f64 = s.inner.spread_convexity;

    effective_duration -> Option<f64> = s.inner.effective_duration;

    effective_convexity -> Option<f64> = s.inner.effective_convexity;

    dm_bp -> Option<f64> = s.inner.dm_bp;

    target_price_pct -> Option<f64> = s.inner.target_price_pct;

    wal_to_call -> Option<f64> = s.inner.wal_to_call;

    z_spread_to_call_bp -> Option<f64> = s.inner.z_spread_to_call_bp;

    dm_to_call_bp -> Option<f64> = s.inner.dm_to_call_bp;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._structured_credit.tranche_analytics", "ScenarioTable")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "ScenarioTable",
    frozen
)]
#[derive(Clone)]
pub struct PyScenarioTable {
    pub(crate) inner: ScenarioTable,
}

#[pymethods]
impl PyScenarioTable {
    fn __repr__(&self) -> String {
        format!(
            "ScenarioTable(tranche_id={:?}, cells={})",
            self.inner.tranche_id,
            self.inner.cells.len()
        )
    }
}

crate::bindings::macros::serde_getters!(
    PyScenarioTable(
        "ScenarioTable",
        module = "finstack_quant.valuations.instruments._structured_credit.tranche_analytics"
    ) | s
        | {
            cells = &s.inner.cells;
        }
);

crate::bindings::macros::plot_accessor!(
    PyScenarioTable,
    "ScenarioTable",
    module = "finstack_quant.valuations.instruments._structured_credit.tranche_analytics"
);

crate::bindings::macros::wire_methods!(
    PyScenarioTable,
    ScenarioTable,
    "ScenarioTable",
    module = "finstack_quant.valuations.instruments._structured_credit.tranche_analytics"
);

impl PyScenarioTable {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(crate::errors::core_to_py)?)
    }
}

crate::bindings::macros::tabular_methods!(
    PyScenarioTable,
    "ScenarioTable",
    module = "finstack_quant.valuations.instruments._structured_credit.tranche_analytics"
);

crate::bindings::macros::py_getters!(PyScenarioTable("ScenarioTable", module = "finstack_quant.valuations.instruments._structured_credit.tranche_analytics") |s| {
    tranche_id -> &str = &s.inner.tranche_id;

    currency -> String = s.inner.currency.to_string();
});

/// Register the structured-credit tranche analytics on the instruments module.
pub(super) fn register(parent: &Bound<'_, PyModule>) -> PyResult<()> {
    parent.add_function(wrap_pyfunction!(tranche_discount_margin, parent)?)?;
    parent.add_function(wrap_pyfunction!(tranche_breakeven_cdr, parent)?)?;
    parent.add_function(wrap_pyfunction!(calculate_yield_risk, parent)?)?;
    parent.add_function(wrap_pyfunction!(tranche_oas, parent)?)?;
    parent.add_function(wrap_pyfunction!(tranche_metrics, parent)?)?;
    parent.add_function(wrap_pyfunction!(tranche_scenario_table, parent)?)?;
    parent.add_class::<PyOasResult>()?;
    parent.add_class::<PyTrancheMetrics>()?;
    parent.add_class::<PyScenarioTable>()?;
    Ok(())
}
