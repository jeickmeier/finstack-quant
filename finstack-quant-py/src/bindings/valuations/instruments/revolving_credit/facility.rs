//! Typed `RevolvingCredit` instrument class and its fluent builder.

use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::calendar::extract_business_day_convention;
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::dates::schedule::extract_stub_kind_or;
use crate::bindings::core::math::compounding::{PyCompounding, extract_compounding};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use finstack_quant_core::dates::StubKind;
use pyo3::prelude::*;

use crate::bindings::cashflows::builder::schedule::PyCashFlowSchedule;
use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::schedule::PyStubKind;
use crate::bindings::core::dates::tenor::PyTenor;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::json_bridge::{opt_py_to_serde, py_to_serde};
use crate::bindings::valuations::convert::attributes_from_py;
use crate::errors::core_to_py;
use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
    CorporateBorrowingBaseSpec, DrawRepaySpec, OveradvancePolicy, RevolverTermOutSpec,
    RevolvingCredit, RevolvingCreditFees,
};

use crate::bindings::core::market_data::context::PyMarketContext;
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCreditBuilder;

py_typed_instrument!(
    PyRevolvingCredit("RevolvingCredit"),
    RevolvingCredit,
    PyRevolvingCreditBuilder("RevolvingCreditBuilder"),
    RevolvingCreditBuilder,
    module = "finstack_quant.valuations.instruments._revolving_credit.facility",
    seed = RevolvingCredit::builder(),
    instrument_expiry,
    example,
);

