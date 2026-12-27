//! Python bindings for portfolio valuation: `value_portfolio`,
//! `revalue_affected` (selective revaluation), `aggregate_by_book` (book
//! hierarchy rollup), `PortfolioValuation` and `PositionValue`.

use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods,
    wire_methods,
};
use crate::bindings::portfolio::container::PyPortfolio;
use crate::bindings::valuations::PyValuationResult;
use crate::errors::core_to_py;
use crate::errors::portfolio_to_py;
use pyo3::prelude::*;
use pyo3::types::PyAny;
use pyo3::types::PyDict;
use pyo3::types::PyModule;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PositionValue")]
#[pyclass(name = "PositionValue", module = "finstack_quant.portfolio", frozen)]
#[derive(Clone)]
pub struct PyPositionValue {
    pub(crate) inner: finstack_quant_portfolio::valuation::PositionValue,
}

wire_methods!(
    PyPositionValue,
    finstack_quant_portfolio::valuation::PositionValue,
    "PositionValue",
    module = "finstack_quant.portfolio._valuation"
);
py_getters!(PyPositionValue("PositionValue", module = "finstack_quant.portfolio._valuation") |s| {
    position_id -> String = s.inner.position_id.as_str().to_owned();
    entity_id -> String = s.inner.entity_id.as_str().to_owned();
    value_native -> PyMoney = PyMoney::from_inner(s.inner.value_native);
    value_base -> PyMoney = PyMoney::from_inner(s.inner.value_base);
    fx_rate -> Option<f64> = s.inner.fx_rate;
    fx_triangulated -> Option<bool> = s.inner.fx_triangulated;
    metric_scale -> f64 = s.inner.metric_scale;
    risk_metrics_complete -> bool = s.inner.risk_metrics_complete;
    risk_error -> Option<String> = s.inner.risk_error.clone();
    inapplicable_metrics -> Vec<String> = s
        .inner
        .inapplicable_metrics
        .iter()
        .map(|metric| metric.as_str().to_owned())
        .collect();
    valuation_result -> Option<PyValuationResult> = s
        .inner
        .valuation_result
        .as_deref()
        .cloned()
        .map(|inner| PyValuationResult { inner });
});
serde_repr!(PyPositionValue, "PositionValue");

serde_getters!(
    PyPositionValue(
        "PositionValue",
        module = "finstack_quant.portfolio._valuation"
    ) | s
        | {
            metric_bases = &s.inner.metric_bases;
        }
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation")]
#[pyclass(
    name = "PortfolioValuation",
    module = "finstack_quant.portfolio",
    frozen
)]
#[derive(Clone)]
pub struct PyPortfolioValuation {
    pub(crate) inner: finstack_quant_portfolio::valuation::PortfolioValuation,
}

impl PyPortfolioValuation {
    pub(crate) fn from_inner(
        inner: finstack_quant_portfolio::valuation::PortfolioValuation,
    ) -> Self {
        Self { inner }
    }
}

plot_accessor!(
    PyPortfolioValuation,
    "PortfolioValuation",
    module = "finstack_quant.portfolio._valuation"
);

wire_methods!(
    PyPortfolioValuation,
    finstack_quant_portfolio::valuation::PortfolioValuation,
    "PortfolioValuation",
    module = "finstack_quant.portfolio._valuation"
);
py_getters!(PyPortfolioValuation("PortfolioValuation", module = "finstack_quant.portfolio._valuation") |s| {
    total_base_currency -> PyMoney = PyMoney::from_inner(s.inner.total_base_currency);
    total_value -> f64 = s.inner.total_base_currency.amount();
    base_currency -> String = s.inner.total_base_currency.currency().to_string();
    degraded_positions -> Vec<String> = s
        .inner
        .degraded_positions
        .iter()
        .map(|id| id.as_str().to_owned())
        .collect();
    fx_collapse_policy -> PyResult<String> = crate::bindings::extract::label(&s.inner.fx_collapse_policy);
});
py_py_getters!(PyPortfolioValuation("PortfolioValuation", module = "finstack_quant.portfolio._valuation") |s, py, 'py| {
    as_of -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.as_of);
    position_values -> PyResult<Bound<'py, PyDict>> = {
        let out = PyDict::new(py);
        for (id, value) in &s.inner.position_values {
            out.set_item(
                id.as_str(),
                PyPositionValue {
                    inner: value.clone(),
                },
            )?;
        }
        Ok(out)
    };
    by_entity -> PyResult<Bound<'py, PyDict>> = {
        let out = PyDict::new(py);
        for (id, money) in &s.inner.by_entity {
            out.set_item(id.as_str(), PyMoney::from_inner(*money))?;
        }
        Ok(out)
    };
});
serde_repr!(PyPortfolioValuation, "PortfolioValuation");

