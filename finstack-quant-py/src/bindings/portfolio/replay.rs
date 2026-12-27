//! Python binding for portfolio historical replay.

use super::attribution::PyPortfolioAttribution;
use super::valuation::PyPortfolioValuation;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, opt_date_to_py};
use crate::bindings::extract::extract_typed_or_records;
use crate::bindings::json_bridge::encode_python_json;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods,
    wire_methods,
};
use crate::bindings::portfolio::container::PyPortfolio;
use crate::bindings::pydoc::pydoc;
use crate::errors::portfolio_to_py;
use finstack_quant_portfolio::replay::{ReplayConfig, ReplayStep, ReplaySummary};
use pyo3::prelude::*;
use pyo3::types::PyAny;

#[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayConfig")]
#[pyclass(name = "ReplayConfig", module = "finstack_quant.portfolio", frozen)]
pub(crate) struct PyReplayConfig {
    inner: ReplayConfig,
}

serde_repr!(PyReplayConfig, "ReplayConfig");
wire_methods!(
    PyReplayConfig,
    ReplayConfig,
    "ReplayConfig",
    module = "finstack_quant.portfolio._replay"
);
py_getters!(PyReplayConfig("ReplayConfig", module = "finstack_quant.portfolio._replay") |s| {
    mode -> PyResult<String> = crate::bindings::extract::label(&s.inner.mode);
    on_error -> PyResult<String> = crate::bindings::extract::label(&s.inner.on_error);
});
serde_getters!(
    PyReplayConfig("ReplayConfig", module = "finstack_quant.portfolio._replay") | s | {
        attribution_method = &s.inner.attribution_method;
        valuation_options = &s.inner.valuation_options;
    }
);

#[pymethods]
impl PyReplayConfig {
    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayConfig.__init__")]
    #[new]
    #[pyo3(
        signature = (mode, *, attribution_method=None, valuation_options=None, on_error="strict"),
        text_signature = "(mode, *, attribution_method='parallel', valuation_options=None, on_error='strict')"
    )]
    fn new(
        mode: &str,
        attribution_method: Option<&Bound<'_, PyAny>>,
        valuation_options: Option<&Bound<'_, PyAny>>,
        on_error: &str,
    ) -> PyResult<Self> {
        use crate::bindings::attribution::extract_attribution_method;
        use crate::bindings::extract::parse_label;

        let attribution_method = match attribution_method {
            Some(method) => extract_attribution_method(method, "attribution_method")?,
            None => finstack_quant_attribution::AttributionMethod::Parallel,
        };
        let valuation_options = match valuation_options {
            Some(options) => crate::bindings::json_bridge::py_to_serde(
                options.py(),
                options,
                "valuation_options",
            )?,
            None => Default::default(),
        };
        Ok(Self {
            inner: ReplayConfig {
                mode: parse_label(mode, "mode")?,
                attribution_method,
                valuation_options,
                on_error: parse_label(on_error, "on_error")?,
            },
        })
    }
}

#[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayStep")]
#[pyclass(name = "ReplayStep", module = "finstack_quant.portfolio", frozen)]
pub(crate) struct PyReplayStep {
    inner: ReplayStep,
}

serde_repr!(PyReplayStep, "ReplayStep");
wire_methods!(
    PyReplayStep,
    ReplayStep,
    "ReplayStep",
    module = "finstack_quant.portfolio._replay"
);
py_getters!(PyReplayStep("ReplayStep", module = "finstack_quant.portfolio._replay") |s| {
    valuation -> PyPortfolioValuation = PyPortfolioValuation::from_inner(s.inner.valuation.clone());
    attribution -> Option<PyPortfolioAttribution> = s
        .inner
        .attribution
        .clone()
        .map(PyPortfolioAttribution::from_inner);
    daily_mtm_pnl -> Option<PyMoney> = s.inner.daily_mtm_pnl.map(PyMoney::from_inner);
    cumulative_mtm_pnl -> Option<PyMoney> = s.inner.cumulative_mtm_pnl.map(PyMoney::from_inner);
});
py_py_getters!(PyReplayStep("ReplayStep", module = "finstack_quant.portfolio._replay") |s, py, 'py| {
    date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.date);
});

