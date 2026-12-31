//! Typed equity instruments: `EquityOption`.
//! Mirrors the `PyInterestRateSwap` pattern in `rates/swap.rs`.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use pyo3::prelude::*;
use pyo3::types::PyDict;

use crate::bindings::date_utils::{date_to_py, dates_from_py, opt_py_to_date, py_to_date};
use crate::errors::core_to_py;
use finstack_quant_core::types::{CurveId, InstrumentId, PriceId};

use super::super::convert::attributes_from_py;

use crate::bindings::core::market_data::context::PyMarketContext;
use finstack_quant_valuations::instruments::equity::equity_option::EquityOptionBuilder;

py_typed_instrument!(
    PyEquityOption("EquityOption"),
    finstack_quant_valuations::instruments::equity::equity_option::EquityOption,
    PyEquityOptionBuilder("EquityOptionBuilder"),
    EquityOptionBuilder,
    module = "finstack_quant.valuations.instruments._equity",
    seed = finstack_quant_valuations::instruments::equity::equity_option::EquityOption::builder(),
    example,
);

#[pymethods]
impl PyEquityOption {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._equity", "EquityOption.european")]
    #[staticmethod]
    #[pyo3(text_signature = "(params)")]
    fn european(params: &Bound<'_, PyAny>) -> PyResult<Self> {
        let params = crate::bindings::json_bridge::py_to_serde::<
            finstack_quant_valuations::instruments::equity::equity_option::EquityOptionParams,
        >(params.py(), params, "EquityOptionParams")?;
        finstack_quant_valuations::instruments::equity::equity_option::EquityOption::european(
            params,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._equity", "EquityOption.option_market_params")]
    #[pyo3(text_signature = "($self, market, as_of)")]
    fn option_market_params(
        &self,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<crate::bindings::models::closed_form::PyOptionMarketParams> {
        self.inner
            .option_market_params(&market.inner, py_to_date(as_of)?)
            .map(|inner| crate::bindings::models::closed_form::PyOptionMarketParams { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._equity", "EquityOption.implied_vol")]
    #[pyo3(text_signature = "($self, market, as_of, target_price, controls)")]
    fn implied_vol(
        &self,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        target_price: f64,
        controls: &Bound<'_, PyAny>,
    ) -> PyResult<f64> {
        let py = market.py();
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        let controls: finstack_quant_models::closed_form::IvControls =
            crate::bindings::json_bridge::py_to_serde(py, controls, "controls")?;
        py.detach(|| {
            self.inner
                .implied_vol(market, as_of, target_price, &controls)
        })
        .map_err(core_to_py)
    }
}

crate::bindings::macros::plot_accessor!(
    PyEquityOption,
    "EquityOption",
    module = "finstack_quant.valuations.instruments._equity"
);

py_getters!(PyEquityOption("EquityOption", module = "finstack_quant.valuations.instruments._equity") |s| {
    underlying_ticker -> String = s.inner.underlying_ticker.clone();

    strike -> f64 = s.inner.strike;

    option_type -> PyResult<String> = label(&s.inner.option_type);

    exercise_style -> PyResult<String> = label(&s.inner.exercise_style);

    quantity -> f64 = s.inner.quantity;

    currency -> String = s.inner.currency.to_string();

    day_count -> crate::bindings::core::dates::daycount::PyDayCount =
        crate::bindings::core::dates::daycount::PyDayCount::from_inner(s.inner.day_count);

    settlement -> PyResult<String> = label(&s.inner.settlement);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    spot_id -> String = s.inner.spot_id.to_string();

    vol_surface_id -> String = s.inner.vol_surface_id.to_string();

    div_yield_id -> Option<String> = s.inner.div_yield_id.as_ref().map(|id| id.to_string());
});

py_builder_setters!(PyEquityOptionBuilder("EquityOptionBuilder", module = "finstack_quant.valuations.instruments._equity") |slf| {
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    underlying_ticker(value: &str) => |b| b.underlying_ticker(value.to_string());
    strike(value: f64) => |b| b.strike(value);
    option_type(value: &str) {
        let option_type = parse_label(value, "option_type")?;
    } => |b| b.option_type(option_type);
    exercise_style(value: &str) {
        let exercise_style = parse_label(value, "exercise_style")?;
    } => |b| b.exercise_style(exercise_style);
    expiry(value: &Bound<'_, PyAny>) {
        let expiry = py_to_date(value)?;
    } => |b| b.expiry(expiry);
    payment_date(value: Option<&Bound<'_, PyAny>>) {
        let payment_date = opt_py_to_date(value)?;
    } => |b| b.payment_date_opt(payment_date);
    day_count(value: &Bound<'_, PyAny>) {
        let day_count = extract_day_count(value)?;
    } => |b| b.day_count(day_count);
    settlement(value: &str) {
        let settlement = parse_label(value, "settlement")?;
    } => |b| b.settlement(settlement);
    #[pyo3(signature = (date, spot, settlement_date, exercised, discharged = false))]
    #[pyo3(text_signature = "($self, date, spot, settlement_date, exercised, discharged=False)")]
    exercise(date: &Bound<'_, PyAny>, spot: f64, settlement_date: &Bound<'_, PyAny>, exercised: bool, discharged: bool) {
        let exercise = finstack_quant_valuations::instruments::equity::equity_option::EquityOptionExercise::new(
            py_to_date(date)?,
            spot,
            py_to_date(settlement_date)?,
            exercised,
        )
        .with_discharged(discharged);
    } => |b| b.exercise(exercise);
    quantity(value: f64) => |b| b.quantity(value);
    currency(value: &Bound<'_, PyAny>) {
        let ccy = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.currency(ccy);
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value.to_string()));
    spot_id(value: &str) => |b| b.spot_id(PriceId::new(value.to_string()));
    vol_surface_id(value: &str) => |b| b.vol_surface_id(CurveId::new(value.to_string()));
    div_yield_id(value: &str) => |b| b.div_yield_id(PriceId::new(value.to_string()));
    discrete_dividends(value: &Bound<'_, PyAny>) {
        let dividends = crate::bindings::json_bridge::py_to_serde(value.py(), value, "discrete_dividends")?;
    } => |b| b.discrete_dividends(dividends);
    exercise_dates(value: Vec<Bound<'py, PyAny>>) {
        let value = dates_from_py(&value)?;
    } => |b| b.exercise_dates(value);
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyEquityOption("EquityOption", module = "finstack_quant.valuations.instruments._equity") |s, py, 'py| {
    expiry -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.expiry);
    payment_date -> PyResult<Option<Bound<'py, PyAny>>> = s.inner.payment_date.map(|d| date_to_py(py, d)).transpose();
    exercise -> PyResult<Option<Bound<'py, PyDict>>> = {
        let Some(exercise) = s.inner.exercise else {
            return Ok(None);
        };
        let out = PyDict::new(py);
        out.set_item("date", date_to_py(py, exercise.date)?)?;
        out.set_item("spot", exercise.spot)?;
        out.set_item("settlement_date", date_to_py(py, exercise.settlement_date)?)?;
        out.set_item("exercised", exercise.exercised)?;
        out.set_item("discharged", exercise.discharged)?;
        Ok(Some(out))
    };
    discrete_dividends -> PyResult<Bound<'py, PyAny>> =
        crate::bindings::json_bridge::serde_to_py(py, &s.inner.discrete_dividends);
    exercise_dates -> PyResult<Option<Vec<Bound<'py, PyAny>>>> = {
        s.inner
            .exercise_dates
            .as_ref()
            .map(|dates| dates.iter().map(|d| date_to_py(py, *d)).collect())
            .transpose()
    };
});
