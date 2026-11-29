//! CDS option (option on a CDS spread or clean index price) Python wrapper
//! and fluent builder.

use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use pyo3::prelude::*;

use crate::bindings::core::money::{PyMoney, decimal_to_py};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::serde_to_py;
use crate::errors::core_to_py;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOptionStrike;
use finstack_quant_valuations::market::conventions::CdsConvention;

use super::super::super::convert::attributes_from_py;
use crate::bindings::module_utils::py_to_serde;

use finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOptionBuilder;

py_typed_instrument!(
    PyCdsOption("CdsOption"),
    finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOption,
    PyCdsOptionBuilder("CdsOptionBuilder"),
    CdsOptionBuilder,
    CdsOption,
    module = "finstack_quant.valuations.instruments._credit.cds_option",
    seed =
        finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOption::builder(
        ),
);

/// Optional date as ``datetime.date`` or ``None``.
fn opt_date_to_py<'py>(
    py: Python<'py>,
    date: Option<finstack_quant_core::dates::Date>,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    date.map(|d| date_to_py(py, d)).transpose()
}

#[pymethods]
impl PyCdsOption {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_option", "CdsOption.example")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example() -> PyResult<Self> {
        Ok(Self {
            inner: finstack_quant_valuations::instruments::credit_derivatives::cds_option::CdsOption::example()
                .map_err(core_to_py)?,
        })
    }
}

py_instrument_getters!(PyCdsOption("CdsOption", module = "finstack_quant.valuations.instruments._credit.cds_option") |s| {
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

    underlying_is_index -> bool = s.inner.underlying_is_index;

    index_factor -> f64 = s.inner.index_factor;

    strike_index_factor -> Option<f64> = s.inner.strike_index_factor;

    realized_loss -> f64 = s.inner.realized_loss;
});

py_builder_setters!(PyCdsOptionBuilder("CdsOptionBuilder", module = "finstack_quant.valuations.instruments._credit.cds_option") |slf| {
    #[pyo3(text_signature = "($self, value)")]
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    strike(py: Python<'py>, value: &Bound<'py, PyAny>) {
        let strike: CdsOptionStrike = py_to_serde(py, value, "strike")?;
    } => |b| b.strike(strike);
    #[pyo3(text_signature = "($self, value)")]
    option_type(value: &str) {
        let parsed = parse_label(value, "option_type")?;
    } => |b| b.option_type(parsed);
    #[pyo3(text_signature = "($self, value)")]
    expiry(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.expiry(date);
    #[pyo3(text_signature = "($self, value)")]
    underlying_maturity(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.underlying_maturity(date);
    #[pyo3(text_signature = "($self, value)")]
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    #[pyo3(text_signature = "($self, value)")]
    settlement(value: &str) {
        let parsed = parse_label(value, "settlement")?;
    } => |b| b.settlement(parsed);
    #[pyo3(text_signature = "($self, value)")]
    exercise_settlement_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.exercise_settlement_date(date);
    #[pyo3(text_signature = "($self, value)")]
    underlying_start_date(value: &Bound<'_, PyAny>) {
        let date = py_to_date(value)?;
    } => |b| b.underlying_start_date(date);
    #[pyo3(text_signature = "($self, value)")]
    protection_start_convention(value: &str) {
        let parsed = parse_label(value, "protection_start_convention")?;
    } => |b| b.protection_start_convention(parsed);
    #[pyo3(text_signature = "($self, value)")]
    knockout(value: bool) => |b| b.knockout(value);
    #[pyo3(text_signature = "($self, value)")]
    recovery_rate(value: f64) => |b| b.recovery_rate(value);
    #[pyo3(text_signature = "($self, value)")]
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value));
    #[pyo3(text_signature = "($self, value)")]
    credit_curve_id(value: &str) => |b| b.credit_curve_id(CurveId::new(value));
    #[pyo3(text_signature = "($self, value)")]
    vol_surface_id(value: &str) => |b| b.vol_surface_id(CurveId::new(value));
    #[pyo3(text_signature = "($self, value)")]
    underlying_convention(value: &str) {
        let convention = parse_label::<CdsConvention>(value, "underlying_convention")?;
    } => |b| b.underlying_convention(convention);
    #[pyo3(text_signature = "($self, value)")]
    underlying_is_index(value: bool) => |b| b.underlying_is_index(value);
    #[pyo3(text_signature = "($self, value)")]
    index_factor(value: f64) => |b| b.index_factor(value);
    #[pyo3(text_signature = "($self, value)")]
    strike_index_factor(value: f64) => |b| b.strike_index_factor(value);
    #[pyo3(text_signature = "($self, value)")]
    realized_loss(value: f64) => |b| b.realized_loss(value);
    #[pyo3(text_signature = "($self, value)")]
    coupon_bp(value: &Bound<'_, PyAny>) {
        let coupon = crate::bindings::cashflows::builder::specs::decimal_bps_from_any(value)?;
    } => |b| b.coupon_bp(coupon);
    #[pyo3(text_signature = "($self, value)")]
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyCdsOption("CdsOption", module = "finstack_quant.valuations.instruments._credit.cds_option") |s, py, 'py| {
    strike -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.strike);
    expiry -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.expiry);
    underlying_maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.underlying_maturity);
    exercise_settlement_date -> PyResult<Option<Bound<'py, PyAny>>> = opt_date_to_py(py, s.inner.exercise_settlement_date);
    underlying_start_date -> PyResult<Option<Bound<'py, PyAny>>> = opt_date_to_py(py, s.inner.underlying_start_date);
    coupon_bp -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .coupon_bp
            .map(|value| decimal_to_py(py, value))
            .transpose()
    };
});
