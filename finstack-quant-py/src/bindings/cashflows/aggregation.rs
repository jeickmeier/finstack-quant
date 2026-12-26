//! Python bindings for `finstack_quant_cashflows::aggregation`.

use crate::bindings::pydoc::pydoc;
use finstack_quant_cashflows::aggregation::{
    CalendarYearCash, PeriodAggregation, aggregate_by_period,
    calendar_year_ladder as rust_calendar_year_ladder, calendar_year_ladder_table,
    cash_total as rust_cash_total,
};
use finstack_quant_core::dates::PeriodId;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyModule};

use crate::bindings::core::cashflow::PyCashFlow;
use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::dates::periods::PyPeriod;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::extract_dated_flows;
use crate::bindings::macros::{py_getters, tabular_methods, wire_methods};
use crate::errors::core_to_py;

#[doc = pydoc!("finstack_quant.cashflows.aggregation", "PeriodAggregation")]
#[pyclass(
    name = "PeriodAggregation",
    module = "finstack_quant.cashflows.aggregation",
    frozen
)]
#[derive(Clone, Debug)]
pub struct PyPeriodAggregation {
    /// Inner nested totals.
    pub(crate) inner: PeriodAggregation,
}

fn parse_period(label: &str) -> PyResult<PeriodId> {
    label.parse().map_err(core_to_py)
}

impl PyPeriodAggregation {
    /// Build from an existing Rust [`PeriodAggregation`].
    pub(crate) fn from_inner(inner: PeriodAggregation) -> Self {
        Self { inner }
    }

    fn period_dict<'py>(
        py: Python<'py>,
        per_currency: &indexmap::IndexMap<
            finstack_quant_core::currency::Currency,
            finstack_quant_core::money::Money,
        >,
    ) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for (currency, amount) in per_currency {
            out.set_item(currency.to_string(), PyMoney::from_inner(*amount))?;
        }
        Ok(out)
    }
}

wire_methods!(
    PyPeriodAggregation,
    PeriodAggregation,
    "PeriodAggregation",
    module = "finstack_quant.cashflows.aggregation"
);

py_getters!(PyPeriodAggregation("PeriodAggregation", module = "finstack_quant.cashflows.aggregation") |s| {
    periods -> Vec<String> = s.inner.keys().map(ToString::to_string).collect();
});

#[pymethods]
impl PyPeriodAggregation {
    #[doc = pydoc!("finstack_quant.cashflows.aggregation", "PeriodAggregation.get_period")]
    #[pyo3(text_signature = "($self, period)")]
    fn get_period<'py>(
        &self,
        py: Python<'py>,
        period: &str,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        self.inner
            .get_period(parse_period(period)?)
            .map(|per_currency| Self::period_dict(py, per_currency))
            .transpose()
    }

    #[doc = pydoc!("finstack_quant.cashflows.aggregation", "PeriodAggregation.get_amount")]
    #[pyo3(text_signature = "($self, period, currency)")]
    fn get_amount(&self, period: &str, currency: &Bound<'_, PyAny>) -> PyResult<Option<PyMoney>> {
        let currency = extract_currency(currency)?;
        Ok(self
            .inner
            .get_amount(parse_period(period)?, currency)
            .map(PyMoney::from_inner))
    }

    #[doc = pydoc!("finstack_quant.cashflows.aggregation", "PeriodAggregation.to_dict")]
    #[pyo3(text_signature = "($self)")]
    fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for (period_id, per_currency) in self.inner.iter() {
            out.set_item(period_id.to_string(), Self::period_dict(py, per_currency)?)?;
        }
        Ok(out)
    }

    #[doc = pydoc!("finstack_quant.cashflows.aggregation", "PeriodAggregation.__getitem__")]
    fn __getitem__<'py>(&self, py: Python<'py>, period: &str) -> PyResult<Bound<'py, PyDict>> {
        self.inner
            .get_period(parse_period(period)?)
            .map(|per_currency| Self::period_dict(py, per_currency))
            .unwrap_or_else(|| {
                Err(crate::errors::key_error(format!(
                    "no flows in period '{period}'"
                )))
            })
    }

    #[doc = pydoc!("finstack_quant.cashflows.aggregation", "PeriodAggregation.__contains__")]
    fn __contains__(&self, period: &str) -> bool {
        period
            .parse()
            .is_ok_and(|period| self.inner.get_period(period).is_some())
    }

    #[doc = pydoc!("finstack_quant.cashflows.aggregation", "PeriodAggregation.__len__")]
    fn __len__(&self) -> usize {
        self.inner.len()
    }

    fn __repr__(&self) -> String {
        format!(
            "PeriodAggregation(periods={:?}, cells={})",
            self.periods(),
            self.inner.rows().len()
        )
    }
}

