//! Typed `RevolvingCredit` instrument class and its fluent builder.

use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::calendar::extract_business_day_convention;
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::dates::schedule::extract_stub_kind_or;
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
use crate::bindings::module_utils::{opt_py_to_serde, py_to_serde};
use crate::bindings::valuations::convert::{attributes_from_py, money_from_py};
use crate::errors::core_to_py;
use finstack_quant_cashflows::CashflowScheduleSource;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::{
    DrawRepaySpec, RevolvingCredit, RevolvingCreditFees,
};

use super::PyEnhancedMonteCarloResult;

use crate::bindings::core::market_data::context::PyMarketContext;
use finstack_quant_valuations::instruments::fixed_income::revolving_credit::RevolvingCreditBuilder;

py_typed_instrument!(
    PyRevolvingCredit("RevolvingCredit"),
    RevolvingCredit,
    PyRevolvingCreditBuilder("RevolvingCreditBuilder"),
    RevolvingCreditBuilder,
    RevolvingCredit,
    module = "finstack_quant.valuations.instruments._revolving_credit.facility",
    seed = RevolvingCredit::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyRevolvingCredit {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._revolving_credit.facility", "RevolvingCredit.example")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example() -> PyResult<Self> {
        RevolvingCredit::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._revolving_credit.facility", "RevolvingCredit.price_with_paths")]
    #[pyo3(text_signature = "($self, market, as_of)")]
    fn price_with_paths(
        &self,
        py: Python<'_>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PyEnhancedMonteCarloResult> {
        let market = market.inner.clone();
        let as_of = py_to_date(as_of)?;
        let facility = self.inner.clone();
        let inner = py
            .detach(move || facility.price_with_paths(&market, as_of))
            .map_err(core_to_py)?;
        Ok(PyEnhancedMonteCarloResult { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._revolving_credit.facility", "RevolvingCredit.raw_cashflow_schedule")]
    #[pyo3(text_signature = "($self, market, as_of)")]
    fn raw_cashflow_schedule(
        &self,
        py: Python<'_>,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PyCashFlowSchedule> {
        let market = market.inner.clone();
        let as_of = py_to_date(as_of)?;
        let facility = self.inner.clone();
        let schedule = py
            .detach(move || facility.raw_cashflow_schedule(&market, as_of))
            .map_err(core_to_py)?;
        Ok(PyCashFlowSchedule::from_inner(schedule))
    }
}

py_instrument_getters!(PyRevolvingCredit("RevolvingCredit", module = "finstack_quant.valuations.instruments._revolving_credit.facility") |s| {
    commitment -> PyMoney = PyMoney::from_inner(s.inner.commitment);

    drawn -> PyMoney = PyMoney::from_inner(s.inner.drawn);

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    yield_basis -> PyResult<String> = label(&s.inner.yield_basis);

    frequency -> PyTenor = PyTenor::from_inner(s.inner.frequency);

    quote_compounding -> String = s.inner.quote_compounding.to_string();

    is_stochastic -> bool = s.inner.is_stochastic();

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    credit_curve_id -> Option<String> = s.inner.credit_curve_id.as_ref().map(ToString::to_string);

    recovery_rate -> f64 = s.inner.recovery_rate;

    leq -> f64 = s.inner.leq;

    stub -> PyStubKind = PyStubKind::from_inner(s.inner.stub);

    business_day_convention -> PyResult<String> =
        label(&s.inner.business_day_convention);

    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);

    payment_lag_days -> u32 = s.inner.payment_lag_days;

    settlement_days -> u32 = s.inner.settlement_days;
});

py_builder_setters!(PyRevolvingCreditBuilder("RevolvingCreditBuilder", module = "finstack_quant.valuations.instruments._revolving_credit.facility") |slf| {
    #[pyo3(text_signature = "($self, value)")]
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    commitment(value: &Bound<'_, PyAny>) {
        let money = money_from_py(value, "commitment")?;
    } => |b| b.commitment(money);
    #[pyo3(text_signature = "($self, value)")]
    drawn(value: &Bound<'_, PyAny>) {
        let money = money_from_py(value, "drawn")?;
    } => |b| b.drawn(money);
    #[pyo3(text_signature = "($self, value)")]
    issue_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.issue_date(date);
    #[pyo3(text_signature = "($self, value)")]
    maturity(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.maturity(date);
    #[pyo3(text_signature = "($self, value)")]
    rate(value: &Bound<'_, PyAny>) {
        let spec = crate::bindings::valuations::convert::extract_rate_spec(value)?;
    } => |b| b.rate(spec);
    #[pyo3(text_signature = "($self, value)")]
    day_count(value: &Bound<'_, PyAny>) {
        let day_count = extract_day_count(value)?;
    } => |b| b.day_count(day_count);
    #[pyo3(text_signature = "($self, value)")]
    yield_basis(value: &str) {
        let basis = parse_label(value, "yield_basis")?;
    } => |b| b.yield_basis(basis);
    #[pyo3(text_signature = "($self, value)")]
    quote_compounding(value: &str) {
        let compounding: finstack_quant_core::math::Compounding =
            value.parse().map_err(crate::errors::core_to_py)?;
    } => |b| b.quote_compounding(compounding);
    #[pyo3(text_signature = "($self, value)")]
    frequency(value: &Bound<'_, PyAny>) {
        let tenor = crate::bindings::core::dates::tenor::extract_tenor(value)?;
    } => |b| b.frequency(tenor);
    #[pyo3(text_signature = "($self, value)")]
    fees(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let fees: RevolvingCreditFees = py_to_serde(py, value, "fees")?;
    } => |b| b.fees(fees);
    #[pyo3(text_signature = "($self, value)")]
    commitment_steps(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let steps: Vec<
            finstack_quant_valuations::instruments::fixed_income::loan_terms::CommitmentStep,
        > = py_to_serde(py, value, "commitment_steps")?;
    } => |b| b.commitment_steps(steps);
    #[pyo3(text_signature = "($self, value)")]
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
    #[pyo3(text_signature = "($self, value)")]
    margin_steps(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let steps: Vec<
            finstack_quant_valuations::instruments::fixed_income::loan_terms::MarginStep,
        > = py_to_serde(py, value, "margin_steps")?;
    } => |b| b.margin_steps(steps);
    #[pyo3(text_signature = "($self, value)")]
    draw_repay_spec(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: DrawRepaySpec = py_to_serde(py, value, "draw_repay_spec")?;
    } => |b| b.draw_repay_spec(spec);
    #[pyo3(text_signature = "($self, value)")]
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value.to_string()));
    #[pyo3(signature = (value))]
    credit_curve_id(value: Option<&str>) => |b| b.credit_curve_id_opt(value.map(|v| CurveId::new(v.to_string())));
    #[pyo3(text_signature = "($self, value)")]
    recovery_rate(value: f64) => |b| b.recovery_rate(value);
    #[pyo3(text_signature = "($self, value)")]
    leq(value: f64) => |b| b.leq(value);
    #[pyo3(text_signature = "($self, value)")]
    stub(value: &Bound<'_, PyAny>) {
        let stub = extract_stub_kind_or(value, StubKind::ShortFront)?;
    } => |b| b.stub(stub);
    #[pyo3(text_signature = "($self, value)")]
    business_day_convention(value: &Bound<'_, PyAny>) {
        let convention = extract_business_day_convention(value)?;
    } => |b| b.business_day_convention(convention);
    #[pyo3(signature = (value))]
    calendar_id(value: Option<String>) => |b| b.calendar_id_opt(value.map(Into::into));
    #[pyo3(text_signature = "($self, value)")]
    payment_lag_days(value: u32) => |b| b.payment_lag_days(value);
    #[pyo3(text_signature = "($self, value)")]
    settlement_days(value: u32) => |b| b.settlement_days(value);
    #[pyo3(text_signature = "($self, value)")]
    attributes(value: &Bound<'_, PyAny>) {
        let attributes = attributes_from_py(value)?;
    } => |b| b.attributes(attributes);
});

py_py_getters!(PyRevolvingCredit("RevolvingCredit", module = "finstack_quant.valuations.instruments._revolving_credit.facility") |s, py, 'py| {
    issue_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.issue_date);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    rate -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.rate);
    fees -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.fees);
    commitment_steps -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.commitment_steps);
    margin_steps -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.margin_steps);
    scheduled_fees -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.scheduled_fees);
    oid_eir -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .oid_eir
            .as_ref()
            .map(|spec| serde_to_py(py, spec))
            .transpose()
    };
    lc -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .lc
            .as_ref()
            .map(|lc| serde_to_py(py, lc))
            .transpose()
    };
    draw_repay_spec -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.draw_repay_spec);
});
