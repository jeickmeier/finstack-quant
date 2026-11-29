//! Typed equity instruments: `EquityOption`.
//! Mirrors the `PyInterestRateSwap` pattern in `typed_rates.rs`.

use super::macros::py_py_getters;
use super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use pyo3::prelude::*;
use pyo3::types::PyDict;

use crate::bindings::date_utils::{date_to_py, dated_values_from_py, dates_from_py, py_to_date};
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
    EquityOption,
    module = "finstack_quant.valuations.instruments._equity",
    seed = finstack_quant_valuations::instruments::equity::equity_option::EquityOption::builder(),
);

#[pymethods]
impl PyEquityOption {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._equity", "EquityOption.example")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example() -> PyResult<Self> {
        finstack_quant_valuations::instruments::equity::equity_option::EquityOption::example()
            .map(|inner| Self { inner })
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._equity", "EquityOption.european")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, ticker, strike, expiry, quantity, currency, option_type)")]
    fn european(
        id: &str,
        ticker: &str,
        strike: f64,
        expiry: &Bound<'_, PyAny>,
        quantity: f64,
        currency: &Bound<'_, PyAny>,
        option_type: &str,
    ) -> PyResult<Self> {
        finstack_quant_valuations::instruments::equity::equity_option::EquityOption::european(
            id,
            ticker,
            strike,
            py_to_date(expiry)?,
            quantity,
            crate::bindings::core::currency::extract_currency(currency)?,
            parse_label(option_type, "option_type")?,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._equity", "EquityOption.implied_vol")]
    #[pyo3(text_signature = "($self, market, as_of, target_price)")]
    fn implied_vol(
        &self,
        market: PyRef<'_, PyMarketContext>,
        as_of: &Bound<'_, PyAny>,
        target_price: f64,
    ) -> PyResult<f64> {
        let py = market.py();
        let market = &market.inner;
        let as_of = py_to_date(as_of)?;
        py.detach(|| self.inner.implied_vol(market, as_of, target_price))
            .map_err(core_to_py)
    }
}

py_instrument_getters!(PyEquityOption("EquityOption", module = "finstack_quant.valuations.instruments._equity") |s| {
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
    #[pyo3(text_signature = "($self, value)")]
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    underlying_ticker(value: &str) => |b| b.underlying_ticker(value.to_string());
    #[pyo3(text_signature = "($self, value)")]
    strike(value: f64) => |b| b.strike(value);
    #[pyo3(text_signature = "($self, value)")]
    option_type(value: &str) {
        let option_type = parse_label(value, "option_type")?;
    } => |b| b.option_type(option_type);
    #[pyo3(text_signature = "($self, value)")]
    exercise_style(value: &str) {
        let exercise_style = parse_label(value, "exercise_style")?;
    } => |b| b.exercise_style(exercise_style);
    #[pyo3(text_signature = "($self, value)")]
    expiry(value: &Bound<'_, PyAny>) {
        let expiry = py_to_date(value)?;
    } => |b| b.expiry(expiry);
    #[pyo3(text_signature = "($self, value)")]
    day_count(value: &Bound<'_, PyAny>) {
        let day_count = extract_day_count(value)?;
    } => |b| b.day_count(day_count);
    #[pyo3(text_signature = "($self, value)")]
    settlement(value: &str) {
        let settlement = parse_label(value, "settlement")?;
    } => |b| b.settlement(settlement);
    #[pyo3(text_signature = "($self, date, spot, settlement_date, exercised)")]
    exercise(date: &Bound<'_, PyAny>, spot: f64, settlement_date: &Bound<'_, PyAny>, exercised: bool) {
        let exercise = finstack_quant_valuations::instruments::equity::equity_option::EquityOptionExercise::new(
            py_to_date(date)?,
            spot,
            py_to_date(settlement_date)?,
            exercised,
        );
    } => |b| b.exercise(exercise);
    #[pyo3(text_signature = "($self, value)")]
    quantity(value: f64) => |b| b.quantity(value);
    #[pyo3(text_signature = "($self, value)")]
    currency(value: &Bound<'_, PyAny>) {
        let ccy = crate::bindings::core::currency::extract_currency(value)?;
    } => |b| b.currency(ccy);
    #[pyo3(text_signature = "($self, value)")]
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    spot_id(value: &str) => |b| b.spot_id(PriceId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    vol_surface_id(value: &str) => |b| b.vol_surface_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    div_yield_id(value: &str) => |b| b.div_yield_id(PriceId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    discrete_dividends(value: Vec<(Bound<'py, PyAny>, f64)>) {
        let dividends = dated_values_from_py(&value)?;
    } => |b| b.discrete_dividends(dividends);
    #[pyo3(text_signature = "($self, value)")]
    exercise_dates(value: Vec<Bound<'py, PyAny>>) {
        let value = dates_from_py(&value)?;
    } => |b| b.exercise_dates(value);
    #[pyo3(text_signature = "($self, value)")]
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyEquityOption("EquityOption", module = "finstack_quant.valuations.instruments._equity") |s, py, 'py| {
    expiry -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.expiry);
    exercise -> PyResult<Option<Bound<'py, PyDict>>> = {
        let Some(exercise) = s.inner.exercise else {
            return Ok(None);
        };
        let out = PyDict::new(py);
        out.set_item("date", date_to_py(py, exercise.date)?)?;
        out.set_item("spot", exercise.spot)?;
        out.set_item("settlement_date", date_to_py(py, exercise.settlement_date)?)?;
        out.set_item("exercised", exercise.exercised)?;
        Ok(Some(out))
    };
    discrete_dividends -> PyResult<Vec<(Bound<'py, PyAny>, f64)>> = {
        s.inner
            .discrete_dividends
            .iter()
            .map(|(date, amount)| Ok((date_to_py(py, *date)?, *amount)))
            .collect()
    };
    exercise_dates -> PyResult<Option<Vec<Bound<'py, PyAny>>>> = {
        s.inner
            .exercise_dates
            .as_ref()
            .map(|dates| dates.iter().map(|d| date_to_py(py, *d)).collect())
            .transpose()
    };
});
