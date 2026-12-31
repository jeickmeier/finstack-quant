//! Python bindings for `finstack_quant_cashflows::builder` schedule types.

use crate::bindings::cashflows::aggregation::ladder_table;
use crate::bindings::core::cashflow::PyCashFlow;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::extract::date_money_to_py;
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::macros::{plot_accessor, py_getters, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowSchedule, Opening,
    merge_cashflow_schedules as rust_merge_cashflow_schedules,
};
use pyo3::prelude::*;

use super::orchestrator::PyCashFlowBuilder;

use crate::bindings::cashflows::fixings::PyProjectedFixing;

#[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowMeta")]
#[pyclass(
    name = "CashFlowMeta",
    module = "finstack_quant.cashflows.builder",
    frozen
)]
#[derive(Clone, Debug)]
pub struct PyCashFlowMeta {
    /// Inner schedule metadata.
    pub(crate) inner: CashFlowMeta,
}

#[pymethods]
impl PyCashFlowMeta {
    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowMeta.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, representation, calendar_ids=(), commitment=None, issue_date=None, maturity=None, projected_fixings=(), retained_fixings=None, overnight_coupons=(), coupon_calculations=())"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let fields = match fields {
            Some(fields) => fields.clone(),
            None => pyo3::types::PyDict::new(py),
        };
        Ok(Self {
            inner: py_to_serde(py, fields.as_any(), "CashFlowMeta")?,
        })
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowMeta.retained_fixings")]
    #[getter]
    fn retained_fixings<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.retained_fixings)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowMeta.overnight_coupons")]
    #[getter]
    fn overnight_coupons<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.overnight_coupons)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowMeta.coupon_calculations")]
    #[getter]
    fn coupon_calculations<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.coupon_calculations)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowMeta.issue_date")]
    #[getter]
    fn issue_date<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        crate::bindings::date_utils::opt_date_to_py(py, self.inner.issue_date)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowMeta.maturity")]
    #[getter]
    fn maturity<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        crate::bindings::date_utils::opt_date_to_py(py, self.inner.maturity)
    }
}

crate::bindings::macros::serde_repr!(PyCashFlowMeta, "CashFlowMeta");

py_getters!(PyCashFlowMeta("CashFlowMeta", module = "finstack_quant.cashflows.builder._schedule") |s| {
    representation -> PyResult<String> = crate::bindings::extract::tag(&s.inner.representation);
    calendar_ids -> Vec<String> = s.inner.calendar_ids.clone();
    commitment -> Option<PyMoney> = s.inner.commitment.map(PyMoney::from_inner);
    projected_fixings -> Vec<PyProjectedFixing> = s.inner
        .projected_fixings
        .iter()
        .cloned()
        .map(|inner| PyProjectedFixing { inner })
        .collect();
});

wire_methods!(
    PyCashFlowMeta,
    CashFlowMeta,
    "CashFlowMeta",
    module = "finstack_quant.cashflows.builder._schedule"
);

#[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule")]
#[pyclass(
    name = "CashFlowSchedule",
    module = "finstack_quant.cashflows.builder",
    frozen
)]
#[derive(Clone, Debug)]
pub struct PyCashFlowSchedule {
    /// Inner canonical schedule.
    pub(crate) inner: CashFlowSchedule,
}

impl PyCashFlowSchedule {
    /// Build from an existing Rust [`CashFlowSchedule`].
    pub(crate) fn from_inner(inner: CashFlowSchedule) -> Self {
        Self { inner }
    }
}

plot_accessor!(
    PyCashFlowSchedule,
    "CashFlowSchedule",
    module = "finstack_quant.cashflows.builder._schedule"
);

wire_methods!(
    PyCashFlowSchedule,
    CashFlowSchedule,
    "CashFlowSchedule",
    module = "finstack_quant.cashflows.builder._schedule"
);

