//! Python binding for portfolio historical replay.

use super::attribution::PyPortfolioAttribution;
use super::valuation::PyPortfolioValuation;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::extract::extract_records;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::tabular_methods;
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

crate::bindings::macros::serde_repr!(PyReplayConfig, "ReplayConfig");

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
            Some(options) => crate::bindings::module_utils::py_to_serde(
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

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayConfig.mode")]
    #[getter]
    fn mode(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner.mode)
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayConfig.attribution_method")]
    #[getter]
    fn attribution_method<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.attribution_method)
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayConfig.valuation_options")]
    #[getter]
    fn valuation_options<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.valuation_options)
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayConfig.on_error")]
    #[getter]
    fn on_error(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner.on_error)
    }
}

#[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayStep")]
#[pyclass(name = "ReplayStep", module = "finstack_quant.portfolio", frozen)]
pub(crate) struct PyReplayStep {
    inner: ReplayStep,
}

crate::bindings::macros::serde_repr!(PyReplayStep, "ReplayStep");

#[pymethods]
impl PyReplayStep {
    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayStep.date")]
    #[getter]
    fn date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.date)
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayStep.valuation")]
    #[getter]
    fn valuation(&self) -> PyPortfolioValuation {
        PyPortfolioValuation::from_inner(self.inner.valuation.clone())
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayStep.attribution")]
    #[getter]
    fn attribution(&self) -> Option<PyPortfolioAttribution> {
        self.inner
            .attribution
            .clone()
            .map(PyPortfolioAttribution::from_inner)
    }
}

#[doc = pydoc!("finstack_quant.portfolio._replay", "ReplaySummary")]
#[pyclass(name = "ReplaySummary", module = "finstack_quant.portfolio", frozen)]
pub(crate) struct PyReplaySummary {
    inner: ReplaySummary,
}

crate::bindings::macros::serde_repr!(PyReplaySummary, "ReplaySummary");

#[pymethods]
impl PyReplaySummary {
    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplaySummary.start_date")]
    #[getter]
    fn start_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.start_date)
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplaySummary.end_date")]
    #[getter]
    fn end_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.end_date)
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplaySummary.start_value")]
    #[getter]
    fn start_value(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.start_value)
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplaySummary.end_value")]
    #[getter]
    fn end_value(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.end_value)
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplaySummary.total_mtm_pnl")]
    #[getter]
    fn total_mtm_pnl(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.total_mtm_pnl)
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplaySummary.max_mtm_drawdown")]
    #[getter]
    fn max_mtm_drawdown(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.max_mtm_drawdown)
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplaySummary.max_mtm_drawdown_peak_date")]
    #[getter]
    fn max_mtm_drawdown_peak_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.max_mtm_drawdown_peak_date)
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplaySummary.max_mtm_drawdown_trough_date")]
    #[getter]
    fn max_mtm_drawdown_trough_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.max_mtm_drawdown_trough_date)
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplaySummary.max_mtm_drawdown_pct_peak_date")]
    #[getter]
    fn max_mtm_drawdown_pct_peak_date<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .max_mtm_drawdown_pct_peak_date
            .map(|date| date_to_py(py, date))
            .transpose()
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplaySummary.max_mtm_drawdown_pct_trough_date")]
    #[getter]
    fn max_mtm_drawdown_pct_trough_date<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .max_mtm_drawdown_pct_trough_date
            .map(|date| date_to_py(py, date))
            .transpose()
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._replay", "ReplayResult")]
#[pyclass(
    name = "ReplayResult",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyReplayResult {
    pub(crate) inner: finstack_quant_portfolio::replay::ReplayResult,
}

crate::bindings::macros::wire_methods!(
    PyReplayResult,
    finstack_quant_portfolio::replay::ReplayResult,
    "ReplayResult",
    module = "finstack_quant.portfolio._replay"
);

#[pymethods]
impl PyReplayResult {
    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayResult.steps")]
    #[getter]
    fn steps(&self) -> Vec<PyReplayStep> {
        self.inner
            .steps
            .iter()
            .cloned()
            .map(|inner| PyReplayStep { inner })
            .collect()
    }

    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayResult.summary")]
    #[getter]
    fn summary(&self) -> PyReplaySummary {
        PyReplaySummary {
            inner: self.inner.summary.clone(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._replay", "ReplayResult.skipped_dates")]
    #[getter]
    fn skipped_dates<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.skipped_dates)
    }

    fn __repr__(&self) -> String {
        format!(
            "ReplayResult(steps={}, start={}, end={})",
            self.inner.steps.len(),
            self.inner.summary.start_date,
            self.inner.summary.end_date,
        )
    }
}

impl PyReplayResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyReplayResult,
    "ReplayResult",
    module = "finstack_quant.portfolio._replay"
);

/// Parse the replay configuration from ``config`` (a dict).
fn extract_replay_config(
    py: Python<'_>,
    config: &Bound<'_, PyAny>,
) -> PyResult<finstack_quant_portfolio::replay::ReplayConfig> {
    if let Ok(config) = config.extract::<PyRef<'_, PyReplayConfig>>() {
        return Ok(config.inner.clone());
    }
    extract_records(py, config, "replay config")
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
    let entries = items
        .iter()
        .map(|item| crate::bindings::module_utils::py_to_json_value(py, item, "replay snapshot"))
        .collect::<PyResult<Vec<_>>>()?;
    let json = serde_json::Value::Array(entries).to_string();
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
    let portfolio_ref: &finstack_quant_portfolio::Portfolio = portfolio;
    let inner = py
        .detach(|| {
            finstack_quant_portfolio::replay::replay_portfolio(
                portfolio_ref,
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

crate::bindings::macros::wire_methods!(
    PyReplayConfig,
    ReplayConfig,
    "ReplayConfig",
    module = "finstack_quant.portfolio._replay"
);

crate::bindings::macros::wire_methods!(
    PyReplayStep,
    ReplayStep,
    "ReplayStep",
    module = "finstack_quant.portfolio._replay"
);

crate::bindings::macros::wire_methods!(
    PyReplaySummary,
    ReplaySummary,
    "ReplaySummary",
    module = "finstack_quant.portfolio._replay"
);

crate::bindings::macros::py_getters!(PyReplayStep |item| {
    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayStep.daily_mtm_pnl")]
    daily_mtm_pnl -> Option<PyMoney> = item.inner.daily_mtm_pnl.map(PyMoney::from_inner);
    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplayStep.cumulative_mtm_pnl")]
    cumulative_mtm_pnl -> Option<PyMoney> = item.inner.cumulative_mtm_pnl.map(PyMoney::from_inner);
});

crate::bindings::macros::py_getters!(PyReplaySummary |item| {
    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplaySummary.num_steps")]
    num_steps -> usize = item.inner.num_steps;
    #[doc = pydoc!("finstack_quant.portfolio._replay", "ReplaySummary.max_mtm_drawdown_pct")]
    max_mtm_drawdown_pct -> f64 = item.inner.max_mtm_drawdown_pct;
});
