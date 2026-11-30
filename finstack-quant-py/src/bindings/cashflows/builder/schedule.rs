//! Python bindings for `finstack_quant_cashflows::builder` schedule types.

use crate::bindings::pydoc::pydoc;
use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowRow, CashFlowSchedule, CashflowRepresentation,
    merge_cashflow_schedules as rust_merge_cashflow_schedules,
};
use finstack_quant_core::types::CurveId;
use pyo3::prelude::*;
use pyo3::types::PyString;

use crate::bindings::cashflows::aggregation::PyPeriodAggregation;
use crate::bindings::core::cashflow::{PyCashFlow, extract_cf_kind};
use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::periods::PyPeriod;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::{
    is_dataframe_like, is_missing_cell, materialize_arrow_input, table_column_to_pylist,
};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::extract::{date_money_to_py, decimal_from_any, parse_label};
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::macros::{py_getters, wire_methods};
use crate::errors::{core_to_py, serde_json_to_py};

use super::orchestrator::PyCashFlowBuilder;
use super::specs::PyNotional;
use crate::bindings::cashflows::fixings::PyProjectedFixing;
use crate::bindings::core::market_data::context::PyMarketContext;

#[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowMeta")]
#[pyclass(
    name = "CashFlowMeta",
    module = "finstack_quant.cashflows.builder",
    frozen,
    skip_from_py_object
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
        signature = (representation="contractual", calendar_ids=None, commitment=None, issue_date=None, maturity=None, projected_fixings=None),
        text_signature = "(representation=\"contractual\", calendar_ids=None, commitment=None, issue_date=None, maturity=None, projected_fixings=None)"
    )]
    fn new(
        representation: &str,
        calendar_ids: Option<Vec<String>>,
        commitment: Option<PyMoney>,
        issue_date: Option<&Bound<'_, PyAny>>,
        maturity: Option<&Bound<'_, PyAny>>,
        projected_fixings: Option<Vec<PyProjectedFixing>>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: CashFlowMeta {
                projected_fixings: projected_fixings
                    .unwrap_or_default()
                    .into_iter()
                    .map(|fixing| fixing.inner)
                    .collect(),
                representation: parse_label::<CashflowRepresentation>(
                    representation,
                    "representation",
                )?,
                calendar_ids: calendar_ids.unwrap_or_default(),
                commitment: commitment.map(|m| m.inner),
                issue_date: crate::bindings::date_utils::opt_py_to_date(issue_date)?,
                maturity: crate::bindings::date_utils::opt_py_to_date(maturity)?,
            },
        })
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

py_getters! { PyCashFlowMeta |s| {
    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowMeta.representation")]
    representation -> PyResult<String> = finstack_quant_core::wire::serde_tag(&s.inner.representation).map_err(core_to_py);

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowMeta.calendar_ids")]
    calendar_ids -> Vec<String> = s.inner.calendar_ids.clone();

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowMeta.commitment")]
    commitment -> Option<PyMoney> = s.inner.commitment.map(PyMoney::from_inner);

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowMeta.projected_fixings")]
    projected_fixings -> Vec<PyProjectedFixing> = s.inner
        .projected_fixings
        .iter()
        .cloned()
        .map(|inner| PyProjectedFixing { inner })
        .collect();
}}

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
    frozen,
    skip_from_py_object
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

wire_methods!(
    PyCashFlowSchedule,
    CashFlowSchedule,
    "CashFlowSchedule",
    module = "finstack_quant.cashflows.builder._schedule",
    validate
);

/// Decode one optional structured cell of a cash-flow frame.
///
/// The frames this module writes (`to_pandas`, `to_polars`, `to_arrow`) hold
/// the structured columns as JSON text, because a table cell has no nested
/// type shared by every frame library. A string cell is therefore that wire
/// text and is decoded as JSON; a mapping cell goes through [`py_to_serde`].
fn optional_json_field<T: serde::de::DeserializeOwned + Send>(
    columns: &Option<Vec<Bound<'_, PyAny>>>,
    index: usize,
    label: &str,
) -> PyResult<Option<T>> {
    match columns.as_ref().map(|rows| &rows[index]) {
        Some(value) if !is_missing_cell(value)? => {
            if let Ok(text) = value.cast::<PyString>() {
                return serde_json::from_str(text.to_str()?)
                    .map(Some)
                    .map_err(|err| serde_json_to_py(err, &format!("invalid {label} JSON")));
            }
            py_to_serde(value.py(), value, label).map(Some)
        }
        _ => Ok(None),
    }
}

