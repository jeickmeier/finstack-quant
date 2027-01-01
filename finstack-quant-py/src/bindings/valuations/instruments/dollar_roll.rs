//! A paired purchase and sale of agency TBA contracts on distinct value dates.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::money::PyMoney;
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_valuations::instruments::fixed_income::dollar_roll::{
    DollarRoll, DollarRollBuilder,
};
use pyo3::prelude::*;

use super::super::convert::attributes_from_py;

py_typed_instrument!(
    PyDollarRoll("DollarRoll"),
    DollarRoll,
    PyDollarRollBuilder("DollarRollBuilder"),
    DollarRollBuilder,
    module = "finstack_quant.valuations.instruments._dollar_roll",
    seed = DollarRoll::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyDollarRoll("DollarRoll", module = "finstack_quant.valuations.instruments._dollar_roll") |s| {
    coupon -> f64 = s.inner.coupon;
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);
    front_settlement_year -> i32 = s.inner.front_settlement_year;
    front_settlement_month -> u8 = s.inner.front_settlement_month;
    back_settlement_year -> i32 = s.inner.back_settlement_year;
    back_settlement_month -> u8 = s.inner.back_settlement_month;
    front_price -> f64 = s.inner.front_price;
    back_price -> f64 = s.inner.back_price;
    discount_curve_id -> String = s.inner.discount_curve_id.to_string();
    carry_curve_id -> Option<String> = s.inner.carry_curve_id.as_ref().map(ToString::to_string);
    repo_curve_id -> Option<String> = s.inner.repo_curve_id.as_ref().map(ToString::to_string);
});

py_builder_setters!(PyDollarRollBuilder("DollarRollBuilder", module = "finstack_quant.valuations.instruments._dollar_roll") |slf| {
    id(value: &str) {
        let value = InstrumentId::new(value);
    } => |b| b.id(value);
    agency(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "agency")?;
    } => |b| b.agency(value);
    coupon(value: f64) => |b| b.coupon(value);
    term(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "term")?;
    } => |b| b.term(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    front_settlement_year(value: i32) => |b| b.front_settlement_year(value);
    front_settlement_month(value: u8) => |b| b.front_settlement_month(value);
    back_settlement_year(value: i32) => |b| b.back_settlement_year(value);
    back_settlement_month(value: u8) => |b| b.back_settlement_month(value);
    settlement_class(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "settlement_class")?;
    } => |b| b.settlement_class(value);
    front_settlement_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.front_settlement_date_opt(value);
    back_settlement_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.back_settlement_date_opt(value);
    front_price(value: f64) => |b| b.front_price(value);
    back_price(value: f64) => |b| b.back_price(value);
    trade_date(value: Option<&Bound<'_, PyAny>>) {
        let value = crate::bindings::date_utils::opt_py_to_date(value)?;
    } => |b| b.trade_date_opt(value);
    front_assumed_pool(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "front_assumed_pool")?,
            None => None,
        };
    } => |b| b.front_assumed_pool_opt(value);
    back_assumed_pool(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "back_assumed_pool")?,
            None => None,
        };
    } => |b| b.back_assumed_pool_opt(value);
    front_generic_assumptions(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "front_generic_assumptions")?,
            None => None,
        };
    } => |b| b.front_generic_assumptions_opt(value);
    back_generic_assumptions(value: Option<&Bound<'_, PyAny>>) {
        let value = match value {
            Some(v) => crate::bindings::json_bridge::opt_py_to_serde(v.py(), Some(v), "back_generic_assumptions")?,
            None => None,
        };
    } => |b| b.back_generic_assumptions_opt(value);
    front_delivery_state(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "front_delivery_state")?;
    } => |b| b.front_delivery_state(value);
    back_delivery_state(value: &Bound<'_, PyAny>) {
        let value = py_to_serde(value.py(), value, "back_delivery_state")?;
    } => |b| b.back_delivery_state(value);
    discount_curve_id(value: &str) {
        let value = value.into();
    } => |b| b.discount_curve_id(value);
    carry_curve_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.carry_curve_id_opt(value);
    repo_curve_id(value: Option<&str>) {
        let value = value.map(Into::into);
    } => |b| b.repo_curve_id_opt(value);
    attributes(value: &Bound<'_, PyAny>) {
        let value = attributes_from_py(value)?;
    } => |b| b.attributes(value);
});

py_py_getters!(PyDollarRoll("DollarRoll", module = "finstack_quant.valuations.instruments._dollar_roll") |s, py, 'py| {
    agency -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.agency);
    term -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.term);
    settlement_class -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.settlement_class);
    front_settlement_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::date_utils::opt_date_to_py(py, s.inner
            .front_settlement_date)
    };
    back_settlement_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::date_utils::opt_date_to_py(py, s.inner
            .back_settlement_date)
    };
    trade_date -> PyResult<Option<Bound<'py, PyAny>>> = {
        crate::bindings::date_utils::opt_date_to_py(py, s.inner
            .trade_date)
    };
    front_assumed_pool -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.front_assumed_pool.as_ref());
    back_assumed_pool -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.back_assumed_pool.as_ref());
    front_generic_assumptions -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.front_generic_assumptions.as_ref());
    back_generic_assumptions -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.back_generic_assumptions.as_ref());
    front_delivery_state -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.front_delivery_state);
    back_delivery_state -> PyResult<Bound<'py, PyAny>> = crate::bindings::json_bridge::serde_to_py(py, &s.inner.back_delivery_state);
});

#[pymethods]
impl PyDollarRoll {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._dollar_roll", "DollarRoll.physical_exchange")]
    #[pyo3(text_signature = "($self)")]
    fn physical_exchange<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let report = self
            .inner
            .physical_exchange()
            .map_err(crate::errors::core_to_py)?;
        crate::bindings::json_bridge::serde_to_py(py, &report)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._dollar_roll", "DollarRoll.surviving_face_financing_rate")]
    #[pyo3(text_signature = "($self, market, carry_curve_id)")]
    fn surviving_face_financing_rate<'py>(
        &self,
        py: Python<'py>,
        market: PyRef<'_, crate::bindings::core::market_data::context::PyMarketContext>,
        carry_curve_id: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        let curve_id = finstack_quant_core::types::CurveId::new(carry_curve_id);
        let result = finstack_quant_valuations::instruments::fixed_income::dollar_roll::surviving_face_financing_rate(
            &self.inner,
            &market.inner,
            &curve_id,
        )
        .map_err(crate::errors::core_to_py)?;
        #[derive(serde::Serialize)]
        struct CarryResultWire {
            implied_rate: f64,
            drop: f64,
            roll_days: i64,
            coupon_income: f64,
            principal_paydown: f64,
            transported_cash_w: f64,
            surviving_face_pct: f64,
        }
        let wire = CarryResultWire {
            implied_rate: result.implied_rate,
            drop: result.drop,
            roll_days: result.roll_days,
            coupon_income: result.coupon_income,
            principal_paydown: result.principal_paydown,
            transported_cash_w: result.transported_cash_w,
            surviving_face_pct: result.surviving_face_pct,
        };
        crate::bindings::json_bridge::serde_to_py(py, &wire)
    }
}
