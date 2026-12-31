//! CapFloor Python bindings.

use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_getters, py_typed_instrument};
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
use crate::bindings::json_bridge::py_to_serde;
use finstack_quant_core::types::{CalendarId, CurveId, InstrumentId};

use super::super::super::convert::attributes_from_py;
use crate::bindings::extract::{decimal_bps_from_any, decimal_rate_from_any};
use crate::bindings::json_bridge::opt_serde_to_py;

use finstack_quant_valuations::instruments::rates::cap_floor::CapFloorBuilder;

#[pymethods]
impl PyCapFloor {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._rates.cap_floor", "CapFloor.implied_vol")]
    #[pyo3(text_signature = "($self, market, as_of, target_price, controls)")]
    fn implied_vol(
        &self,
        market: PyRef<'_, crate::bindings::core::market_data::context::PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        target_price: &PyMoney,
        controls: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let py = market.py();
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        let target_price = target_price.inner;
        let controls: finstack_quant_models::closed_form::IvControls =
            py_to_serde(py, controls, "controls")?;
        py.detach(|| {
            self.inner
                .implied_vol(market, as_of, target_price, &controls)
        })
        .map_err(crate::errors::core_to_py)
    }
}

/// Contextualize `ValueError` messages from exact decimal coercions with the
/// field name while preserving `TypeError` unchanged.
fn decimal_field(
    py: Python<'_>,
    result: PyResult<rust_decimal::Decimal>,
    what: &str,
) -> PyResult<rust_decimal::Decimal> {
    result.map_err(|err| {
        if err.is_instance_of::<pyo3::exceptions::PyValueError>(py) {
            crate::errors::value_error(format!("invalid {what}: {}", err.value(py)))
        } else {
            err
        }
    })
}

py_typed_instrument!(
    PyCapFloor("CapFloor"),
    finstack_quant_valuations::instruments::rates::cap_floor::CapFloor,
    PyCapFloorBuilder("CapFloorBuilder"),
    CapFloorBuilder,
    module = "finstack_quant.valuations.instruments._rates.cap_floor",
    seed = finstack_quant_valuations::instruments::rates::cap_floor::CapFloor::builder(),
    instrument_expiry,
    example,
);

py_getters!(PyCapFloor("CapFloor", module = "finstack_quant.valuations.instruments._rates.cap_floor") |s| {
    rate_option_type -> PyResult<String> = label(&s.inner.rate_option_type);

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    strike -> f64 = s.inner.strike.as_f64();

    spread_bp -> f64 = s.inner.spread_bp.as_f64();

    frequency -> PyTenor = PyTenor::from_inner(s.inner.frequency);

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    stub -> PyStubKind = PyStubKind::from_inner(s.inner.stub);

    business_day_convention -> PyResult<String> =
        label(&s.inner.business_day_convention);

    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    forward_curve_id -> String = s.inner.forward_curve_id.to_string();

    index_id -> Option<String> = s.inner.index_id.as_ref().map(ToString::to_string);

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    vol_type -> PyResult<String> = label(&s.inner.vol_type);

    vol_shift -> f64 = s.inner.vol_shift;
});

py_builder_setters!(PyCapFloorBuilder("CapFloorBuilder", module = "finstack_quant.valuations.instruments._rates.cap_floor") |slf| {
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    rate_option_type(value: &str) {
        let rate_option_type = parse_label(value, "rate_option_type")?;
    } => |b| b.rate_option_type(rate_option_type);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    strike(value: &Bound<'_, PyAny>) {
        let strike = decimal_field(value.py(), decimal_rate_from_any(value), "strike")?;
    } => |b| b.strike(strike);
    spread_bp(value: &Bound<'_, PyAny>) {
        let spread_bp = decimal_field(value.py(), decimal_bps_from_any(value), "spread_bp")?;
    } => |b| b.spread_bp(spread_bp);
    #[pyo3(text_signature = "($self, payment_date, amount)")]
    premium(payment_date: &Bound<'_, PyAny>, amount: &PyMoney) {
        let payment_date = py_to_date(payment_date)?;
    } => |b| b.premium((payment_date, amount.inner));
    start_date(value: &Bound<'_, PyAny>) {
        let start_date = py_to_date(value)?;
    } => |b| b.start_date(start_date);
    maturity(value: &Bound<'_, PyAny>) {
        let maturity = py_to_date(value)?;
    } => |b| b.maturity(maturity);
    frequency(value: &Bound<'_, PyAny>) {
        let tenor = crate::bindings::core::dates::tenor::extract_tenor(value)?;
    } => |b| b.frequency(tenor);
    day_count(value: &Bound<'_, PyAny>) {
        let day_count = extract_day_count(value)?;
    } => |b| b.day_count(day_count);
    stub(value: &Bound<'_, PyAny>) {
        let stub = extract_stub_kind_or(value, StubKind::ShortFront)?;
    } => |b| b.stub(stub);
    business_day_convention(value: &str) {
        let convention = value.parse().map_err(crate::errors::core_to_py)?;
    } => |b| b.business_day_convention(convention);
    calendar_id(value: &str) => |b| b.calendar_id(CalendarId::new(value.to_string()));
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value.to_string()));
    index_id(value: &str) => |b| b.index_id(value.into());
    forward_curve_id(value: &str) => |b| b.forward_curve_id(CurveId::new(value.to_string()));
    vol_surface_id(value: &str) => |b| b.vol_surface_id(CurveId::new(value.to_string()));
    vol_type(value: &str) {
        let vol_type = parse_label(value, "vol_type")?;
    } => |b| b.vol_type(vol_type);
    vol_shift(value: f64) => |b| b.vol_shift(value);
    overnight_coupon(py: Python<'py>, value: &Bound<'_, PyAny>) {
        let convention: finstack_quant_valuations::instruments::rates::cap_floor::OvernightCouponConvention =
            py_to_serde(py, value, "overnight_coupon")?;
    } => |b| b.overnight_coupon(convention);
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyCapFloor("CapFloor", module = "finstack_quant.valuations.instruments._rates.cap_floor") |s, py, 'py| {
    start_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.start_date);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    overnight_coupon -> PyResult<Option<Bound<'py, PyAny>>> = opt_serde_to_py(py, s.inner.overnight_coupon.as_ref());
    premium -> PyResult<Option<(Bound<'py, PyAny>, PyMoney)>> = {
        s.inner
            .premium
            .map(|(date, amount)| Ok((date_to_py(py, date)?, PyMoney::from_inner(amount))))
            .transpose()
    };
});
