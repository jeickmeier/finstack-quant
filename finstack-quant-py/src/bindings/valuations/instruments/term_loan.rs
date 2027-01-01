//! Corporate TermLoan Python bindings.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::dates::schedule::extract_stub_kind_or;
use crate::bindings::core::math::compounding::{PyCompounding, extract_compounding};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use finstack_quant_core::dates::StubKind;
use pyo3::prelude::*;

use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::schedule::PyStubKind;
use crate::bindings::core::dates::tenor::PyTenor;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::json_bridge::serde_to_py;
use crate::errors::core_to_py;
use finstack_quant_core::types::{CurveId, InstrumentId};

use super::super::convert::attributes_from_py;
use crate::bindings::json_bridge::opt_serde_to_py;

use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoanBuilder;

py_typed_instrument!(
    PyTermLoan("TermLoan"),
    finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan,
    PyTermLoanBuilder("TermLoanBuilder"),
    TermLoanBuilder,
    module = "finstack_quant.valuations.instruments._term_loan",
    seed = finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan::builder(),
    instrument_expiry,
    example,
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._term_loan", "OidSchedule")]
#[pyclass(
    name = "OidSchedule",
    module = "finstack_quant.valuations.instruments",
    frozen
)]
pub(crate) struct PyOidSchedule {
    inner: finstack_quant_valuations::instruments::fixed_income::loan_quotes::OidSchedule,
}

