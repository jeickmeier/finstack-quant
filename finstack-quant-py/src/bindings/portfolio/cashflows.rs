//! Python bindings for `aggregate_full_cashflows` and `PortfolioCashflows`.

use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods,
    wire_methods,
};
use crate::bindings::portfolio::container::PyPortfolio;
use crate::errors::{core_to_py, portfolio_to_py};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::types::CurveId;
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

serde_repr!(
    PyPortfolioCashflowPositionSummary,
    "PortfolioCashflowPositionSummary"
);
wire_methods!(
    PyPortfolioCashflowPositionSummary,
    finstack_quant_portfolio::cashflows::PortfolioCashflowPositionSummary,
    "PortfolioCashflowPositionSummary",
    module = "finstack_quant.portfolio._cashflows"
);
py_getters!(PyPortfolioCashflowPositionSummary("PortfolioCashflowPositionSummary", module = "finstack_quant.portfolio._cashflows") |s| {
    position_id -> &str = s.inner.position_id.as_str();
    instrument_id -> &str = &s.inner.instrument_id;
    instrument_type -> &str = s.inner.instrument_type.as_str();
    event_count -> usize = s.inner.event_count;
    representation -> PyResult<String> = crate::bindings::extract::label(&s.inner.representation);
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflows")]
#[pyclass(
    name = "PortfolioCashflows",
    module = "finstack_quant.portfolio",
    frozen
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
}

plot_accessor!(
    PyPortfolioCashflows,
    "PortfolioCashflows",
    module = "finstack_quant.portfolio._cashflows"
);

wire_methods!(
    PyPortfolioCashflows,
    finstack_quant_portfolio::cashflows::PortfolioCashflows,
    "PortfolioCashflows",
    module = "finstack_quant.portfolio._cashflows"
);
py_getters!(PyPortfolioCashflows("PortfolioCashflows", module = "finstack_quant.portfolio._cashflows") |s| {
    fx_collapse_policy -> PyResult<String> = crate::bindings::extract::label(&s.inner.fx_collapse_policy);
});
py_py_getters!(PyPortfolioCashflows("PortfolioCashflows", module = "finstack_quant.portfolio._cashflows") |s, py, 'py| {
    position_summaries -> PyResult<Bound<'py, PyDict>> = {
        let summaries = PyDict::new(py);
        for (id, item) in &s.inner.position_summaries {
            let summary = Py::new(
                py,
                PyPortfolioCashflowPositionSummary {
                    inner: item.clone(),
                },
            )?;
            summaries.set_item(id.as_str(), summary)?;
        }
        Ok(summaries)
    };
});
serde_getters!(
    PyPortfolioCashflows(
        "PortfolioCashflows",
        module = "finstack_quant.portfolio._cashflows"
    ) | s
        | {
            events = &s.inner.events;
            by_position = &s.inner.by_position;
            by_date = &s.inner.by_date;
            issues = &s.inner.issues;
        }
);
serde_repr!(PyPortfolioCashflows, "PortfolioCashflows");

#[pymethods]
impl PyPortfolioCashflows {
    fn __len__(&self) -> usize {
        self.inner.events.len()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflows.to_position_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_position_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_position_table().map_err(core_to_py)?)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "PortfolioCashflows.to_issues_table")]
    #[pyo3(text_signature = "($self)")]
    fn to_issues_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_issues_table().map_err(core_to_py)?)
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
    #[pyo3(signature = (market, base_currency, as_of, discount_curves))]
    fn collapse_to_base_by_date_kind<'py>(
        &self,
        py: Python<'py>,
        market: PyRef<'py, PyMarketContext>,
        base_currency: &Bound<'py, PyAny>,
        as_of: &Bound<'py, PyAny>,
        discount_curves: &Bound<'py, PyDict>,
    ) -> PyResult<PyArrowTable> {
        let market = &market.inner;
        let ccy = extract_currency(base_currency)?;
        let as_of_date = py_to_date(as_of)?;
        let curves = extract_discount_curve_map(discount_curves)?;
        let cashflows = &self.inner;
        let table = py
            .detach(|| {
                cashflows.collapse_to_base_by_date_kind_table(market, ccy, as_of_date, &curves)
            })
            .map_err(portfolio_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

impl PyPortfolioCashflows {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyPortfolioCashflows,
    "PortfolioCashflows",
    module = "finstack_quant.portfolio._cashflows"
);

fn extract_discount_curve_map(dict: &Bound<'_, PyDict>) -> PyResult<HashMap<Currency, CurveId>> {
    let mut map = HashMap::with_capacity(dict.len());
    for (key, value) in dict.iter() {
        let currency = extract_currency(&key)?;
        let curve_id: String = value.extract()?;
        map.insert(currency, CurveId::new(curve_id));
    }
    Ok(map)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._cashflows", "aggregate_full_cashflows")]
#[pyfunction]
#[pyo3(signature = (portfolio, market, cutoff, include_cutoff, allow_partial=None))]
fn aggregate_full_cashflows(
    py: Python<'_>,
    portfolio: PyRef<'_, PyPortfolio>,
    market: PyRef<'_, PyMarketContext>,
    cutoff: &Bound<'_, PyAny>,
    include_cutoff: bool,
    allow_partial: Option<bool>,
) -> PyResult<PyPortfolioCashflows> {
    let cutoff = py_to_date(cutoff)?;
    let portfolio = &portfolio.inner;
    let market = &market.inner;
    let mut options = finstack_quant_portfolio::cashflows::CashflowAggregationOptions::default();
    if let Some(allow_partial) = allow_partial {
        options.allow_partial = allow_partial;
    }
    let cashflows = py
        .detach(|| {
            finstack_quant_portfolio::cashflows::aggregate_full_cashflows(
                portfolio,
                market,
                cutoff,
                include_cutoff,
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