#[pymethods]
impl PyCashFlowSchedule {
    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.builder")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn builder() -> PyCashFlowBuilder {
        PyCashFlowBuilder {
            inner: CashFlowSchedule::builder(),
        }
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.from_flows")]
    #[staticmethod]
    #[pyo3(signature = (flows, opening, meta), text_signature = "(flows, opening, meta)")]
    fn from_flows(
        py: Python<'_>,
        flows: Vec<PyRef<'_, PyCashFlow>>,
        opening: Option<&Bound<'_, PyAny>>,
        meta: PyRef<'_, PyCashFlowMeta>,
    ) -> PyResult<Self> {
        let opening: Option<Opening> = opening
            .map(|value| py_to_serde(py, value, "Opening"))
            .transpose()?;
        CashFlowSchedule::from_flows(
            flows.iter().map(|f| f.inner.clone()).collect(),
            opening,
            meta.inner.clone(),
        )
        .map(Self::from_inner)
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.get_flows")]
    #[pyo3(text_signature = "($self)")]
    fn get_flows(&self) -> Vec<PyCashFlow> {
        self.inner
            .get_flows()
            .iter()
            .map(|f| PyCashFlow::from_inner(f.clone()))
            .collect()
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.coupons")]
    #[pyo3(text_signature = "($self)")]
    fn coupons(&self) -> Vec<PyCashFlow> {
        self.inner
            .coupons()
            .map(|f| PyCashFlow::from_inner(f.clone()))
            .collect()
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.dates")]
    #[pyo3(text_signature = "($self)")]
    fn dates<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        self.inner
            .dates()
            .into_iter()
            .map(|d| date_to_py(py, d))
            .collect()
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.get_opening")]
    #[pyo3(text_signature = "($self)")]
    fn get_opening<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.get_opening())
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.get_meta")]
    #[pyo3(text_signature = "($self)")]
    fn get_meta(&self) -> PyCashFlowMeta {
        PyCashFlowMeta {
            inner: self.inner.get_meta().clone(),
        }
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.validate")]
    #[pyo3(text_signature = "($self)")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.get_settlements")]
    #[pyo3(text_signature = "($self, cutoff, include_cutoff)")]
    fn get_settlements<'py>(
        &self,
        py: Python<'py>,
        cutoff: &Bound<'_, PyAny>,
        include_cutoff: bool,
    ) -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> {
        date_money_to_py(
            py,
            &self
                .inner
                .get_settlements(py_to_date(cutoff)?, include_cutoff)
                .map_err(core_to_py)?,
        )
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.outstanding_by_date")]
    #[pyo3(text_signature = "($self)")]
    fn outstanding_by_date<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> {
        date_money_to_py(py, &self.inner.outstanding_by_date().map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.calendar_year_ladder")]
    #[pyo3(text_signature = "($self)")]
    fn calendar_year_ladder(&self) -> PyResult<PyArrowTable> {
        ladder_table(&self.inner.calendar_year_ladder().map_err(core_to_py)?)
    }

    fn __repr__(&self) -> String {
        format!(
            "CashFlowSchedule(flows={}, tracked={}, representation={:?})",
            self.inner.get_flows().len(),
            self.inner.get_opening().is_some(),
            self.inner.get_meta().representation,
        )
    }
}

crate::bindings::macros::tabular_methods!(
    PyCashFlowSchedule,
    "CashFlowSchedule",
    module = "finstack_quant.cashflows.builder._schedule",
    builder = build_arrow_table,
    arg = (outstanding: bool = false)
);

impl PyCashFlowSchedule {
    fn build_arrow_table(&self, outstanding: bool) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table(outstanding).map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

#[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "merge_cashflow_schedules")]
#[pyfunction]
#[pyo3(text_signature = "(schedules)")]
pub(crate) fn merge_cashflow_schedules(
    schedules: Vec<PyRef<'_, PyCashFlowSchedule>>,
) -> PyResult<PyCashFlowSchedule> {
    rust_merge_cashflow_schedules(schedules.iter().map(|s| s.inner.clone()))
        .map(PyCashFlowSchedule::from_inner)
        .map_err(core_to_py)
}