impl PyOidSchedule {
    pub(crate) fn from_inner(
        inner: finstack_quant_valuations::instruments::fixed_income::loan_quotes::OidSchedule,
    ) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyOidSchedule {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._term_loan", "OidSchedule.unamortized_before")]
    #[pyo3(text_signature = "($self, date)")]
    fn unamortized_before(&self, date: &Bound<'_, PyAny>) -> PyResult<PyMoney> {
        let date = py_to_date(date)?;
        self.inner
            .unamortized_before(date)
            .map(PyMoney::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._term_loan", "OidSchedule.roll")]
    #[pyo3(text_signature = "($self, opening, start, end)")]
    fn roll<'py>(
        &self,
        py: Python<'py>,
        opening: &PyMoney,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
    ) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
        let start = py_to_date(start)?;
        let end = py_to_date(end)?;
        let rolled = self
            .inner
            .roll(opening.inner, start, end)
            .map_err(core_to_py)?;
        let out = pyo3::types::PyDict::new(py);
        out.set_item("paid", PyMoney::from_inner(rolled.paid))?;
        out.set_item("closing", PyMoney::from_inner(rolled.closing))?;
        Ok(out)
    }

    fn __repr__(&self) -> String {
        "OidSchedule(...)".to_owned()
    }
}

#[pymethods]
impl PyTermLoan {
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._term_loan", "TermLoan.oid_schedule")]
    #[pyo3(text_signature = "($self, schedule)")]
    fn oid_schedule(
        &self,
        schedule: PyRef<'_, crate::bindings::cashflows::builder::schedule::PyCashFlowSchedule>,
    ) -> PyResult<PyOidSchedule> {
        self.inner
            .oid_schedule(&schedule.inner)
            .map(PyOidSchedule::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._term_loan", "TermLoan.prepayment_price")]
    #[pyo3(text_signature = "($self, schedule, market, exercise, purpose)")]
    fn prepayment_price(
        &self,
        py: Python<'_>,
        schedule: PyRef<'_, crate::bindings::cashflows::builder::schedule::PyCashFlowSchedule>,
        market: PyRef<'_, crate::bindings::core::market_data::context::PyMarketContext>,
        exercise: &Bound<'_, PyAny>,
        purpose: &str,
    ) -> PyResult<Option<f64>> {
        use finstack_quant_valuations::instruments::fixed_income::loan_terms::PrepaymentPurpose;
        let purpose = match purpose {
            "ordinary" => PrepaymentPurpose::Ordinary,
            "refinancing" => PrepaymentPurpose::Refinancing,
            other => {
                return Err(crate::errors::value_error(format!(
                    "invalid purpose '{other}': expected 'ordinary' or 'refinancing'"
                )));
            }
        };
        let exercise = py_to_date(exercise)?;
        let market = &market.inner;
        let schedule = &schedule.inner;
        py.detach(|| {
            self.inner
                .prepayment_price(schedule, market, exercise, purpose)
        })
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._term_loan", "TermLoan.evaluate_ytw")]
    #[pyo3(text_signature = "($self, schedule, market, as_of, target_price)")]
    fn evaluate_ytw<'py>(
        &self,
        py: Python<'py>,
        schedule: PyRef<'_, crate::bindings::cashflows::builder::schedule::PyCashFlowSchedule>,
        market: PyRef<'_, crate::bindings::core::market_data::context::PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        target_price: &PyMoney,
    ) -> PyResult<Bound<'py, PyAny>> {
        let as_of = py_to_date(as_of)?;
        let schedule = &schedule.inner;
        let market = &market.inner;
        let target_price = target_price.inner;
        let result = py
            .detach(|| {
                finstack_quant_valuations::instruments::fixed_income::term_loan::evaluate_ytw(
                    &self.inner,
                    schedule,
                    market,
                    as_of,
                    target_price,
                )
            })
            .map_err(core_to_py)?;
        #[derive(serde::Serialize)]
        struct CandidateWire {
            kind: &'static str,
            date: String,
            yield_rate: f64,
        }
        #[derive(serde::Serialize)]
        struct YtwResultWire {
            yield_to_worst: f64,
            co_minimizers: Vec<CandidateWire>,
            candidates: Vec<CandidateWire>,
        }
        let map_candidate = |c: &finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoanWorkoutCandidate| {
            CandidateWire {
                kind: match c.kind {
                    finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoanWorkoutKind::Call => "call",
                    finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoanWorkoutKind::Maturity => "maturity",
                },
                date: c.date.to_string(),
                yield_rate: c.yield_rate,
            }
        };
        let wire = YtwResultWire {
            yield_to_worst: result.yield_to_worst,
            co_minimizers: result.co_minimizers.iter().map(map_candidate).collect(),
            candidates: result.candidates.iter().map(map_candidate).collect(),
        };
        serde_to_py(py, &wire)
    }
}

py_getters!(PyTermLoan("TermLoan", module = "finstack_quant.valuations.instruments._term_loan") |s| {
    currency -> String = s.inner.currency.to_string();

    notional_limit -> PyMoney = PyMoney::from_inner(s.inner.notional_limit);

    frequency -> PyTenor = PyTenor::from_inner(s.inner.frequency);

    reset_frequency -> Option<PyTenor> = s.inner.reset_frequency.map(PyTenor::from_inner);

    quote_compounding -> PyCompounding = PyCompounding::from_inner(s.inner.quote_compounding);

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    yield_basis -> PyResult<String> = label(&s.inner.yield_basis);

    business_day_convention -> PyResult<String> =
        label(&s.inner.business_day_convention);

    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);

    stub -> PyStubKind = PyStubKind::from_inner(s.inner.stub);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    credit_curve_id -> Option<String> = s.inner.credit_curve_id.as_ref().map(ToString::to_string);

    coupon_type -> PyResult<String> = label(&s.inner.coupon_type);

    prepayment_application_order -> PyResult<String> = label(&s.inner.prepayment_application_order);

    settlement_days -> u32 = s.inner.settlement_days;
});

py_builder_setters!(PyTermLoanBuilder("TermLoanBuilder", module = "finstack_quant.valuations.instruments._term_loan") |slf| {
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    currency(value: &Bound<'_, PyAny>) {
        let ccy = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.currency(ccy);
    notional_limit(value: &PyMoney) => |b| b.notional_limit(value.inner);
    issue_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.issue_date(date);
    maturity(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.maturity(date);
    rate(value: &Bound<'_, PyAny>) {
        let spec = crate::bindings::valuations::convert::extract_rate_spec(value)?;
    } => |b| b.rate(spec);
    frequency(value: &Bound<'_, PyAny>) {
        let tenor = crate::bindings::core::dates::tenor::extract_tenor(value)?;
    } => |b| b.frequency(tenor);
    #[pyo3(signature = (value))]
    reset_frequency(value: Option<&Bound<'_, PyAny>>) {
        let tenor = value.map(crate::bindings::core::dates::tenor::extract_tenor).transpose()?;
    } => |b| b.reset_frequency_opt(tenor);
    quote_compounding(value: &Bound<'_, PyAny>) {
        let compounding = extract_compounding(value)?;
    } => |b| b.quote_compounding(compounding);
    day_count(value: &Bound<'_, PyAny>) {
        let day_count = extract_day_count(value)?;
    } => |b| b.day_count(day_count);
    yield_basis(value: &str) {
        let basis = parse_label(value, "yield_basis")?;
    } => |b| b.yield_basis(basis);
    business_day_convention(value: &str) {
        let convention = value.parse().map_err(crate::errors::core_to_py)?;
    } => |b| b.business_day_convention(convention);
    calendar_id(value: &str) => |b| b.calendar_id(value.into());
    stub(value: &Bound<'_, PyAny>) {
        let stub = extract_stub_kind_or(value, StubKind::ShortFront)?;
    } => |b| b.stub(stub);
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value.to_string()));
    credit_curve_id(value: &str) => |b| b.credit_curve_id(CurveId::new(value.to_string()));
    amortization(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_cashflows::builder::AmortizationSpec =
            py_to_serde(py, value, "amortization")?;
    } => |b| b.amortization(spec);
    prepayment_application_order(value: &str) {
        let order: finstack_quant_cashflows::builder::PrepaymentApplicationOrder =
            parse_label(value, "prepayment_application_order")?;
    } => |b| b.prepayment_application_order(order);
    coupon_type(value: &str) {
        let coupon_type = parse_label(value, "coupon_type")?;
    } => |b| b.coupon_type(coupon_type);
    upfront_fee(value: &Bound<'_, PyAny>) {
        use finstack_quant_valuations::instruments::fixed_income::loan_terms::UpfrontFee;
        let fee: UpfrontFee = py_to_serde(value.py(), value, "upfront_fee")?;
    } => |b| b.upfront_fee(fee);
    ddtl(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::term_loan::DdtlSpec =
            py_to_serde(py, value, "ddtl")?;
    } => |b| b.ddtl(spec);
    covenants(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoanCovenantEvents =
            py_to_serde(py, value, "covenants")?;
    } => |b| b.covenants(spec);
    oid_eir(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::loan_terms::OidEirSpec =
            py_to_serde(py, value, "oid_eir")?;
    } => |b| b.oid_eir(spec);
    call_schedule(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::term_loan::LoanCallSchedule =
            py_to_serde(py, value, "call_schedule")?;
    } => |b| b.call_schedule(spec);
    settlement_days(value: u32) => |b| b.settlement_days(value);
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyTermLoan("TermLoan", module = "finstack_quant.valuations.instruments._term_loan") |s, py, 'py| {
    issue_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.issue_date);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    rate -> PyResult<Bound<'py, PyAny>> = crate::bindings::valuations::convert::rate_spec_to_py(py, &s.inner.rate);
    amortization -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.amortization);
    upfront_fee -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.upfront_fee.as_ref());
    ddtl -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.ddtl.as_ref());
    covenants -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.covenants.as_ref());
    oid_eir -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.oid_eir.as_ref());
    call_schedule -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.call_schedule.as_ref());
});