/// Extract typed [`CashFlowRow`] values from a DataFrame or Arrow table with
/// required columns ``date, amount, currency, kind, accrual_factor`` and
/// optional ``reset_date, rate, accrual, principal_delta, principal_date``.
fn extract_flow_rows(obj: &Bound<'_, PyAny>) -> PyResult<Vec<CashFlowRow>> {
    let obj = &materialize_arrow_input(obj)?;
    let missing = |name: &str| {
        crate::errors::value_error(format!(
            "cashflow DataFrame is missing required column '{name}' \
             (required: date, amount, currency, kind, accrual_factor; optional: reset_date, rate)"
        ))
    };
    let dates = table_column_to_pylist(obj, "date")?.ok_or_else(|| missing("date"))?;
    let amounts = table_column_to_pylist(obj, "amount")?.ok_or_else(|| missing("amount"))?;
    let currencies = table_column_to_pylist(obj, "currency")?.ok_or_else(|| missing("currency"))?;
    let kinds = table_column_to_pylist(obj, "kind")?.ok_or_else(|| missing("kind"))?;
    let resets = table_column_to_pylist(obj, "reset_date")?;
    let factors =
        table_column_to_pylist(obj, "accrual_factor")?.ok_or_else(|| missing("accrual_factor"))?;
    let rates = table_column_to_pylist(obj, "rate")?;
    let accruals = table_column_to_pylist(obj, "accrual")?;
    let deltas = table_column_to_pylist(obj, "principal_delta")?;
    let principal_dates = table_column_to_pylist(obj, "principal_date")?;
    let rows = dates.len();
    let optional = [
        ("reset_date", resets.as_ref().map(Vec::len)),
        ("rate", rates.as_ref().map(Vec::len)),
        ("accrual", accruals.as_ref().map(Vec::len)),
        ("principal_delta", deltas.as_ref().map(Vec::len)),
        ("principal_date", principal_dates.as_ref().map(Vec::len)),
    ];
    let required = [
        ("amount", amounts.len()),
        ("currency", currencies.len()),
        ("kind", kinds.len()),
        ("accrual_factor", factors.len()),
    ];
    for (name, len) in required.into_iter().chain(
        optional
            .into_iter()
            .filter_map(|(name, len)| len.map(|len| (name, len))),
    ) {
        if len != rows {
            return Err(crate::errors::value_error(format!(
                "cashflow DataFrame column '{name}' has {len} rows, expected {rows}"
            )));
        }
    }
    let mut out = Vec::with_capacity(rows);
    for (i, date) in dates.iter().enumerate() {
        let reset_date = match resets.as_ref().map(|r| &r[i]) {
            Some(r) if !is_missing_cell(r)? => Some(py_to_date(r)?),
            _ => None,
        };
        let rate = match rates.as_ref().map(|r| &r[i]) {
            Some(r) if !is_missing_cell(r)? => Some(r.extract()?),
            _ => None,
        };
        let principal_date = match principal_dates.as_ref().map(|d| &d[i]) {
            Some(d) if !is_missing_cell(d)? => Some(py_to_date(d)?),
            _ => None,
        };
        out.push(CashFlowRow {
            date: py_to_date(date)?,
            reset_date,
            amount: decimal_from_any(&amounts[i])?,
            currency: extract_currency(&currencies[i])?,
            kind: extract_cf_kind(&kinds[i])?,
            accrual_factor: factors[i].extract()?,
            rate,
            accrual: optional_json_field(&accruals, i, "CashFlowAccrual")?,
            principal_delta: optional_json_field(&deltas, i, "principal_delta")?,
            principal_date,
        });
    }
    Ok(out)
}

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
    #[pyo3(
        signature = (flows, notional, day_count, meta=None),
        text_signature = "(flows, notional, day_count, meta=None)"
    )]
    fn from_flows(
        flows: &Bound<'_, PyAny>,
        notional: PyRef<'_, PyNotional>,
        day_count: PyRef<'_, PyDayCount>,
        meta: Option<PyRef<'_, PyCashFlowMeta>>,
    ) -> PyResult<Self> {
        let meta = meta.map_or_else(CashFlowMeta::default, |m| m.inner.clone());
        if let Ok(typed_flows) = flows.extract::<Vec<PyRef<'_, PyCashFlow>>>() {
            let schedule = CashFlowSchedule::from_flows(
                typed_flows.iter().map(|f| f.inner.clone()).collect(),
                notional.inner.clone(),
                day_count.inner,
                meta,
            );
            schedule.validate().map_err(core_to_py)?;
            return Ok(Self::from_inner(schedule));
        }
        if is_dataframe_like(flows)? || flows.hasattr("columns")? {
            let rows = extract_flow_rows(flows)?;
            let schedule =
                CashFlowSchedule::from_rows(&rows, notional.inner.clone(), day_count.inner, meta)
                    .map_err(core_to_py)?;
            return Ok(Self::from_inner(schedule));
        }
        Err(crate::errors::type_error(
            "expected list[CashFlow] or a pandas DataFrame with columns date, amount, currency, kind",
        ))
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.with_representation")]
    #[pyo3(text_signature = "($self, representation)")]
    fn with_representation(&self, representation: &str) -> PyResult<Self> {
        Ok(Self::from_inner(self.inner.clone().with_representation(
            parse_label::<CashflowRepresentation>(representation, "representation")?,
        )))
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.with_notional")]
    #[pyo3(text_signature = "($self, notional)")]
    fn with_notional(&self, notional: PyRef<'_, PyNotional>) -> Self {
        Self::from_inner(self.inner.clone().with_notional(notional.inner.clone()))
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

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.get_notional")]
    #[pyo3(text_signature = "($self)")]
    fn get_notional(&self) -> PyNotional {
        PyNotional::from_inner(self.inner.get_notional().clone())
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.get_day_count")]
    #[pyo3(text_signature = "($self)")]
    fn get_day_count(&self) -> PyDayCount {
        PyDayCount::from_inner(self.inner.get_day_count())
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

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.scale_amounts")]
    #[pyo3(text_signature = "($self, scale)")]
    fn scale_amounts(&self, scale: f64) -> PyResult<Self> {
        self.inner
            .clone()
            .scale_amounts(scale)
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.wal")]
    #[pyo3(text_signature = "($self, as_of)")]
    fn wal(&self, as_of: &Bound<'_, PyAny>) -> PyResult<f64> {
        self.inner.wal(py_to_date(as_of)?).map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.dated_flows")]
    #[pyo3(text_signature = "($self)")]
    fn dated_flows<'py>(&self, py: Python<'py>) -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> {
        date_money_to_py(py, &self.inner.dated_flows().map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.outstanding_by_date")]
    #[pyo3(text_signature = "($self)")]
    fn outstanding_by_date<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Vec<(Bound<'py, PyAny>, PyMoney)>> {
        date_money_to_py(py, &self.inner.outstanding_by_date().map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.pv_by_period")]
    #[pyo3(signature = (periods, market, disc_curve_id, base, credit_curve_id=None))]
    fn pv_by_period<'py>(
        &self,
        py: Python<'py>,
        periods: Vec<PyRef<'_, PyPeriod>>,
        market: PyRef<'_, PyMarketContext>,
        disc_curve_id: &str,
        base: &Bound<'_, PyAny>,
        credit_curve_id: Option<&str>,
    ) -> PyResult<PyPeriodAggregation> {
        let periods: Vec<finstack_quant_core::dates::Period> =
            periods.iter().map(|p| p.inner.clone()).collect();
        let market = market.inner.clone();
        let base = py_to_date(base)?;
        let disc_id = CurveId::from(disc_curve_id);
        let hazard_id = credit_curve_id.map(CurveId::from);
        let schedule = self.inner.clone();
        py.detach(move || {
            schedule.pv_by_period(&periods, &market, &disc_id, hazard_id.as_ref(), base)
        })
        .map(PyPeriodAggregation::from_inner)
        .map_err(core_to_py)
    }

    #[doc = pydoc!("finstack_quant.cashflows.builder._schedule", "CashFlowSchedule.calendar_year_ladder")]
    #[pyo3(text_signature = "($self, pvs)")]
    fn calendar_year_ladder(&self, pvs: Vec<f64>) -> PyResult<PyArrowTable> {
        let table = self
            .inner
            .calendar_year_ladder_table(&pvs)
            .map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __repr__(&self) -> String {
        let notional = self.inner.get_notional();
        format!(
            "CashFlowSchedule(flows={}, notional={} {}, day_count='{}', representation='{}')",
            self.inner.get_flows().len(),
            notional.initial.amount(),
            notional.initial.currency(),
            self.inner.get_day_count(),
            // Unit-variant tags always serialize; the fallback only keeps repr infallible.
            finstack_quant_core::wire::serde_tag(&self.inner.get_meta().representation)
                .unwrap_or_default(),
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
#[pyo3(text_signature = "(schedules, notional, day_count)")]
pub(crate) fn merge_cashflow_schedules(
    schedules: Vec<PyRef<'_, PyCashFlowSchedule>>,
    notional: PyRef<'_, PyNotional>,
    day_count: PyRef<'_, PyDayCount>,
) -> PyCashFlowSchedule {
    let inner = rust_merge_cashflow_schedules(
        schedules.iter().map(|s| s.inner.clone()),
        notional.inner.clone(),
        day_count.inner,
    );
    PyCashFlowSchedule::from_inner(inner)
}
