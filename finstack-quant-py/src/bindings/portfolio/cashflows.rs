//! Python bindings for `aggregate_full_cashflows` and `PortfolioCashflows`.

use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::tabular_methods;
use crate::bindings::portfolio::container::PyPortfolio;
use crate::bindings::table_builders::TableBuilder;
use crate::errors::portfolio_to_py;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::types::CurveId;
use indexmap::IndexMap;
use pyo3::prelude::*;
use pyo3::types::PyAny;
use pyo3::types::PyDict;
use pyo3::types::PyModule;
use std::collections::HashMap;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflowPositionSummary")]
#[pyclass(
    name = "PortfolioCashflowPositionSummary",
    module = "finstack_quant.portfolio",
    frozen
)]
pub(crate) struct PyPortfolioCashflowPositionSummary {
    inner: finstack_quant_portfolio::cashflows::PortfolioCashflowPositionSummary,
}

crate::bindings::macros::serde_repr!(
    PyPortfolioCashflowPositionSummary,
    "PortfolioCashflowPositionSummary"
);

#[pymethods]
impl PyPortfolioCashflowPositionSummary {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflowPositionSummary.representation")]
    #[getter]
    fn representation(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner.representation)
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflows")]
#[pyclass(
    name = "PortfolioCashflows",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyPortfolioCashflows {
    pub(crate) inner: finstack_quant_portfolio::cashflows::PortfolioCashflows,
}

impl PyPortfolioCashflows {
    pub(crate) fn from_inner(
        inner: finstack_quant_portfolio::cashflows::PortfolioCashflows,
    ) -> Self {
        Self { inner }
    }

    fn collapse(
        &self,
        py: Python<'_>,
        market: PyRef<'_, PyMarketContext>,
        base_currency: &Bound<'_, PyAny>,
        as_of: &Bound<'_, PyAny>,
        discount_curves: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<
        IndexMap<
            finstack_quant_core::dates::Date,
            IndexMap<finstack_quant_core::cashflow::CFKind, finstack_quant_core::money::Money>,
        >,
    > {
        let market = &market.inner;
        let ccy = extract_currency(base_currency)?;
        let as_of_date = py_to_date(as_of)?;
        let curves = extract_discount_curve_map(discount_curves)?;
        let market_ref: &finstack_quant_core::market_data::context::MarketContext = market;
        let cashflows = &self.inner;
        py.detach(|| {
            cashflows.collapse_to_base_by_date_kind(market_ref, ccy, as_of_date, curves.as_ref())
        })
        .map_err(portfolio_to_py)
    }
}

#[pymethods]
impl PyPortfolioCashflows {
    fn __len__(&self) -> usize {
        self.inner.events.len()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflows.events")]
    #[getter]
    fn events<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.events)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflows.by_position")]
    #[getter]
    fn by_position<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.by_position)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflows.by_date")]
    #[getter]
    fn by_date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.by_date)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflows.position_summaries")]
    #[getter]
    fn position_summaries<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let summaries = PyDict::new(py);
        for (id, item) in &self.inner.position_summaries {
            let summary = Py::new(
                py,
                PyPortfolioCashflowPositionSummary {
                    inner: item.clone(),
                },
            )?;
            summaries.set_item(id.as_str(), summary)?;
        }
        Ok(summaries)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflows.issues")]
    #[getter]
    fn issues<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.issues)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflows.fx_collapse_policy")]
    #[getter]
    fn fx_collapse_policy(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner.fx_collapse_policy)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflows.to_issues_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_issues_table(&self) -> PyResult<PyArrowTable> {
        let issues = &self.inner.issues;
        let position_ids: Vec<String> = issues
            .iter()
            .map(|i| i.position_id.as_str().to_owned())
            .collect();
        let instrument_ids: Vec<String> = issues
            .iter()
            .map(|i| i.instrument_id.as_str().to_owned())
            .collect();
        let instrument_types: Vec<String> = issues
            .iter()
            .map(|i| i.instrument_type.to_string())
            .collect();
        let messages: Vec<String> = issues.iter().map(|i| i.message.clone()).collect();
        TableBuilder::new()
            .utf8("position_id", position_ids)?
            .utf8("instrument_id", instrument_ids)?
            .utf8("instrument_type", instrument_types)?
            .utf8("message", messages)?
            .build()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflows.net_in_currency_by_date")]
    #[pyo3(text_signature = "($self, currency)")]
    fn net_in_currency_by_date(&self, currency: &Bound<'_, PyAny>) -> PyResult<Vec<(String, f64)>> {
        let ccy = extract_currency(currency)?;
        let rows = self
            .inner
            .net_in_currency_by_date(ccy)
            .map_err(portfolio_to_py)?;
        Ok(rows
            .into_iter()
            .map(|(date, amount)| (date.to_string(), amount))
            .collect())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflows.collapse_to_base_by_date_kind")]
    #[pyo3(signature = (market, base_currency, as_of, discount_curves=None))]
    fn collapse_to_base_by_date_kind<'py>(
        &self,
        py: Python<'py>,
        market: PyRef<'py, PyMarketContext>,
        base_currency: &Bound<'py, PyAny>,
        as_of: &Bound<'py, PyAny>,
        discount_curves: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<PyArrowTable> {
        let collapsed = self.collapse(py, market, base_currency, as_of, discount_curves)?;
        let mut dates = Vec::new();
        let mut kinds = Vec::new();
        let mut amounts = Vec::new();
        let mut currencies = Vec::new();
        for (date, per_kind) in &collapsed {
            for (kind, money) in per_kind {
                dates.push(date.to_string());
                kinds.push(kind.to_string());
                amounts.push(money.amount());
                currencies.push(money.currency().to_string());
            }
        }
        TableBuilder::new()
            .utf8("date", dates)?
            .utf8("kind", kinds)?
            .f64("amount", amounts)?
            .utf8("currency", currencies)?
            .build()
    }

    fn __repr__(&self) -> String {
        format!(
            "PortfolioCashflows(events={}, positions={}, issues={})",
            self.inner.events.len(),
            self.inner.by_position.len(),
            self.inner.issues.len(),
        )
    }
}

impl PyPortfolioCashflows {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let events = &self.inner.events;
        let position_ids: Vec<String> = events
            .iter()
            .map(|e| e.position_id.as_str().to_owned())
            .collect();
        let instrument_ids: Vec<String> = events
            .iter()
            .map(|e| e.instrument_id.as_str().to_owned())
            .collect();
        let instrument_types: Vec<String> = events
            .iter()
            .map(|e| e.instrument_type.to_string())
            .collect();
        let dates: Vec<String> = events.iter().map(|e| e.date.to_string()).collect();
        let amounts: Vec<f64> = events.iter().map(|e| e.amount.amount()).collect();
        let currencies: Vec<String> = events
            .iter()
            .map(|e| e.amount.currency().to_string())
            .collect();
        let kinds: Vec<String> = events.iter().map(|e| e.kind.to_string()).collect();
        let reset_dates: Vec<Option<String>> = events
            .iter()
            .map(|e| e.reset_date.map(|d| d.to_string()))
            .collect();
        let accrual_factors: Vec<f64> = events.iter().map(|e| e.accrual_factor).collect();
        let rates: Vec<Option<f64>> = events.iter().map(|e| e.rate).collect();

        TableBuilder::new()
            .utf8("position_id", position_ids)?
            .utf8("instrument_id", instrument_ids)?
            .utf8("instrument_type", instrument_types)?
            .utf8("date", dates)?
            .f64("amount", amounts)?
            .utf8("currency", currencies)?
            .utf8("kind", kinds)?
            .nullable_utf8("reset_date", reset_dates)?
            .f64("accrual_factor", accrual_factors)?
            .nullable_f64("rate", rates)?
            .build()
    }
}