#[doc = pydoc!("finstack_quant.portfolio._replay", "ReplaySummary")]
#[pyclass(name = "ReplaySummary", module = "finstack_quant.portfolio", frozen)]
pub(crate) struct PyReplaySummary {
    inner: ReplaySummary,
}

serde_repr!(PyReplaySummary, "ReplaySummary");
wire_methods!(
    PyReplaySummary,
    ReplaySummary,
    "ReplaySummary",
    module = "finstack_quant.portfolio._replay"
);
py_getters!(PyReplaySummary("ReplaySummary", module = "finstack_quant.portfolio._replay") |s| {
    start_value -> PyMoney = PyMoney::from_inner(s.inner.start_value);
    end_value -> PyMoney = PyMoney::from_inner(s.inner.end_value);
    total_mtm_pnl -> PyMoney = PyMoney::from_inner(s.inner.total_mtm_pnl);
    max_mtm_drawdown -> PyMoney = PyMoney::from_inner(s.inner.max_mtm_drawdown);
    num_steps -> usize = s.inner.num_steps;
    max_mtm_drawdown_fraction -> f64 = s.inner.max_mtm_drawdown_fraction;
});
py_py_getters!(PyReplaySummary("ReplaySummary", module = "finstack_quant.portfolio._replay") |s, py, 'py| {
    start_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.start_date);
    end_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.end_date);
    max_mtm_drawdown_peak_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.max_mtm_drawdown_peak_date);
    max_mtm_drawdown_trough_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.max_mtm_drawdown_trough_date);
    max_mtm_drawdown_fraction_peak_date -> PyResult<Option<Bound<'py, PyAny>>> = opt_date_to_py(py, s.inner.max_mtm_drawdown_fraction_peak_date);
    max_mtm_drawdown_fraction_trough_date -> PyResult<Option<Bound<'py, PyAny>>> = opt_date_to_py(py, s.inner.max_mtm_drawdown_fraction_trough_date);
});