impl PyPeriodAggregation {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyPeriodAggregation,
    "PeriodAggregation",
    module = "finstack_quant.cashflows.aggregation"
);

#[doc = pydoc!("finstack_quant.cashflows.aggregation", "aggregate_by_period")]
#[pyfunction(name = "aggregate_by_period")]
#[pyo3(text_signature = "(flows, periods)")]
fn py_aggregate_by_period<'py>(
    py: Python<'py>,
    flows: Vec<(Bound<'py, PyAny>, PyMoney)>,
    periods: Vec<PyRef<'py, PyPeriod>>,
) -> PyResult<PyPeriodAggregation> {
    let flows = extract_dated_flows(flows)?;
    let periods: Vec<finstack_quant_core::dates::Period> =
        periods.iter().map(|p| p.inner.clone()).collect();
    py.detach(move || aggregate_by_period(&flows, &periods))
        .map(PyPeriodAggregation::from_inner)
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.cashflows.aggregation", "cash_total")]
#[pyfunction]
#[pyo3(text_signature = "(flows, currency)")]
fn cash_total(
    py: Python<'_>,
    flows: Vec<(Bound<'_, PyAny>, PyMoney)>,
    currency: &Bound<'_, PyAny>,
) -> PyResult<PyMoney> {
    let flows = extract_dated_flows(flows)?;
    let currency = extract_currency(currency)?;
    py.detach(move || rust_cash_total(&flows, currency))
        .map(PyMoney::from_inner)
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.cashflows.aggregation", "calendar_year_ladder")]
#[pyfunction]
#[pyo3(text_signature = "(flows)")]
fn calendar_year_ladder(flows: Vec<PyRef<'_, PyCashFlow>>) -> PyResult<PyArrowTable> {
    let rows =
        rust_calendar_year_ladder(flows.iter().map(|flow| &flow.inner)).map_err(core_to_py)?;
    ladder_table(&rows)
}

/// Columnar view shared with the schedule method.
pub(crate) fn ladder_table(rows: &[CalendarYearCash]) -> PyResult<PyArrowTable> {
    PyArrowTable::from_envelope(&calendar_year_ladder_table(rows).map_err(core_to_py)?)
}

/// Register the `finstack_quant.cashflows.aggregation` submodule.
pub(crate) fn register(py: Python<'_>, parent: &Bound<'_, PyModule>) -> PyResult<()> {
    let module = crate::bindings::module_utils::new_submodule(parent, "aggregation")?;
    module.setattr(
        "__doc__",
        pydoc!("finstack_quant.cashflows.aggregation", "__module__"),
    )?;
    module.add_class::<PyPeriodAggregation>()?;
    module.add_function(wrap_pyfunction!(py_aggregate_by_period, &module)?)?;
    module.add_function(wrap_pyfunction!(cash_total, &module)?)?;
    module.add_function(wrap_pyfunction!(calendar_year_ladder, &module)?)?;

    let all = PyList::new(
        py,
        [
            "PeriodAggregation",
            "aggregate_by_period",
            "calendar_year_ladder",
            "cash_total",
        ],
    )?;
    module.setattr("__all__", all)?;

    crate::bindings::module_utils::attach_submodule(parent, &module)?;
    Ok(())
}
