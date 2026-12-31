//! CDS option (option on a CDS spread or clean index price) Python wrapper
//! and fluent builder.

use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use pyo3::prelude::*;

use crate::bindings::core::money::{PyMoney, decimal_to_py};
use crate::bindings::date_utils::{date_to_py, opt_date_to_py, py_to_date};
use crate::bindings::json_bridge::serde_to_py;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOptionStrike;
use finstack_quant_valuations::market::conventions::CdsConvention;

use super::super::super::convert::attributes_from_py;
use crate::bindings::json_bridge::py_to_serde;

use finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOptionBuilder;

py_typed_instrument!(
    PyCdsOption("CdsOption"),
    finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOption,
    PyCdsOptionBuilder("CdsOptionBuilder"),
    CdsOptionBuilder,
    module = "finstack_quant.valuations.instruments._credit.cds_option",
    seed =
        finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOption::builder(
        ),
    example,
);

#[pymethods]
impl PyCdsOption {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_option", "CdsOption.implied_vol")]
    #[pyo3(signature = (market, as_of, target_price, premium_tolerance, initial_guess=None))]
    fn implied_vol(
        &self,
        market: PyRef<'_, crate::bindings::core::market_data::context::PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        target_price: &PyMoney,
        premium_tolerance: &PyMoney,
        initial_guess: Option<f64>,
    ) -> PyResult<f64> {
        let py = market.py();
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        let target = target_price.inner;
        let tolerance = premium_tolerance.inner;
        py.detach(|| {
            self.inner
                .implied_vol(market, as_of, target, tolerance, initial_guess)
        })
        .map_err(crate::errors::core_to_py)
    }
}

py_getters!(PyCdsOption("CdsOption", module = "finstack_quant.valuations.instruments._credit.cds_option") |s| {
    option_type -> PyResult<String> = label(&s.inner.option_type);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    settlement -> PyResult<String> = label(&s.inner.settlement);

    protection_start_convention -> PyResult<String> =
        label(&s.inner.protection_start_convention);

    knockout -> bool = s.inner.knockout;

    recovery_rate -> f64 = s.inner.recovery_rate;

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    credit_curve_id -> String = s.inner.credit_curve_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    underlying_convention -> PyResult<String> = label(&s.inner.underlying_convention);

    spread_model -> PyResult<String> = label(&s.inner.effective_spread_model());

    underlying_is_index -> bool = s.inner.underlying_is_index;

    index_factor -> f64 = s.inner.index_factor;

    strike_index_factor -> Option<f64> = s.inner.strike_index_factor;

    realized_loss -> f64 = s.inner.realized_loss;

    num_constituents -> Option<u32> = s.inner.num_constituents;
});

py_builder_setters!(PyCdsOptionBuilder("CdsOptionBuilder", module = "finstack_quant.valuations.instruments._credit.cds_option") |slf| {
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    strike(py: Python<'py>, value: &Bound<'py, PyAny>) {
        let strike: CdsOptionStrike = py_to_serde(py, value, "strike")?;
    } => |b| b.strike(strike);
    option_type(value: &str) {
        let parsed = parse_label(value, "option_type")?;
    } => |b| b.option_type(parsed);
    expiry(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.expiry(date);
    underlying_maturity(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.underlying_maturity(date);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    settlement(value: &str) {
        let parsed = parse_label(value, "settlement")?;
    } => |b| b.settlement(parsed);
    outcome(value: &Bound<'_, PyAny>) {
        let outcome = py_to_serde(value.py(), value, "outcome")?;
    } => |b| b.outcome(outcome);
    exercise_settlement_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.exercise_settlement_date(date);
    underlying_start_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.underlying_start_date(date);
    protection_start_convention(value: &str) {
        let parsed = parse_label(value, "protection_start_convention")?;
    } => |b| b.protection_start_convention(parsed);
    knockout(value: bool) => |b| b.knockout(value);
    recovery_rate(value: f64) => |b| b.recovery_rate(value);
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value));
    credit_curve_id(value: &str) => |b| b.credit_curve_id(CurveId::new(value));
    vol_surface_id(value: &str) => |b| b.vol_surface_id(CurveId::new(value));
    underlying_convention(value: &str) {
        let convention = parse_label::<CdsConvention>(value, "underlying_convention")?;
    } => |b| b.underlying_convention(convention);
    spread_model(value: &str) {
        let parsed = parse_label(value, "spread_model")?;
    } => |b| b.spread_model(parsed);
    underlying_is_index(value: bool) => |b| b.underlying_is_index(value);
    index_factor(value: f64) => |b| b.index_factor(value);
    strike_index_factor(value: f64) => |b| b.strike_index_factor(value);
    realized_loss(value: f64) => |b| b.realized_loss(value);
    num_constituents(value: u32) => |b| b.num_constituents(value);
    coupon_bp(value: &Bound<'_, PyAny>) {
        let coupon = crate::bindings::extract::decimal_bps_from_any(value)?;
    } => |b| b.coupon_bp(coupon);
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyCdsOption("CdsOption", module = "finstack_quant.valuations.instruments._credit.cds_option") |s, py, 'py| {
    strike -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.strike);
    expiry -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.expiry);
    underlying_maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.underlying_maturity);
    outcome -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s.inner.outcome.as_ref());
    exercise_settlement_date -> PyResult<Option<Bound<'py, PyAny>>> = opt_date_to_py(py, s.inner.exercise_settlement_date);
    underlying_start_date -> PyResult<Option<Bound<'py, PyAny>>> = opt_date_to_py(py, s.inner.underlying_start_date);
    coupon_bp -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .coupon_bp
            .map(|value| decimal_to_py(py, value))
            .transpose()
    };
});