#[pymethods]
impl PyPortfolioValuation {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation.get_position_value")]
    #[pyo3(text_signature = "($self, position_id)")]
    fn get_position_value(&self, position_id: &str) -> Option<PyPositionValue> {
        self.inner
            .get_position_value(position_id)
            .map(|value| PyPositionValue {
                inner: value.clone(),
            })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation.to_entity_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_entity_table(&self) -> PyResult<PyArrowTable> {
        let table = self
            .inner
            .to_entity_table()
            .map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation.get_entity_value")]
    #[pyo3(text_signature = "($self, entity_id)")]
    fn get_entity_value(&self, entity_id: &str) -> Option<PyMoney> {
        self.inner
            .get_entity_value(entity_id)
            .map(|money| PyMoney::from_inner(*money))
    }

    fn __len__(&self) -> usize {
        self.inner.position_values.len()
    }
}

impl PyPortfolioValuation {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = finstack_quant_portfolio::dataframe::positions_to_table(&self.inner)
            .map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyPortfolioValuation,
    "PortfolioValuation",
    module = "finstack_quant.portfolio._valuation"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "value_portfolio")]
#[pyfunction]
#[pyo3(signature = (portfolio, market, strict_risk=None, metrics=None))]
fn value_portfolio(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    market: PyRef<'_, PyMarketContext>,
    strict_risk: Option<bool>,
    metrics: Option<Vec<String>>,
) -> PyResult<PyPortfolioValuation> {
    let portfolio = &portfolio.inner;
    let market = &market.inner;
    let config = finstack_quant_core::config::FinstackConfig::default();
    let options = valuation_options(strict_risk, metrics)?;
    let valuation = py
        .detach(|| {
            finstack_quant_portfolio::valuation::value_portfolio(
                portfolio, market, &config, &options,
            )
        })
        .map_err(portfolio_to_py)?;
    Ok(PyPortfolioValuation::from_inner(valuation))
}

fn valuation_options(
    strict_risk: Option<bool>,
    metrics: Option<Vec<String>>,
) -> PyResult<finstack_quant_portfolio::valuation::PortfolioValuationOptions> {
    let mut options = finstack_quant_portfolio::valuation::PortfolioValuationOptions {
        // Strict parse shared with WASM: an unknown metric name is a ValueError
        // naming the closest standard identifiers, not a silent PV-only run.
        metrics: finstack_quant_portfolio::valuation::RequestedMetrics::try_from_metric_names(
            metrics,
        )
        .map_err(portfolio_to_py)?,
        ..Default::default()
    };
    if let Some(strict_risk) = strict_risk {
        options.strict_risk = strict_risk;
    }
    Ok(options)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "revalue_affected")]
#[pyfunction]
#[pyo3(signature = (portfolio, market, prior, changed, strict_risk=None, metrics=None))]
fn revalue_affected(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    market: PyRef<'_, PyMarketContext>,
    prior: PyRef<'_, PyPortfolioValuation>,
    changed: &Bound<'_, PyAny>,
    strict_risk: Option<bool>,
    metrics: Option<Vec<String>>,
) -> PyResult<PyPortfolioValuation> {
    let changed: Vec<finstack_quant_portfolio::dependencies::MarketFactorKey> =
        crate::bindings::json_bridge::py_to_serde(py, changed, "changed")?;
    let options = valuation_options(strict_risk, metrics)?;
    let portfolio = &portfolio.inner;
    let market = &market.inner;
    let prior = &prior.inner;
    let config = finstack_quant_core::config::FinstackConfig::default();
    let valuation = py
        .detach(|| {
            finstack_quant_portfolio::valuation::revalue_affected(
                portfolio, market, &config, &options, prior, &changed,
            )
        })
        .map_err(portfolio_to_py)?;
    Ok(PyPortfolioValuation::from_inner(valuation))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "aggregate_by_book")]
#[pyfunction]
#[pyo3(signature = (valuation, portfolio))]
fn aggregate_by_book<'py>(
    py: Python<'py>,
    valuation: PyRef<'_, PyPortfolioValuation>,
    portfolio: PyRef<'_, PyPortfolio>,
) -> PyResult<Bound<'py, PyDict>> {
    let totals = finstack_quant_portfolio::grouping::aggregate_by_book(
        &valuation.inner,
        portfolio.inner.books(),
        portfolio.inner.base_currency,
    )
    .map_err(portfolio_to_py)?;
    let out = PyDict::new(py);
    for (book_id, money) in totals {
        out.set_item(book_id.as_str(), PyMoney::from_inner(money))?;
    }
    Ok(out)
}

/// Register the valuation bindings on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyPositionValue>()?;
    m.add_class::<PyPortfolioValuation>()?;
    m.add_function(pyo3::wrap_pyfunction!(value_portfolio, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(revalue_affected, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(aggregate_by_book, m)?)?;
    Ok(())
}
