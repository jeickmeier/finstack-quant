//! Fixed, floating, and amortizing Bond Python bindings.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::schedule::extract_stub_kind_or;
use crate::bindings::core::math::compounding::{PyCompounding, extract_compounding};
use crate::bindings::extract::parse_label;
use finstack_quant_core::dates::StubKind;
use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::{
    extract_typed_or_serde, opt_py_to_serde, opt_serde_to_py, py_to_serde, serde_to_py,
};
use crate::bindings::valuations::instruments::convertible::PyCallPutSchedule;
use crate::bindings::valuations::instruments::merton_mc::{PyMertonMcConfig, PyMertonMcResult};
use crate::errors::core_to_py;
use finstack_quant_core::types::{CurveId, InstrumentId};

use super::super::convert::attributes_from_py;

use finstack_quant_valuations::instruments::fixed_income::bond::BondBuilder;

py_typed_instrument!(
    PyBond("Bond"),
    finstack_quant_valuations::instruments::fixed_income::bond::Bond,
    PyBondBuilder("BondBuilder"),
    BondBuilder,
    module = "finstack_quant.valuations.instruments._bond",
    seed = finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder(),
    instrument_expiry,
    example,
);

#[pymethods]
impl PyBond {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.with_stub")]
    #[pyo3(text_signature = "($self, stub)")]
    fn with_stub(&self, stub: &Bound<'_, PyAny>) -> PyResult<Self> {
        let inner = self
            .inner
            .clone()
            .with_stub(extract_stub_kind_or(stub, StubKind::ShortFront)?)
            .map_err(core_to_py)?;
        Ok(Self { inner })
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
        notional: &PyMoney,
        issue_date: &Bound<'_, PyAny>,
        maturity: &Bound<'_, PyAny>,
        quote_compounding: &Bound<'_, PyAny>,
        discount_curve_id: &str,
    ) -> PyResult<Self> {
        let inner = finstack_quant_valuations::instruments::fixed_income::bond::Bond::zero_coupon(
            id,
            notional.inner,
            py_to_date(issue_date)?,
            py_to_date(maturity)?,
            extract_compounding(quote_compounding)?,
            discount_curve_id,
        )
        .map_err(core_to_py)?;
        Ok(Self { inner })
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond", "Bond.price_merton_mc")]
    #[pyo3(signature = (config, discount_rate, as_of, capture=None))]
    fn price_merton_mc(
        &self,
        py: Python<'_>,
        config: PyRef<'_, PyMertonMcConfig>,
        discount_rate: f64,
        as_of: &Bound<'_, PyAny>,
        capture: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<PyMertonMcResult> {
        let capture = crate::bindings::json_bridge::opt_py_to_serde(py, capture, "PathRequest")?;
        let as_of = py_to_date(as_of)?;
        let config = &config.inner;
        let result = py
            .detach(|| {
                self.inner
                    .price_merton_mc(config, discount_rate, as_of, capture.as_ref())
            })
            .map_err(core_to_py)?;
        Ok(PyMertonMcResult::from_inner(result))
    }
}

py_getters!(PyBond("Bond", module = "finstack_quant.valuations.instruments._bond") |s| {
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    quote_compounding -> PyCompounding = PyCompounding::from_inner(s.inner.quote_compounding);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    credit_curve_id -> Option<String> = s.inner.credit_curve_id.as_ref().map(ToString::to_string);

    repo_curve_id -> Option<String> = s.inner.repo_curve_id.as_ref().map(ToString::to_string);

    call_put -> Option<PyCallPutSchedule> =
        s.inner.call_put.as_ref().map(|inner| PyCallPutSchedule { inner: inner.clone() });


    settlement_days -> Option<u32> = s.inner.settlement_days();

    ex_coupon_days -> Option<u32> = s.inner.ex_coupon_days();

    has_floating_coupons -> bool = s.inner.has_floating_coupons();

    fixed_coupon -> Option<crate::bindings::cashflows::builder::specs::PyFixedCouponSpec> =
        s.inner.fixed_coupon().map(|spec| crate::bindings::cashflows::builder::specs::PyFixedCouponSpec { inner: spec.clone() });

    floating_coupon -> Option<crate::bindings::cashflows::builder::specs::PyFloatingCouponSpec> =
        s.inner.floating_coupon().map(|spec| crate::bindings::cashflows::builder::specs::PyFloatingCouponSpec { inner: spec.clone() });
});

py_builder_setters!(PyBondBuilder("BondBuilder", module = "finstack_quant.valuations.instruments._bond") |slf| {
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    issue_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.issue_date(date);
    maturity(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.maturity(date);
    cashflow_spec(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec =
            py_to_serde(py, value, "cashflow_spec")?;
    } => |b| b.cashflow_spec(spec);
    quote_compounding(value: &Bound<'_, PyAny>) {
        let compounding = extract_compounding(value)?;
    } => |b| b.quote_compounding(compounding);
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value.to_string()));
    credit_curve_id(value: &str) => |b| b.credit_curve_id(CurveId::new(value.to_string()));
    repo_curve_id(value: &str) => |b| b.repo_curve_id(CurveId::new(value.to_string()));
    call_put(value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::bond::CallPutSchedule =
            extract_typed_or_serde(value, "call_put", |schedule: &PyCallPutSchedule| {
                schedule.inner.clone()
            })?;
    } => |b| b.call_put(spec);
    return_floor(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let spec: finstack_quant_valuations::instruments::fixed_income::bond::ReturnFloorSpec =
            py_to_serde(py, value, "return_floor")?;
    } => |b| b.return_floor(spec);
    issue_price(py: Python<'py>, value: Option<&Bound<'_, PyAny>>) {
        let value: Option<finstack_quant_valuations::instruments::fixed_income::bond::IssuePrice> =
            opt_py_to_serde(py, value, "issue_price")?;
    } => |b| b.issue_price_opt(value);
    settled_history(py: Python<'py>, value: Option<&Bound<'_, PyAny>>) {
        let value: Option<finstack_quant_valuations::instruments::fixed_income::bond::SettledCashHistory> =
            opt_py_to_serde(py, value, "settled_history")?;
    } => |b| b.settled_history_opt(value);
    yield_risk_compounding(py: Python<'py>, value: Option<&Bound<'_, PyAny>>) {
        let value: Option<finstack_quant_valuations::instruments::fixed_income::bond::YieldCompounding> =
            opt_py_to_serde(py, value, "yield_risk_compounding")?;
    } => |b| b.yield_risk_compounding_opt(value);
    tree_grid_policy(py: Python<'py>, value: Option<&Bound<'_, PyAny>>) {
        let value: Option<finstack_quant_valuations::instruments::fixed_income::bond::TreeGridPolicy> =
            opt_py_to_serde(py, value, "tree_grid_policy")?;
    } => |b| b.tree_grid_policy_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
    settlement_convention(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let convention: finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention =
            py_to_serde(py, value, "settlement_convention")?;
    } => |b| b.settlement_convention(convention);
});

py_py_getters!(PyBond("Bond", module = "finstack_quant.valuations.instruments._bond") |s, py, 'py| {
    issue_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.issue_date);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    cashflow_spec -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.cashflow_spec);
    return_floor -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.return_floor.as_ref());
    issue_price -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.issue_price.as_ref());
    settled_history -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.settled_history.as_ref());
    yield_risk_compounding -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.yield_risk_compounding.as_ref());
    tree_grid_policy -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.tree_grid_policy.as_ref());
    settlement_convention -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.settlement_convention.as_ref());
});