tabular_methods!(
    PyPortfolioCashflows,
    "PortfolioCashflows",
    module = "finstack_quant.portfolio._cashflows"
);

fn extract_discount_curve_map(
    discount_curves: Option<&Bound<'_, PyDict>>,
) -> PyResult<Option<HashMap<Currency, CurveId>>> {
    let Some(dict) = discount_curves else {
        return Ok(None);
    };
    let mut map = HashMap::with_capacity(dict.len());
    for (key, value) in dict.iter() {
        let currency = extract_currency(&key)?;
        let curve_id: String = value.extract()?;
        map.insert(currency, CurveId::new(curve_id));
    }
    Ok(Some(map))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "aggregate_full_cashflows")]
#[pyfunction]
#[pyo3(signature = (portfolio, market, allow_partial=None))]
fn aggregate_full_cashflows(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    market: PyRef<'_, PyMarketContext>,
    allow_partial: Option<bool>,
) -> PyResult<PyPortfolioCashflows> {
    let portfolio = &portfolio.inner;
    let market = &market.inner;
    let portfolio_ref: &finstack_quant_portfolio::Portfolio = portfolio;
    let market_ref: &finstack_quant_core::market_data::context::MarketContext = market;
    let mut options = finstack_quant_portfolio::cashflows::CashflowAggregationOptions::default();
    if let Some(allow_partial) = allow_partial {
        options.allow_partial = allow_partial;
    }
    let cashflows = py
        .detach(|| {
            finstack_quant_portfolio::cashflows::aggregate_full_cashflows(
                portfolio_ref,
                market_ref,
                &options,
            )
        })
        .map_err(portfolio_to_py)?;
    Ok(PyPortfolioCashflows::from_inner(cashflows))
}

/// Register the cashflows bindings on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyPortfolioCashflows>()?;
    m.add_class::<PyPortfolioCashflowPositionSummary>()?;
    m.add_function(pyo3::wrap_pyfunction!(aggregate_full_cashflows, m)?)?;
    Ok(())
}

crate::bindings::macros::wire_methods!(
    PyPortfolioCashflowPositionSummary,
    finstack_quant_portfolio::cashflows::PortfolioCashflowPositionSummary,
    "PortfolioCashflowPositionSummary",
    module = "finstack_quant.portfolio._cashflows"
);

crate::bindings::macros::wire_methods!(
    PyPortfolioCashflows,
    finstack_quant_portfolio::cashflows::PortfolioCashflows,
    "PortfolioCashflows",
    module = "finstack_quant.portfolio._cashflows"
);

crate::bindings::macros::py_getters!(PyPortfolioCashflowPositionSummary |item| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflowPositionSummary.position_id")]
    position_id -> &str = item.inner.position_id.as_str();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflowPositionSummary.instrument_id")]
    instrument_id -> &str = &item.inner.instrument_id;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflowPositionSummary.instrument_type")]
    instrument_type -> &str = item.inner.instrument_type.as_str();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflowPositionSummary.event_count")]
    event_count -> usize = item.inner.event_count;
});
