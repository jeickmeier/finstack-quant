//! Corporate TermLoan Python bindings.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::dates::schedule::extract_stub_kind_or;
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use finstack_quant_core::dates::StubKind;
use pyo3::prelude::*;

use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::schedule::PyStubKind;
use crate::bindings::core::dates::tenor::PyTenor;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::module_utils::py_to_serde;
use crate::errors::core_to_py;
use finstack_quant_core::types::{CurveId, InstrumentId};

use super::super::convert::{attributes_from_py, money_from_py, opt_serde_to_py};

use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoanBuilder;

py_typed_instrument!(
    PyTermLoan("TermLoan"),
    finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan,
    PyTermLoanBuilder("TermLoanBuilder"),
    TermLoanBuilder,
    TermLoan,
    module = "finstack_quant.valuations.instruments._term_loan",
    seed = finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyTermLoan {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._term_loan", "TermLoan.example")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example() -> PyResult<Self> {
        finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._term_loan", "TermLoan.example_floating_with_ddtl")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example_floating_with_ddtl() -> PyResult<Self> {
        finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan::example_floating_with_ddtl()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._term_loan", "TermLoan.example_callable")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example_callable() -> PyResult<Self> {
        finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan::example_callable(
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }
}

py_instrument_getters!(PyTermLoan("TermLoan", module = "finstack_quant.valuations.instruments._term_loan") |s| {
    currency -> String = s.inner.currency.to_string();

    notional_limit -> PyMoney = PyMoney::from_inner(s.inner.notional_limit);

    frequency -> PyTenor = PyTenor::from_inner(s.inner.frequency);

    quote_compounding -> String = s.inner.quote_compounding.to_string();

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    yield_basis -> PyResult<String> = label(&s.inner.yield_basis);

    business_day_convention -> PyResult<String> =
        label(&s.inner.business_day_convention);

    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);

    stub -> PyStubKind = PyStubKind::from_inner(s.inner.stub);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    credit_curve_id -> Option<String> = s.inner.credit_curve_id.as_ref().map(ToString::to_string);

    coupon_type -> PyResult<String> = label(&s.inner.coupon_type);

    settlement_days -> u32 = s.inner.settlement_days;
});

py_builder_setters!(PyTermLoanBuilder("TermLoanBuilder", module = "finstack_quant.valuations.instruments._term_loan") |slf| {
    #[pyo3(text_signature = "($self, value)")]
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    currency(value: &Bound<'_, PyAny>) {
        let ccy = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.currency(ccy);
    #[pyo3(text_signature = "($self, value)")]
    notional_limit(value: &Bound<'_, PyAny>) {
        let money = money_from_py(value, "notional_limit")?;
    } => |b| b.notional_limit(money);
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
    frequency(value: &Bound<'_, PyAny>) {
        let tenor = crate::bindings::core::dates::tenor::extract_tenor(value)?;
    } => |b| b.frequency(tenor);
    #[pyo3(text_signature = "($self, value)")]
    quote_compounding(value: &str) {
        let compounding: finstack_quant_core::math::Compounding =
            value.parse().map_err(crate::errors::core_to_py)?;
    } => |b| b.quote_compounding(compounding);
    #[pyo3(text_signature = "($self, value)")]
    day_count(value: &Bound<'_, PyAny>) {
        let day_count = extract_day_count(value)?;
    } => |b| b.day_count(day_count);
    #[pyo3(text_signature = "($self, value)")]
    yield_basis(value: &str) {
        let basis = parse_label(value, "yield_basis")?;
    } => |b| b.yield_basis(basis);
    #[pyo3(text_signature = "($self, value)")]
    business_day_convention(value: &str) {
        let convention = value.parse().map_err(crate::errors::core_to_py)?;
    } => |b| b.business_day_convention(convention);
    #[pyo3(text_signature = "($self, value)")]
    calendar_id(value: &str) => |b| b.calendar_id(value.into());
    #[pyo3(text_signature = "($self, value)")]
    stub(value: &Bound<'_, PyAny>) {
        let stub = extract_stub_kind_or(value, StubKind::ShortFront)?;
    } => |b| b.stub(stub);
    #[pyo3(text_signature = "($self, value)")]
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    credit_curve_id(value: &str) => |b| b.credit_curve_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    amortization(py: Python<'py>, value: &Bound<'_, PyAny>) {
        // A string is the label of a unit variant (`"none"`); dicts and typed
        // specs go through the shared serde coercer.
        let spec: finstack_quant_cashflows::builder::AmortizationSpec =
            match value.extract::<&str>() {
                Ok(name) => parse_label(name, "amortization")?,
                _ => py_to_serde(py, value, "amortization")?,
            };
    } => |b| b.amortization(spec);
    #[pyo3(text_signature = "($self, value)")]
    coupon_type(value: &str) {
        let coupon_type = parse_label(value, "coupon_type")?;
    } => |b| b.coupon_type(coupon_type);
    #[pyo3(text_signature = "($self, value)")]
    upfront_fee(value: &Bound<'_, PyAny>) {
        use finstack_quant_valuations::instruments::fixed_income::loan_terms::UpfrontFee;
        let fee: UpfrontFee = py_to_serde(value.py(), value, "upfront_fee")?;
    } => |b| b.upfront_fee(fee);
    #[pyo3(text_signature = "($self, value)")]
    ddtl(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::term_loan::DdtlSpec =
            py_to_serde(py, value, "ddtl")?;
    } => |b| b.ddtl(spec);
    #[pyo3(text_signature = "($self, value)")]
    covenants(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoanCovenantEvents =
            py_to_serde(py, value, "covenants")?;
    } => |b| b.covenants(spec);
    #[pyo3(text_signature = "($self, value)")]
    oid_eir(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::loan_terms::OidEirSpec =
            py_to_serde(py, value, "oid_eir")?;
    } => |b| b.oid_eir(spec);
    #[pyo3(text_signature = "($self, value)")]
    call_schedule(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::term_loan::LoanCallSchedule =
            py_to_serde(py, value, "call_schedule")?;
    } => |b| b.call_schedule(spec);
    #[pyo3(text_signature = "($self, value)")]
    settlement_days(value: u32) => |b| b.settlement_days(value);
    #[pyo3(text_signature = "($self, value)")]
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyTermLoan("TermLoan", module = "finstack_quant.valuations.instruments._term_loan") |s, py, 'py| {
    issue_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.issue_date);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    rate -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.rate);
    amortization -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.amortization);
    upfront_fee -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.upfront_fee.as_ref());
    ddtl -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.ddtl.as_ref());
    covenants -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.covenants.as_ref());
    oid_eir -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.oid_eir.as_ref());
    call_schedule -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.call_schedule.as_ref());
});