#[pymethods]
impl PyRevolvingCredit {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._revolving_credit.facility", "RevolvingCredit.raw_cashflow_schedule")]
    #[pyo3(text_signature = "($self, market, as_of)")]
    fn raw_cashflow_schedule(
        &self,
        py: Python<'_>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PyCashFlowSchedule> {
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        let schedule = py
            .detach(|| self.inner.raw_cashflow_schedule(market, as_of))
            .map_err(core_to_py)?;
        Ok(PyCashFlowSchedule::from_inner(schedule))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._revolving_credit.facility", "RevolvingCredit.oid_schedule")]
    #[pyo3(text_signature = "($self)")]
    fn oid_schedule(&self) -> PyResult<super::super::term_loan::PyOidSchedule> {
        self.inner
            .oid_schedule()
            .map(super::super::term_loan::PyOidSchedule::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._revolving_credit.facility", "RevolvingCredit.weighted_average_cost_over_horizon")]
    #[pyo3(text_signature = "($self, market, as_of, horizon_end)")]
    fn weighted_average_cost_over_horizon(
        &self,
        py: Python<'_>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        horizon_end: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        let horizon_end = py_to_date(horizon_end)?;
        py.detach(|| {
            finstack_quant_valuations::instruments::fixed_income::revolving_credit::weighted_average_cost_over_horizon(
                &self.inner,
                market,
                as_of,
                horizon_end,
            )
        })
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._revolving_credit.facility", "RevolvingCredit.facility_fee_bp_at")]
    #[pyo3(text_signature = "($self, date)")]
    fn facility_fee_bp_at(&self, date: &Bound<'_, PyAny>) -> PyResult<f64> {
        self.inner
            .fees
            .facility_fee_bp_at(py_to_date(date)?)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._revolving_credit.facility", "RevolvingCredit.lc_fee_bp_at")]
    #[pyo3(text_signature = "($self, date)")]
    fn lc_fee_bp_at(&self, date: &Bound<'_, PyAny>) -> PyResult<f64> {
        self.inner
            .lc_fee_bp_at(py_to_date(date)?)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._revolving_credit.facility", "RevolvingCredit.lc_outstanding_at")]
    #[pyo3(text_signature = "($self, date)")]
    fn lc_outstanding_at(&self, date: &Bound<'_, PyAny>) -> PyResult<PyMoney> {
        self.inner
            .lc_outstanding_at(py_to_date(date)?)
            .map(PyMoney::from_inner)
            .map_err(core_to_py)
    }
}

py_getters!(PyRevolvingCredit("RevolvingCredit", module = "finstack_quant.valuations.instruments._revolving_credit.facility") |s| {
    commitment -> PyMoney = PyMoney::from_inner(s.inner.commitment);

    drawn -> PyMoney = PyMoney::from_inner(s.inner.drawn);

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    yield_basis -> PyResult<String> = label(&s.inner.yield_basis);

    frequency -> PyTenor = PyTenor::from_inner(s.inner.frequency);

    reset_frequency -> Option<PyTenor> = s.inner.reset_frequency.map(PyTenor::from_inner);

    quote_compounding -> PyCompounding = PyCompounding::from_inner(s.inner.quote_compounding);

    is_stochastic -> bool = s.inner.is_stochastic();

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    credit_curve_id -> Option<String> = s.inner.credit_curve_id.as_ref().map(ToString::to_string);

    recovery_rate -> f64 = s.inner.recovery_rate;

    leq -> f64 = s.inner.leq;

    stub -> PyStubKind = PyStubKind::from_inner(s.inner.stub);

    business_day_convention -> PyResult<String> =
        label(&s.inner.business_day_convention);

    overadvance_policy -> PyResult<String> =
        label(&s.inner.overadvance_policy);

    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);

    payment_lag_days -> u32 = s.inner.payment_lag_days;

    settlement_days -> u32 = s.inner.settlement_days;
});

py_builder_setters!(PyRevolvingCreditBuilder("RevolvingCreditBuilder", module = "finstack_quant.valuations.instruments._revolving_credit.facility") |slf| {
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    commitment(value: &PyMoney) => |b| b.commitment(value.inner);
    drawn(value: &PyMoney) => |b| b.drawn(value.inner);
    issue_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.issue_date(date);
    maturity(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.maturity(date);
    rate(value: &Bound<'_, PyAny>) {
        let spec = crate::bindings::valuations::convert::extract_rate_spec(value)?;
    } => |b| b.rate(spec);
    day_count(value: &Bound<'_, PyAny>) {
        let day_count = extract_day_count(value)?;
    } => |b| b.day_count(day_count);
    yield_basis(value: &str) {
        let basis = parse_label(value, "yield_basis")?;
    } => |b| b.yield_basis(basis);
    quote_compounding(value: &Bound<'_, PyAny>) {
        let compounding = extract_compounding(value)?;
    } => |b| b.quote_compounding(compounding);
    frequency(value: &Bound<'_, PyAny>) {
        let tenor = crate::bindings::core::dates::tenor::extract_tenor(value)?;
    } => |b| b.frequency(tenor);
    #[pyo3(signature = (value))]
    reset_frequency(value: Option<&Bound<'_, PyAny>>) {
        let tenor = value.map(crate::bindings::core::dates::tenor::extract_tenor).transpose()?;
    } => |b| b.reset_frequency_opt(tenor);
    fees(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let fees: RevolvingCreditFees = py_to_serde(py, value, "fees")?;
    } => |b| b.fees(fees);
    commitment_steps(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let steps: Vec<
            finstack_quant_valuations::instruments::fixed_income::loan_terms::CommitmentStep,
        > = py_to_serde(py, value, "commitment_steps")?;
    } => |b| b.commitment_steps(steps);
    scheduled_fees(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let fees: Vec<
            finstack_quant_valuations::instruments::fixed_income::loan_terms::ScheduledFee,
        > = py_to_serde(py, value, "scheduled_fees")?;
    } => |b| b.scheduled_fees(fees);
    #[pyo3(signature = (value))]
    oid_eir(py: Python<'py>, value: Option<&Bound<'_, PyAny>>) {
        let spec: Option<
            finstack_quant_valuations::instruments::fixed_income::loan_terms::OidEirSpec,
        > = opt_py_to_serde(py, value, "oid_eir")?;
    } => |b| b.oid_eir_opt(spec);
    #[pyo3(signature = (value))]
    lc(py: Python<'py>, value: Option<&Bound<'_, PyAny>>) {
        let lc: Option<
            finstack_quant_valuations::instruments::fixed_income::loan_terms::LetterOfCreditSpec,
        > = opt_py_to_serde(py, value, "lc")?;
    } => |b| b.lc_opt(lc);
    #[pyo3(signature = (value))]
    borrowing_base(py: Python<'py>, value: Option<&Bound<'_, PyAny>>) {
        let bb: Option<CorporateBorrowingBaseSpec> = opt_py_to_serde(py, value, "borrowing_base")?;
    } => |b| b.borrowing_base_opt(bb);
    overadvance_policy(value: &str) {
        let policy: OveradvancePolicy = parse_label(value, "overadvance_policy")?;
    } => |b| b.overadvance_policy(policy);
    #[pyo3(signature = (value))]
    term_out(py: Python<'py>, value: Option<&Bound<'_, PyAny>>) {
        let term_out: Option<RevolverTermOutSpec> = opt_py_to_serde(py, value, "term_out")?;
    } => |b| b.term_out_opt(term_out);
    margin_steps(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let steps: Vec<
            finstack_quant_valuations::instruments::fixed_income::loan_terms::MarginStep,
        > = py_to_serde(py, value, "margin_steps")?;
    } => |b| b.margin_steps(steps);
    draw_repay_spec(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: DrawRepaySpec = py_to_serde(py, value, "draw_repay_spec")?;
    } => |b| b.draw_repay_spec(spec);
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value.to_string()));
    #[pyo3(signature = (value))]
    credit_curve_id(value: Option<&str>) => |b| b.credit_curve_id_opt(value.map(|v| CurveId::new(v.to_string())));
    recovery_rate(value: f64) => |b| b.recovery_rate(value);
    leq(value: f64) => |b| b.leq(value);
    stub(value: &Bound<'_, PyAny>) {
        let stub = extract_stub_kind_or(value, StubKind::ShortFront)?;
    } => |b| b.stub(stub);
    business_day_convention(value: &Bound<'_, PyAny>) {
        let convention = extract_business_day_convention(value)?;
    } => |b| b.business_day_convention(convention);
    #[pyo3(signature = (value))]
    calendar_id(value: Option<String>) => |b| b.calendar_id_opt(value.map(Into::into));
    payment_lag_days(value: u32) => |b| b.payment_lag_days(value);
    settlement_days(value: u32) => |b| b.settlement_days(value);
    attributes(value: &Bound<'_, PyAny>) {
        let attributes = attributes_from_py(value)?;
    } => |b| b.attributes(attributes);
});

py_py_getters!(PyRevolvingCredit("RevolvingCredit", module = "finstack_quant.valuations.instruments._revolving_credit.facility") |s, py, 'py| {
    issue_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.issue_date);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    rate -> PyResult<Bound<'py, PyAny>> = crate::bindings::valuations::convert::rate_spec_to_py(py, &s.inner.rate);
    fees -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.fees);
    commitment_steps -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.commitment_steps);
    margin_steps -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.margin_steps);
    scheduled_fees -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.scheduled_fees);
    oid_eir -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .oid_eir
            .as_ref())
    };
    lc -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .lc
            .as_ref())
    };
    borrowing_base -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .borrowing_base
            .as_ref())
    };
    term_out -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::json_bridge::opt_serde_to_py(py, s.inner
            .term_out
            .as_ref())
    };
    draw_repay_spec -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.draw_repay_spec);
});
