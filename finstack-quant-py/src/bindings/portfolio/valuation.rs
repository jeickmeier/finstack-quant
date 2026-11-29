//! Python bindings for portfolio valuation: `value_portfolio`, `PortfolioValuation`
//! and `PositionValue`.

use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::date_to_py;
use crate::bindings::macros::tabular_methods;
use crate::bindings::portfolio::container::PyPortfolio;
use crate::bindings::valuations::PyValuationResult;
use crate::errors::core_to_py;
use crate::errors::portfolio_to_py;
use pyo3::prelude::*;
use pyo3::types::PyAny;
use pyo3::types::PyDict;
use pyo3::types::PyModule;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PositionValue")]
#[pyclass(
    name = "PositionValue",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyPositionValue {
    pub(crate) inner: finstack_quant_portfolio::valuation::PositionValue,
}

crate::bindings::macros::wire_methods!(
    PyPositionValue,
    finstack_quant_portfolio::valuation::PositionValue,
    "PositionValue",
    module = "finstack_quant.portfolio._valuation"
);

#[pymethods]
impl PyPositionValue {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PositionValue.value_native")]
    #[getter]
    fn value_native(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.value_native)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PositionValue.value_base")]
    #[getter]
    fn value_base(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.value_base)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PositionValue.inapplicable_metrics")]
    #[getter]
    fn inapplicable_metrics(&self) -> Vec<String> {
        self.inner
            .inapplicable_metrics
            .iter()
            .map(|metric| metric.as_str().to_owned())
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PositionValue.valuation_result")]
    #[getter]
    fn valuation_result(&self) -> Option<PyValuationResult> {
        self.inner
            .valuation_result
            .clone()
            .map(|inner| PyValuationResult { inner })
    }

    fn __repr__(&self) -> String {
        format!(
            "PositionValue(position_id={:?}, value_base={} {}, risk_metrics_complete={})",
            self.inner.position_id.as_str(),
            self.inner.value_base.amount(),
            self.inner.value_base.currency(),
            if self.inner.risk_metrics_complete {
                "True"
            } else {
                "False"
            },
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation")]
#[pyclass(
    name = "PortfolioValuation",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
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

#[pymethods]
impl PyPortfolioValuation {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation.total_base_currency")]
    #[getter]
    fn total_base_currency(&self) -> PyMoney {
        PyMoney::from_inner(self.inner.total_base_currency)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation.as_of")]
    #[getter]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.as_of)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation.position_values")]
    #[getter]
    fn position_values<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for (id, value) in &self.inner.position_values {
            out.set_item(
                id.as_str(),
                PyPositionValue {
                    inner: value.clone(),
                },
            )?;
        }
        Ok(out)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation.by_entity")]
    #[getter]
    fn by_entity<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for (id, money) in &self.inner.by_entity {
            out.set_item(id.as_str(), PyMoney::from_inner(*money))?;
        }
        Ok(out)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation.degraded_positions")]
    #[getter]
    fn degraded_positions(&self) -> Vec<String> {
        self.inner
            .degraded_positions
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation.fx_collapse_policy")]
    #[getter]
    fn fx_collapse_policy(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner.fx_collapse_policy)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation.get_position_value")]
    #[pyo3(text_signature = "($self, position_id)")]
    fn get_position_value(&self, position_id: &str) -> PyResult<PyPositionValue> {
        self.inner
            .get_position_value(position_id)
            .map(|value| PyPositionValue {
                inner: value.clone(),
            })
            .ok_or_else(|| crate::errors::key_error(format!("position '{position_id}' not valued")))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation.get_entity_value")]
    #[pyo3(text_signature = "($self, entity_id)")]
    fn get_entity_value(&self, entity_id: &str) -> PyResult<PyMoney> {
        self.inner
            .get_entity_value(entity_id)
            .map(|money| PyMoney::from_inner(*money))
            .ok_or_else(|| crate::errors::key_error(format!("entity '{entity_id}' not valued")))
    }

    fn __len__(&self) -> usize {
        self.inner.position_values.len()
    }

    fn __repr__(&self) -> String {
        format!(
            "PortfolioValuation(as_of={}, total={} {}, positions={}, degraded={})",
            self.inner.as_of,
            self.inner.total_base_currency.amount(),
            self.inner.total_base_currency.currency(),
            self.inner.position_values.len(),
            self.inner.degraded_positions.len(),
        )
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
    let mut options = finstack_quant_portfolio::valuation::PortfolioValuationOptions {
        // Strict parse shared with WASM: an unknown metric name is a ValueError
        // naming the closest standard identifiers, not a silent PV-only run.
        metrics: finstack_quant_portfolio::valuation::RequestedMetrics::try_from_metric_names(
            metrics,
        )
        .map_err(core_to_py)?,
        ..Default::default()
    };
    if let Some(strict_risk) = strict_risk {
        options.strict_risk = strict_risk;
    }
    // Release the GIL (PyO3 `detach`) while the CPU-bound Rust valuation runs
    // so other Python threads can execute concurrently. The `*Access` wrappers
    // contain a `PyRef` (not `Ungil`), so we deref to plain Rust references
    // before entering the closure — these are `Send + Sync` and therefore
    // `Ungil`. No Python state is touched inside.
    let portfolio_ref: &finstack_quant_portfolio::Portfolio = portfolio;
    let market_ref: &finstack_quant_core::market_data::context::MarketContext = market;
    let valuation = py
        .detach(|| {
            finstack_quant_portfolio::valuation::value_portfolio(
                portfolio_ref,
                market_ref,
                &config,
                &options,
            )
        })
        .map_err(portfolio_to_py)?;
    Ok(PyPortfolioValuation::from_inner(valuation))
}

/// Register the valuation bindings on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyPositionValue>()?;
    m.add_class::<PyPortfolioValuation>()?;
    m.add_function(pyo3::wrap_pyfunction!(value_portfolio, m)?)?;
    Ok(())
}

crate::bindings::macros::wire_methods!(
    PyPortfolioValuation,
    finstack_quant_portfolio::valuation::PortfolioValuation,
    "PortfolioValuation",
    module = "finstack_quant.portfolio._valuation"
);

crate::bindings::macros::py_getters!(PyPositionValue |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PositionValue.position_id")]
    position_id -> String = item.inner.position_id.as_str().to_owned();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PositionValue.entity_id")]
    entity_id -> String = item.inner.entity_id.as_str().to_owned();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PositionValue.fx_rate")]
    fx_rate -> Option<f64> = item.inner.fx_rate;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PositionValue.fx_triangulated")]
    fx_triangulated -> Option<bool> = item.inner.fx_triangulated;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PositionValue.metric_scale")]
    metric_scale -> f64 = item.inner.metric_scale;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PositionValue.risk_metrics_complete")]
    risk_metrics_complete -> bool = item.inner.risk_metrics_complete;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PositionValue.risk_error")]
    risk_error -> Option<String> = item.inner.risk_error.clone();
});

crate::bindings::macros::py_getters!(PyPortfolioValuation |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation.total_value")]
    total_value -> f64 = item.inner.total_base_currency.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._valuation", "PortfolioValuation.base_currency")]
    base_currency -> String = item.inner.total_base_currency.currency().to_string();
});