impl PyReplaySummary {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyReplaySummary,
    "ReplaySummary",
    module = "finstack_quant.portfolio._replay"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._replay", "ReplayResult")]
#[pyclass(name = "ReplayResult", module = "finstack_quant.portfolio", frozen)]
#[derive(Clone)]
pub struct PyReplayResult {
    pub(crate) inner: finstack_quant_portfolio::replay::ReplayResult,
}

plot_accessor!(
    PyReplayResult,
    "ReplayResult",
    module = "finstack_quant.portfolio._replay"
);

wire_methods!(
    PyReplayResult,
    finstack_quant_portfolio::replay::ReplayResult,
    "ReplayResult",
    module = "finstack_quant.portfolio._replay"
);
py_getters!(PyReplayResult("ReplayResult", module = "finstack_quant.portfolio._replay") |s| {
    steps -> Vec<PyReplayStep> = s
        .inner
        .steps
        .iter()
        .cloned()
        .map(|inner| PyReplayStep { inner })
        .collect();
    summary -> PyReplaySummary = PyReplaySummary {
        inner: s.inner.summary.clone(),
    };
});
serde_getters!(
    PyReplayResult("ReplayResult", module = "finstack_quant.portfolio._replay") | s | {
        skipped_dates = &s.inner.skipped_dates;
        skipped_attributions = &s.inner.skipped_attributions;
    }
);
serde_repr!(PyReplayResult, "ReplayResult");

impl PyReplayResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

#[pymethods]
impl PyReplayResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._replay", "ReplayResult.to_attribution_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_attribution_table(&self) -> PyResult<PyArrowTable> {
        let table = self
            .inner
            .to_attribution_table()
            .map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyReplayResult,
    "ReplayResult",
    module = "finstack_quant.portfolio._replay"
);

/// Parse the replay configuration from a typed `ReplayConfig` or dict.
fn extract_replay_config(
    py: Python<'_>,
    config: &Bound<'_, PyAny>,
) -> PyResult<finstack_quant_portfolio::replay::ReplayConfig> {
    extract_typed_or_records::<PyReplayConfig, _>(py, config, "replay config", |c| c.inner.clone())
}

/// Resolve the snapshot timeline from a list of ``{"date", "market"}``
/// dicts or a list of ``(date, MarketContext)`` tuples.
///
/// Tuples are converted to typed `(Date, MarketContext)` pairs and passed to
/// `ReplayTimeline::new`; dicts go through the Rust
/// `ReplayTimeline::from_json_snapshots` wire parser.
fn extract_replay_timeline(
    py: Python<'_>,
    snapshots: &Bound<'_, PyAny>,
) -> PyResult<finstack_quant_portfolio::replay::ReplayTimeline> {
    use finstack_quant_portfolio::replay::ReplayTimeline;

    // A string is a value, not a document; a mapping would iterate its keys.
    if snapshots.is_instance_of::<pyo3::types::PyString>()
        || snapshots.is_instance_of::<pyo3::types::PyDict>()
    {
        return Err(crate::errors::type_error(
            "replay snapshots must be a list of (date, market) tuples or a list of dicts",
        ));
    }
    let items: Vec<Bound<'_, PyAny>> = snapshots.try_iter()?.collect::<PyResult<_>>()?;
    let is_tuple = |item: &Bound<'_, PyAny>| item.is_instance_of::<pyo3::types::PyTuple>();
    if items.first().is_some_and(is_tuple) {
        let mut pairs = Vec::with_capacity(items.len());
        for item in &items {
            let (date, market) = item
                .extract::<(Bound<'_, PyAny>, Bound<'_, PyAny>)>()
                .map_err(|_| {
                    crate::errors::value_error(
                        "replay snapshots must be all (date, market) tuples or all dicts",
                    )
                })?;
            let date = crate::bindings::date_utils::py_to_date(&date)?;
            let market = market
                .extract::<PyRef<'_, crate::bindings::core::market_data::context::PyMarketContext>>(
                )?
                .inner
                .clone();
            pairs.push((date, market));
        }
        return ReplayTimeline::new(pairs).map_err(portfolio_to_py);
    }
    let list = pyo3::types::PyList::new(py, items)?;
    let json = encode_python_json(py, list.as_any())?;
    py.detach(move || ReplayTimeline::from_json_snapshots(&json))
        .map_err(portfolio_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._replay", "replay_portfolio")]
#[pyfunction]
#[pyo3(text_signature = "(portfolio, snapshots, config)")]
fn replay_portfolio(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    snapshots: &Bound<'_, PyAny>,
    config: &Bound<'_, PyAny>,
) -> PyResult<PyReplayResult> {
    let portfolio = &portfolio.inner;
    let config = extract_replay_config(py, config)?;
    let timeline = extract_replay_timeline(py, snapshots)?;
    let finstack_config = finstack_quant_core::config::FinstackConfig::default();
    let inner = py
        .detach(|| {
            finstack_quant_portfolio::replay::replay_portfolio(
                portfolio,
                &timeline,
                &config,
                &finstack_config,
            )
        })
        .map_err(portfolio_to_py)?;
    Ok(PyReplayResult { inner })
}

/// Register replay functions on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyReplayConfig>()?;
    m.add_class::<PyReplayResult>()?;
    m.add_class::<PyReplayStep>()?;
    m.add_class::<PyReplaySummary>()?;
    m.add_function(pyo3::wrap_pyfunction!(replay_portfolio, m)?)?;
    Ok(())
}
