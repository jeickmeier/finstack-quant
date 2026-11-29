//! Fixed, floating, and amortizing Bond Python bindings.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::schedule::extract_stub_kind_or;
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use finstack_quant_core::dates::StubKind;
use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::module_utils::py_to_serde;
use crate::bindings::valuations::instruments::merton_mc::{PyMertonMcConfig, PyMertonMcResult};
use crate::errors::core_to_py;
use finstack_quant_core::types::{CurveId, InstrumentId};

use super::super::convert::{attributes_from_py, money_from_py, opt_serde_to_py, rate_from_py};

use finstack_quant_valuations::instruments::fixed_income::bond::BondBuilder;

py_typed_instrument!(
    PyBond("Bond"),
    finstack_quant_valuations::instruments::fixed_income::bond::Bond,
    PyBondBuilder("BondBuilder"),
    BondBuilder,
    Bond,
    module = "finstack_quant.valuations.instruments._bond",
    seed = finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyBond {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.from_cashflows")]
    #[staticmethod]
    #[pyo3(signature = (id, schedule, quote_compounding, discount_curve_id, quoted_clean_price_pct=None))]
    fn from_cashflows(
        id: &str,
        schedule: &crate::bindings::cashflows::builder::schedule::PyCashFlowSchedule,
        quote_compounding: &str,
        discount_curve_id: &str,
        quoted_clean_price_pct: Option<f64>,
    ) -> PyResult<Self> {
        let quote_compounding = quote_compounding.parse().map_err(core_to_py)?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::from_cashflows(
            id,
            schedule.inner.clone(),
            quote_compounding,
            discount_curve_id,
            quoted_clean_price_pct,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.fixed")]
    #[staticmethod]
    #[pyo3(
        text_signature = "(id, notional, coupon_rate, issue_date, maturity, stub, discount_curve_id)"
    )]
    fn fixed(
        id: &str,
        notional: PyRef<'_, PyMoney>,
        coupon_rate: &Bound<'_, PyAny>,
        issue_date: &Bound<'_, PyAny>,
        maturity: &Bound<'_, PyAny>,
        stub: &Bound<'_, PyAny>,
        discount_curve_id: &str,
    ) -> PyResult<Self> {
        let inner = finstack_quant_valuations::instruments::fixed_income::bond::Bond::fixed(
            id,
            notional.inner,
            rate_from_py(coupon_rate, "coupon_rate")?,
            py_to_date(issue_date)?,
            py_to_date(maturity)?,
            extract_stub_kind_or(stub, StubKind::ShortFront)?,
            discount_curve_id,
        )
        .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.with_stub")]
    #[pyo3(text_signature = "($self, stub)")]
    fn with_stub(&self, stub: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: self
                .inner
                .clone()
                .with_stub(extract_stub_kind_or(stub, StubKind::ShortFront)?),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.with_convention")]
    #[staticmethod]
    #[pyo3(
        text_signature = "(id, notional, coupon_rate, issue_date, maturity, convention, discount_curve_id)"
    )]
    fn with_convention(
        id: &str,
        notional: PyRef<'_, PyMoney>,
        coupon_rate: &Bound<'_, PyAny>,
        issue_date: &Bound<'_, PyAny>,
        maturity: &Bound<'_, PyAny>,
        convention: &str,
        discount_curve_id: &str,
    ) -> PyResult<Self> {
        let inner =
            finstack_quant_valuations::instruments::fixed_income::bond::Bond::with_convention(
                id,
                notional.inner,
                rate_from_py(coupon_rate, "coupon_rate")?,
                py_to_date(issue_date)?,
                py_to_date(maturity)?,
                parse_label::<finstack_quant_valuations::instruments::fixed_income::BondConvention>(
                    convention,
                    "convention",
                )?,
                discount_curve_id,
            )
            .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.floating")]
    #[staticmethod]
    #[pyo3(text_signature = "(params)")]
    fn floating(params: &Bound<'_, PyAny>) -> PyResult<Self> {
        let params = py_to_serde(params.py(), params, "FloatingBondParams")?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::floating(params)
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.floating_with_convention")]
    #[staticmethod]
    #[pyo3(text_signature = "(params, convention)")]
    fn floating_with_convention(params: &Bound<'_, PyAny>, convention: &str) -> PyResult<Self> {
        let params = py_to_serde(params.py(), params, "FloatingBondParams")?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::floating_with_convention(
            params,
            parse_label::<finstack_quant_valuations::instruments::fixed_income::BondConvention>(
                convention,
                "convention",
            )?,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.zero_coupon")]
    #[staticmethod]
    #[pyo3(
        text_signature = "(id, notional, issue_date, maturity, quote_compounding, discount_curve_id)"
    )]
    fn zero_coupon(
        id: &str,
        notional: &Bound<'_, PyAny>,
        issue_date: &Bound<'_, PyAny>,
        maturity: &Bound<'_, PyAny>,
        quote_compounding: &str,
        discount_curve_id: &str,
    ) -> PyResult<Self> {
        let inner = finstack_quant_valuations::instruments::fixed_income::bond::Bond::zero_coupon(
            id,
            money_from_py(notional, "notional")?,
            py_to_date(issue_date)?,
            py_to_date(maturity)?,
            quote_compounding
                .parse::<finstack_quant_core::math::Compounding>()
                .map_err(core_to_py)?,
            discount_curve_id,
        )
        .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.example")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example() -> PyResult<Self> {
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.example_floating")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example_floating() -> PyResult<Self> {
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::example_floating()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.example_callable")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example_callable() -> PyResult<Self> {
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::example_callable()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.example_amortizing")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example_amortizing() -> PyResult<Self> {
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::example_amortizing()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.min_moic")]
    #[pyo3(text_signature = "($self, multiple)")]
    fn min_moic(&self, multiple: f64) -> Self {
        Self {
            inner: self.inner.clone().min_moic(multiple),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.min_xirr")]
    #[pyo3(text_signature = "($self, rate)")]
    fn min_xirr(&self, rate: &Bound<'_, PyAny>) -> PyResult<Self> {
        let rate = rate_from_py(rate, "rate")?;
        Ok(Self {
            inner: self.inner.clone().min_xirr(rate),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.price_merton_mc")]
    #[pyo3(text_signature = "($self, config, discount_rate, as_of)")]
    fn price_merton_mc(
        &self,
        py: Python<'_>,
        config: PyRef<'_, PyMertonMcConfig>,
        discount_rate: f64,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PyMertonMcResult> {
        let as_of = py_to_date(as_of)?;
        let bond = self.inner.clone();
        let config = config.inner.clone();
        let result = py
            .detach(move || bond.price_merton_mc(&config, discount_rate, as_of))
            .map_err(core_to_py)?;
        Ok(PyMertonMcResult::from_inner(result))
    }
}

py_instrument_getters!(PyBond("Bond", module = "finstack_quant.valuations.instruments._bond") |s| {
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    quote_compounding -> String = s.inner.quote_compounding.to_string();

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    credit_curve_id -> Option<String> = s.inner.credit_curve_id.as_ref().map(ToString::to_string);

    repo_curve_id -> Option<String> = s.inner.repo_curve_id.as_ref().map(ToString::to_string);

    accrual_method -> PyResult<String> = label(&s.inner.accrual_method);

    settlement_days -> Option<u32> = s.inner.settlement_days();

    ex_coupon_days -> Option<u32> = s.inner.ex_coupon_days();

    has_floating_coupons -> bool = s.inner.has_floating_coupons();
});

py_builder_setters!(PyBondBuilder("BondBuilder", module = "finstack_quant.valuations.instruments._bond") |slf| {
    #[pyo3(text_signature = "($self, value)")]
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    #[pyo3(text_signature = "($self, value)")]
    issue_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.issue_date(date);
    #[pyo3(text_signature = "($self, value)")]
    maturity(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.maturity(date);
    #[pyo3(text_signature = "($self, value)")]
    cashflow_spec(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec =
            py_to_serde(py, value, "cashflow_spec")?;
    } => |b| b.cashflow_spec(spec);
    #[pyo3(text_signature = "($self, value)")]
    quote_compounding(value: &str) {
        let compounding: finstack_quant_core::math::Compounding =
            value.parse().map_err(crate::errors::core_to_py)?;
    } => |b| b.quote_compounding(compounding);
    #[pyo3(text_signature = "($self, value)")]
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    credit_curve_id(value: &str) => |b| b.credit_curve_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    repo_curve_id(value: &str) => |b| b.repo_curve_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    call_put(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::bond::CallPutSchedule =
            py_to_serde(py, value, "call_put")?;
    } => |b| b.call_put(spec);
    #[pyo3(text_signature = "($self, value)")]
    return_floor(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::bond::ReturnFloorSpec =
            py_to_serde(py, value, "return_floor")?;
    } => |b| b.return_floor(spec);
    #[pyo3(text_signature = "($self, value)")]
    custom_cashflows(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let schedule: finstack_quant_cashflows::builder::CashFlowSchedule =
            py_to_serde(py, value, "custom_cashflows")?;
    } => |b| b.custom_cashflows(schedule);
    #[pyo3(text_signature = "($self, value)")]
    accrual_method(value: &str) {
        let method: finstack_quant_cashflows::accrual::AccrualMethod =
            parse_label(value, "accrual_method")?;
    } => |b| b.accrual_method(method);
    #[pyo3(text_signature = "($self, value)")]
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
    #[pyo3(text_signature = "($self, value)")]
    settlement_convention(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let convention: finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention =
            py_to_serde(py, value, "settlement_convention")?;
    } => |b| b.settlement_convention(convention);
});

py_py_getters!(PyBond("Bond", module = "finstack_quant.valuations.instruments._bond") |s, py, 'py| {
    issue_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.issue_date);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    cashflow_spec -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.cashflow_spec);
    call_put -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.call_put.as_ref());
    return_floor -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.return_floor.as_ref());
    custom_cashflows -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.custom_cashflows.as_ref());
    settlement_convention -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.settlement_convention.as_ref());
});
