//! Closed-form analytic option primitives (Black-Scholes, Black-76, Bachelier,
//! shifted Black, Heston Fourier, implied vol, and closed-form exotics).
//!
//! Thin wrappers around `finstack_quant_models::closed_form`
//! that expose the per-unit pricing and Greek formulas to Python without
//! requiring a full `MarketContext` / `Instrument` round trip.
//!
//! Conventions mirror the underlying Rust crate:
//!
//! - `rate`, `div_yield` are continuously-compounded annualized rates (decimal).
//! - `vol` is annualized lognormal volatility (decimal); `normal_vol` is an
//!   absolute (Bachelier) volatility in the units of the forward.
//! - `expiry` is time to expiry in years.
//! - Black-Scholes Greeks use canonical Rust scaling: `vega` and `rho_*` are
//!   per-1% move and `theta` is per day under ACT/365 (or 252 via
//!   `theta_days_per_year`). Forward-option Greeks are undiscounted and their
//!   `vega` is per unit volatility change.
//! - `bs_greeks` and the barrier / lookback / quanto prices use `OptionMarketParams`.
//!   Asian pricing takes one `AsianPriceParams` dictionary of prepared fixings and
//!   payment terms. Heston pricing takes the option contract and variance dynamics separately.

use crate::bindings::core::table::{PyArrowTable, PyLabeledSeries};
use crate::bindings::dataframe_utils::{
    extract_f64_vec, extract_real_f64, is_pandas_series, is_polars_series,
};
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::json_bridge::{
    deserialize_json_with_context, extract_typed_or_serde, py_to_serde,
};
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::core_to_py;
use finstack_quant_models::closed_form::{
    AsianPriceParams, BsGreeks, DEFAULT_LOOKBACK_STRIKE_TYPE, DEFAULT_THETA_DAYS_PER_YEAR,
    DeltaHedgeLedger, DeltaHedgeRow, ForwardGreeks, IvControls, OptionCalculation,
    OptionCalculationResult, OptionGreeks, OptionModel, asian_option_price, bachelier_greeks,
    bachelier_price, barrier_option_price, black_shifted_greeks, black_shifted_price,
    black76_greeks, black76_price, bs_greeks, bs_price, heston_price, implied_vol,
    lookback_option_price, option_calculation, quanto_option_price, vanilla_expiry_payoff,
    vanilla_expiry_payoff_curve,
};
use finstack_quant_models::types::{OptionContractParams, OptionMarketParams, OptionType};
use finstack_quant_models::volatility::heston::HestonParams;
use numpy::{IntoPyArray, PyArray1, PyArrayDescrMethods, PyUntypedArray, PyUntypedArrayMethods};
use pyo3::prelude::*;

/// Extract a typed market, or convert it from its canonical dictionary.
///
/// Shared by the closed-form and Monte Carlo option bindings.
pub(crate) fn option_market(market: &Bound<'_, PyAny>) -> PyResult<OptionMarketParams> {
    extract_typed_or_serde(
        market,
        "OptionMarketParams",
        |market: &PyOptionMarketParams| market.inner.clone(),
    )
}

#[doc = pydoc!("finstack_quant.models._closed_form", "OptionMarketParams")]
#[pyclass(
    name = "OptionMarketParams",
    module = "finstack_quant.models",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyOptionMarketParams {
    pub(crate) inner: OptionMarketParams,
}

serde_repr!(PyOptionMarketParams, "OptionMarketParams");
wire_methods!(
    PyOptionMarketParams,
    OptionMarketParams,
    "OptionMarketParams",
    module = "finstack_quant.models._closed_form",
    validate = validate_allow_zero_vol
);

#[pymethods]
impl PyOptionMarketParams {
    #[doc = pydoc!("finstack_quant.models._closed_form", "OptionMarketParams.__init__")]
    #[new]
    #[pyo3(signature = (*, spot, strike, rate, dividend_yield, volatility, time_to_expiry, option_type))]
    fn new(
        spot: f64,
        strike: f64,
        rate: f64,
        dividend_yield: f64,
        volatility: f64,
        time_to_expiry: f64,
        option_type: &str,
    ) -> PyResult<Self> {
        let inner = OptionMarketParams {
            spot,
            strike,
            rate,
            volatility,
            time_to_expiry,
            dividend_yield,
            option_type: crate::bindings::extract::parse_label(option_type, "option_type")?,
        };
        inner.validate_allow_zero_vol().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = pydoc!("finstack_quant.models._closed_form", "OptionMarketParams.contract")]
    fn contract(&self) -> PyOptionContractParams {
        PyOptionContractParams {
            inner: self.inner.contract(),
        }
    }
}

py_getters!(PyOptionMarketParams("OptionMarketParams", module = "finstack_quant.models._closed_form") |s| {
    option_type -> String = s.inner.option_type.to_string();
    spot -> f64 = s.inner.spot;
    strike -> f64 = s.inner.strike;
    rate -> f64 = s.inner.rate;
    dividend_yield -> f64 = s.inner.dividend_yield;
    volatility -> f64 = s.inner.volatility;
    time_to_expiry -> f64 = s.inner.time_to_expiry;
});

pub(crate) fn option_contract(contract: &Bound<'_, PyAny>) -> PyResult<OptionContractParams> {
    extract_typed_or_serde(
        contract,
        "OptionContractParams",
        |contract: &PyOptionContractParams| contract.inner,
    )
}

#[doc = pydoc!("finstack_quant.models._closed_form", "OptionContractParams")]
#[pyclass(
    name = "OptionContractParams",
    module = "finstack_quant.models",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, PartialEq)]
struct PyOptionContractParams {
    inner: OptionContractParams,
}

serde_repr!(PyOptionContractParams, "OptionContractParams");
wire_methods!(
    PyOptionContractParams,
    OptionContractParams,
    "OptionContractParams",
    module = "finstack_quant.models._closed_form",
    validate
);

#[pymethods]
impl PyOptionContractParams {
    #[doc = pydoc!("finstack_quant.models._closed_form", "OptionContractParams.__init__")]
    #[new]
    #[pyo3(signature = (*, spot, strike, rate, dividend_yield, time_to_expiry, option_type))]
    fn new(
        spot: f64,
        strike: f64,
        rate: f64,
        dividend_yield: f64,
        time_to_expiry: f64,
        option_type: &str,
    ) -> PyResult<Self> {
        let inner = OptionContractParams {
            spot,
            strike,
            rate,
            time_to_expiry,
            dividend_yield,
            option_type: crate::bindings::extract::parse_label(option_type, "option_type")?,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = pydoc!("finstack_quant.models._closed_form", "OptionContractParams.with_volatility")]
    fn with_volatility(&self, volatility: f64) -> PyResult<PyOptionMarketParams> {
        let inner = self.inner.with_volatility(volatility).map_err(core_to_py)?;
        Ok(PyOptionMarketParams { inner })
    }
}

py_getters!(PyOptionContractParams("OptionContractParams", module = "finstack_quant.models._closed_form") |s| {
    option_type -> String = s.inner.option_type.to_string();
    spot -> f64 = s.inner.spot;
    strike -> f64 = s.inner.strike;
    rate -> f64 = s.inner.rate;
    dividend_yield -> f64 = s.inner.dividend_yield;
    time_to_expiry -> f64 = s.inner.time_to_expiry;
});

const BS_GREEK_LABELS: [&str; 6] = ["delta", "gamma", "vega", "theta", "rho_r", "rho_q"];

// BsGreeks

#[doc = pydoc!("finstack_quant.models._closed_form", "BsGreeks")]
#[pyclass(
    name = "BsGreeks",
    module = "finstack_quant.models",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyBsGreeks {
    pub(crate) inner: BsGreeks,
}

impl PyBsGreeks {
    pub(crate) fn from_inner(inner: BsGreeks) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyBsGreeks {
    #[doc = pydoc!("finstack_quant.models._closed_form", "BsGreeks.is_valid")]
    fn is_valid(&self) -> bool {
        self.inner.is_valid()
    }

    #[doc = pydoc!("finstack_quant.models._closed_form", "BsGreeks.to_series")]
    fn to_series(&self) -> PyResult<PyLabeledSeries> {
        let labels: Vec<String> = BS_GREEK_LABELS.iter().map(|s| (*s).to_string()).collect();
        Ok(PyLabeledSeries::from_f64("bs_greeks", labels, self.values())?.with_index_name("greek"))
    }
}

serde_repr!(PyBsGreeks, "BsGreeks");

py_getters!(PyBsGreeks("BsGreeks", module = "finstack_quant.models._closed_form") |s| {
    delta -> f64 = s.inner.get_delta();
    gamma -> f64 = s.inner.get_gamma();
    vega -> f64 = s.inner.get_vega();
    theta -> f64 = s.inner.get_theta();
    rho_r -> f64 = s.inner.get_rho_r();
    rho_q -> f64 = s.inner.get_rho_q();
});

tabular_methods!(
    PyBsGreeks,
    "BsGreeks",
    module = "finstack_quant.models._closed_form"
);
wire_methods!(
    PyBsGreeks,
    BsGreeks,
    "BsGreeks",
    module = "finstack_quant.models._closed_form"
);

impl PyBsGreeks {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }

    fn values(&self) -> Vec<f64> {
        vec![
            self.inner.get_delta(),
            self.inner.get_gamma(),
            self.inner.get_vega(),
            self.inner.get_theta(),
            self.inner.get_rho_r(),
            self.inner.get_rho_q(),
        ]
    }
}

// DeltaHedgeLedger

#[doc = pydoc!("finstack_quant.models._closed_form", "DeltaHedgeRow")]
#[pyclass(
    name = "DeltaHedgeRow",
    module = "finstack_quant.models",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyDeltaHedgeRow {
    pub(crate) inner: DeltaHedgeRow,
}

#[pymethods]
impl PyDeltaHedgeRow {
    #[doc = pydoc!("finstack_quant.models._closed_form", "DeltaHedgeRow.date")]
    #[getter]
    fn date<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.date)
    }
}

serde_repr!(PyDeltaHedgeRow, "DeltaHedgeRow");
wire_methods!(
    PyDeltaHedgeRow,
    DeltaHedgeRow,
    "DeltaHedgeRow",
    module = "finstack_quant.models._closed_form"
);

py_getters!(PyDeltaHedgeRow("DeltaHedgeRow", module = "finstack_quant.models._closed_form") |s| {
    spot -> f64 = s.inner.spot;
    option_value -> f64 = s.inner.option_value;
    delta -> f64 = s.inner.delta;
    shares -> f64 = s.inner.shares;
    cash -> f64 = s.inner.cash;
    interest -> f64 = s.inner.interest;
    dividends -> f64 = s.inner.dividends;
    pnl -> f64 = s.inner.pnl;
    gamma_theta_pnl -> f64 = s.inner.gamma_theta_pnl;
    cumulative_pnl -> f64 = s.inner.cumulative_pnl;
});

#[doc = pydoc!("finstack_quant.models._closed_form", "DeltaHedgeLedger")]
#[pyclass(
    name = "DeltaHedgeLedger",
    module = "finstack_quant.models",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyDeltaHedgeLedger {
    pub(crate) inner: DeltaHedgeLedger,
}

#[pymethods]
impl PyDeltaHedgeLedger {
    fn __repr__(&self) -> String {
        format!(
            "DeltaHedgeLedger(quantity={}, rows={})",
            self.inner.quantity,
            self.inner.rows.len()
        )
    }
}

impl PyDeltaHedgeLedger {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

wire_methods!(
    PyDeltaHedgeLedger,
    DeltaHedgeLedger,
    "DeltaHedgeLedger",
    module = "finstack_quant.models._closed_form"
);
tabular_methods!(
    PyDeltaHedgeLedger,
    "DeltaHedgeLedger",
    module = "finstack_quant.models._closed_form"
);

py_getters!(PyDeltaHedgeLedger("DeltaHedgeLedger", module = "finstack_quant.models._closed_form") |s| {
    quantity -> f64 = s.inner.quantity;
    rows -> Vec<PyDeltaHedgeRow> = s
        .inner
        .rows
        .iter()
        .map(|inner| PyDeltaHedgeRow { inner: inner.clone() })
        .collect();
});

#[doc = pydoc!("finstack_quant.models._closed_form", "delta_hedge")]
#[pyfunction]
#[pyo3(text_signature = "(market, quantity, as_of, closes)")]
fn delta_hedge(
    py: Python<'_>,
    market: &Bound<'_, PyAny>,
    quantity: f64,
    as_of: &Bound<'_, PyAny>,
    closes: Vec<(Bound<'_, PyAny>, f64)>,
) -> PyResult<PyDeltaHedgeLedger> {
    let market = option_market(market)?;
    let as_of = py_to_date(as_of)?;
    let closes = closes
        .iter()
        .map(|(date, level)| Ok((py_to_date(date)?, *level)))
        .collect::<PyResult<Vec<_>>>()?;
    py.detach(|| finstack_quant_models::closed_form::delta_hedge(&market, quantity, as_of, &closes))
        .map(|inner| PyDeltaHedgeLedger { inner })
        .map_err(core_to_py)
}

// ForwardGreeks

const FORWARD_GREEK_LABELS: [&str; 3] = ["delta", "gamma", "vega"];

#[doc = pydoc!("finstack_quant.models._closed_form", "ForwardGreeks")]
#[pyclass(
    name = "ForwardGreeks",
    module = "finstack_quant.models",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyForwardGreeks {
    pub(crate) inner: ForwardGreeks,
}

#[pymethods]
impl PyForwardGreeks {
    #[doc = pydoc!("finstack_quant.models._closed_form", "ForwardGreeks.to_series")]
    fn to_series(&self) -> PyResult<PyLabeledSeries> {
        let labels: Vec<String> = FORWARD_GREEK_LABELS
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let values = vec![
            self.inner.get_delta(),
            self.inner.get_gamma(),
            self.inner.get_vega(),
        ];
        Ok(PyLabeledSeries::from_f64("forward_greeks", labels, values)?.with_index_name("greek"))
    }
}

serde_repr!(PyForwardGreeks, "ForwardGreeks");

py_getters!(PyForwardGreeks("ForwardGreeks", module = "finstack_quant.models._closed_form") |s| {
    delta -> f64 = s.inner.get_delta();
    gamma -> f64 = s.inner.get_gamma();
    vega -> f64 = s.inner.get_vega();
});

impl PyForwardGreeks {
    fn from_inner(inner: ForwardGreeks) -> Self {
        Self { inner }
    }

    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyForwardGreeks,
    "ForwardGreeks",
    module = "finstack_quant.models._closed_form"
);
wire_methods!(
    PyForwardGreeks,
    ForwardGreeks,
    "ForwardGreeks",
    module = "finstack_quant.models._closed_form"
);

// OptionCalculationResult

#[doc = pydoc!("finstack_quant.models._closed_form", "OptionCalculationResult")]
#[pyclass(
    name = "OptionCalculationResult",
    module = "finstack_quant.models",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyOptionCalculationResult {
    pub(crate) inner: OptionCalculationResult,
}

py_getters!(PyOptionCalculationResult("OptionCalculationResult", module = "finstack_quant.models._closed_form") |s| {
    price -> f64 = s.inner.get_price();
    vol -> f64 = s.inner.get_vol();
});

py_py_getters!(PyOptionCalculationResult("OptionCalculationResult", module = "finstack_quant.models._closed_form") |s, py, 'py| {
    greeks -> PyResult<Py<PyAny>> = match s.inner.get_greeks() {
        Some(OptionGreeks::BlackScholes(greeks)) => Ok(Py::new(py, PyBsGreeks::from_inner(greeks))?.into_any()),
        None => Ok(py.None()),
        Some(OptionGreeks::Forward(inner)) => Ok(Py::new(py, PyForwardGreeks::from_inner(inner))?.into_any()),
    };
});

serde_repr!(PyOptionCalculationResult, "OptionCalculationResult");

wire_methods!(
    PyOptionCalculationResult,
    OptionCalculationResult,
    "OptionCalculationResult",
    module = "finstack_quant.models._closed_form"
);

#[doc = pydoc!("finstack_quant.models._closed_form", "option_calculation")]
#[pyfunction(name = "option_calculation")]
#[pyo3(text_signature = "(request)")]
fn option_calculation_wrapper(request: &Bound<'_, PyAny>) -> PyResult<PyOptionCalculationResult> {
    let py = request.py();
    let request: OptionCalculation = py_to_serde(py, request, "OptionCalculation")?;
    let inner = py
        .detach(|| option_calculation(&request))
        .map_err(core_to_py)?;
    Ok(PyOptionCalculationResult { inner })
}

fn option_axis(obj: Option<&Bound<'_, PyAny>>, label: &str) -> PyResult<Option<Vec<f64>>> {
    let Some(obj) = obj else {
        return Ok(None);
    };
    if let Ok(array) = obj.cast::<PyUntypedArray>() {
        if array.ndim() == 0 && matches!(array.dtype().kind(), b'f' | b'i' | b'u' | b'b') {
            let value = extract_real_f64(&obj.call_method0("item")?, label)?;
            return Ok(Some(vec![value]));
        }
        return extract_f64_vec(obj, label).map(Some);
    }
    if !is_pandas_series(obj)?
        && !is_polars_series(obj)?
        && let Ok(value) = extract_real_f64(obj, label)
    {
        return Ok(Some(vec![value]));
    }
    extract_f64_vec(obj, label).map(Some)
}

#[doc = pydoc!("finstack_quant.models._closed_form", "bs_price_many")]
#[pyfunction]
#[pyo3(signature = (market, spots=None, strikes=None))]
fn bs_price_many<'py>(
    market: &Bound<'py, PyAny>,
    spots: Option<&Bound<'py, PyAny>>,
    strikes: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyArray1<f64>>> {
    let py = market.py();
    let market = option_market(market)?;
    let spots = option_axis(spots, "spots")?;
    let strikes = option_axis(strikes, "strikes")?;
    py.detach(|| {
        finstack_quant_models::closed_form::bs_price_many(
            &market,
            spots.as_deref(),
            strikes.as_deref(),
        )
    })
    .map(|prices| prices.into_pyarray(py))
    .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models._closed_form", "bs_greeks_many")]
#[pyfunction]
#[pyo3(
    signature = (market, spots=None, strikes=None, theta_days_per_year=DEFAULT_THETA_DAYS_PER_YEAR),
    text_signature = "(market, spots=None, strikes=None, theta_days_per_year=365.0)"
)]
fn bs_greeks_many(
    market: &Bound<'_, PyAny>,
    spots: Option<&Bound<'_, PyAny>>,
    strikes: Option<&Bound<'_, PyAny>>,
    theta_days_per_year: f64,
) -> PyResult<Vec<Option<PyBsGreeks>>> {
    let py = market.py();
    let market = option_market(market)?;
    let spots = option_axis(spots, "spots")?;
    let strikes = option_axis(strikes, "strikes")?;
    py.detach(|| {
        finstack_quant_models::closed_form::bs_greeks_many(
            &market,
            spots.as_deref(),
            strikes.as_deref(),
            theta_days_per_year,
        )
    })
    .map(|rows| {
        rows.into_iter()
            .map(|row| row.map(PyBsGreeks::from_inner))
            .collect()
    })
    .map_err(core_to_py)
}

// bs_price

#[doc = pydoc!("finstack_quant.models._closed_form", "bs_price")]
#[pyfunction(name = "bs_price")]
fn bs_price_wrapper(market: &Bound<'_, PyAny>) -> PyResult<f64> {
    bs_price(&option_market(market)?).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models._closed_form", "vanilla_expiry_payoff")]
#[pyfunction(name = "vanilla_expiry_payoff")]
#[pyo3(signature = (spot, strike, is_call))]
fn vanilla_expiry_payoff_wrapper(spot: f64, strike: f64, is_call: bool) -> PyResult<f64> {
    vanilla_expiry_payoff(spot, strike, OptionType::from(is_call)).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models._closed_form", "vanilla_expiry_payoff_curve")]
#[pyfunction(name = "vanilla_expiry_payoff_curve")]
#[pyo3(signature = (strike, is_call))]
fn vanilla_expiry_payoff_curve_wrapper(strike: f64, is_call: bool) -> PyResult<Vec<(f64, f64)>> {
    vanilla_expiry_payoff_curve(strike, OptionType::from(is_call)).map_err(core_to_py)
}

// bs_greeks

#[doc = pydoc!("finstack_quant.models._closed_form", "bs_greeks")]
#[pyfunction(name = "bs_greeks")]
#[pyo3(
    signature = (market, theta_days_per_year=DEFAULT_THETA_DAYS_PER_YEAR),
    text_signature = "(market, theta_days_per_year=365.0)"
)]
fn bs_greeks_wrapper(
    market: &Bound<'_, PyAny>,
    theta_days_per_year: f64,
) -> PyResult<Option<PyBsGreeks>> {
    // theta_days_per_year validation (finite, > 0) lives in `bs_greeks`.
    bs_greeks(&option_market(market)?, theta_days_per_year)
        .map(|g| g.map(PyBsGreeks::from_inner))
        .map_err(core_to_py)
}

// implied_vol

#[doc = pydoc!("finstack_quant.models._closed_form", "implied_vol")]
#[pyfunction(name = "implied_vol")]
#[pyo3(signature = (model, price, controls))]
fn implied_vol_wrapper(
    model: &Bound<'_, PyAny>,
    price: f64,
    controls: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    let py = model.py();
    let model: OptionModel = py_to_serde(py, model, "model")?;
    let controls: IvControls = py_to_serde(py, controls, "controls")?;
    py.detach(|| implied_vol(&model, price, &controls))
        .map_err(core_to_py)
}

// black76_price / black76_greeks

#[doc = pydoc!("finstack_quant.models._closed_form", "black76_price")]
#[pyfunction(name = "black76_price")]
#[pyo3(signature = (forward, strike, vol, expiry, is_call))]
fn black76_price_wrapper(
    forward: f64,
    strike: f64,
    vol: f64,
    expiry: f64,
    is_call: bool,
) -> PyResult<f64> {
    black76_price(forward, strike, vol, expiry, OptionType::from(is_call)).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models._closed_form", "black76_greeks")]
#[pyfunction(name = "black76_greeks")]
#[pyo3(signature = (forward, strike, vol, expiry, is_call))]
fn black76_greeks_wrapper(
    forward: f64,
    strike: f64,
    vol: f64,
    expiry: f64,
    is_call: bool,
) -> PyResult<Option<PyForwardGreeks>> {
    black76_greeks(forward, strike, vol, expiry, OptionType::from(is_call))
        .map(|g| g.map(PyForwardGreeks::from_inner))
        .map_err(core_to_py)
}

// bachelier_price / bachelier_greeks

#[doc = pydoc!("finstack_quant.models._closed_form", "bachelier_price")]
#[pyfunction(name = "bachelier_price")]
#[pyo3(signature = (forward, strike, normal_vol, expiry, is_call))]
fn bachelier_price_wrapper(
    forward: f64,
    strike: f64,
    normal_vol: f64,
    expiry: f64,
    is_call: bool,
) -> PyResult<f64> {
    bachelier_price(
        forward,
        strike,
        normal_vol,
        expiry,
        OptionType::from(is_call),
    )
    .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models._closed_form", "bachelier_greeks")]
#[pyfunction(name = "bachelier_greeks")]
#[pyo3(signature = (forward, strike, normal_vol, expiry, is_call))]
fn bachelier_greeks_wrapper(
    forward: f64,
    strike: f64,
    normal_vol: f64,
    expiry: f64,
    is_call: bool,
) -> PyResult<Option<PyForwardGreeks>> {
    bachelier_greeks(
        forward,
        strike,
        normal_vol,
        expiry,
        OptionType::from(is_call),
    )
    .map(|g| g.map(PyForwardGreeks::from_inner))
    .map_err(core_to_py)
}

// black_shifted_price / black_shifted_greeks

#[doc = pydoc!("finstack_quant.models._closed_form", "black_shifted_price")]
#[pyfunction(name = "black_shifted_price")]
#[pyo3(signature = (forward, strike, vol, expiry, shift, is_call))]
fn black_shifted_price_wrapper(
    forward: f64,
    strike: f64,
    vol: f64,
    expiry: f64,
    shift: f64,
    is_call: bool,
) -> PyResult<f64> {
    black_shifted_price(
        forward,
        strike,
        vol,
        expiry,
        shift,
        OptionType::from(is_call),
    )
    .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models._closed_form", "black_shifted_greeks")]
#[pyfunction(name = "black_shifted_greeks")]
#[pyo3(signature = (forward, strike, vol, expiry, shift, is_call))]
fn black_shifted_greeks_wrapper(
    forward: f64,
    strike: f64,
    vol: f64,
    expiry: f64,
    shift: f64,
    is_call: bool,
) -> PyResult<Option<PyForwardGreeks>> {
    black_shifted_greeks(
        forward,
        strike,
        vol,
        expiry,
        shift,
        OptionType::from(is_call),
    )
    .map(|greeks| greeks.map(PyForwardGreeks::from_inner))
    .map_err(core_to_py)
}

// barrier_option_price

#[doc = pydoc!("finstack_quant.models._closed_form", "barrier_option_price")]
#[pyfunction(name = "barrier_option_price")]
#[pyo3(signature = (market, barrier, direction, knock))]
fn barrier_option_price_wrapper(
    market: &Bound<'_, PyAny>,
    barrier: f64,
    direction: &str,
    knock: &str,
) -> PyResult<f64> {
    barrier_option_price(&option_market(market)?, barrier, direction, knock).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models._closed_form", "asian_option_price")]
#[pyfunction(name = "asian_option_price")]
fn asian_option_wrapper(py: Python<'_>, params: &Bound<'_, PyAny>) -> PyResult<f64> {
    let params: AsianPriceParams = if let Ok(text) = params.cast::<pyo3::types::PyString>() {
        deserialize_json_with_context(text.to_str()?, "invalid AsianPriceParams")?
    } else {
        py_to_serde(py, params, "AsianPriceParams")?
    };
    py.detach(move || asian_option_price(&params))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models._closed_form", "lookback_option_price")]
#[pyfunction(name = "lookback_option_price")]
#[pyo3(signature = (market, extremum, strike_type=DEFAULT_LOOKBACK_STRIKE_TYPE))]
#[pyo3(text_signature = "(market, extremum, strike_type='fixed')")]
fn lookback_option_wrapper(
    market: &Bound<'_, PyAny>,
    extremum: f64,
    strike_type: &str,
) -> PyResult<f64> {
    lookback_option_price(&option_market(market)?, extremum, strike_type).map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.models._closed_form", "quanto_option_price")]
#[pyfunction(name = "quanto_option_price")]
#[pyo3(signature = (market, rate_foreign, vol_fx, correlation))]
fn quanto_option_wrapper(
    market: &Bound<'_, PyAny>,
    rate_foreign: f64,
    vol_fx: f64,
    correlation: f64,
) -> PyResult<f64> {
    quanto_option_price(&option_market(market)?, rate_foreign, vol_fx, correlation)
        .map_err(core_to_py)
}

/// Extract native Heston variance dynamics from the typed or structured host value.
pub(crate) fn heston_params(params: &Bound<'_, PyAny>) -> PyResult<HestonParams> {
    extract_typed_or_serde(params, "HestonParams", |params: &PyHestonParams| {
        params.inner
    })
}

#[doc = pydoc!("finstack_quant.models._closed_form", "HestonParams")]
#[pyclass(
    name = "HestonParams",
    module = "finstack_quant.models",
    frozen,
    eq,
    from_py_object
)]
#[derive(Clone, PartialEq)]
struct PyHestonParams {
    inner: HestonParams,
}

#[pymethods]
impl PyHestonParams {
    #[doc = pydoc!("finstack_quant.models._closed_form", "HestonParams.__init__")]
    #[new]
    #[pyo3(signature = (*, v0, kappa, theta, vol_of_vol, rho))]
    fn new(v0: f64, kappa: f64, theta: f64, vol_of_vol: f64, rho: f64) -> PyResult<Self> {
        let inner = HestonParams::new(v0, kappa, theta, vol_of_vol, rho).map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = pydoc!("finstack_quant.models._closed_form", "HestonParams.satisfies_feller")]
    fn satisfies_feller(&self) -> bool {
        self.inner.satisfies_feller()
    }
}

serde_repr!(PyHestonParams, "HestonParams");

py_getters!(PyHestonParams("HestonParams", module = "finstack_quant.models._closed_form") |s| {
    v0 -> f64 = s.inner.v0;
    kappa -> f64 = s.inner.kappa;
    theta -> f64 = s.inner.theta;
    vol_of_vol -> f64 = s.inner.vol_of_vol;
    rho -> f64 = s.inner.rho;
});

wire_methods!(
    PyHestonParams,
    HestonParams,
    "HestonParams",
    module = "finstack_quant.models._closed_form"
);

#[doc = pydoc!("finstack_quant.models._closed_form", "heston_price")]
#[pyfunction(name = "heston_price")]
#[pyo3(signature = (contract, heston))]
fn heston_price_wrapper(
    py: Python<'_>,
    contract: &Bound<'_, PyAny>,
    heston: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    let contract = option_contract(contract)?;
    let heston = heston_params(heston)?;
    py.detach(move || heston_price(&contract, &heston))
        .map_err(core_to_py)
}

/// Register the analytic option primitives on the models submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyBsGreeks>()?;
    m.add_class::<PyOptionMarketParams>()?;
    m.add_class::<PyOptionContractParams>()?;
    m.add_class::<PyHestonParams>()?;
    m.add_class::<PyDeltaHedgeLedger>()?;
    m.add_class::<PyDeltaHedgeRow>()?;
    m.add_class::<PyForwardGreeks>()?;
    m.add_class::<PyOptionCalculationResult>()?;
    m.add_function(wrap_pyfunction!(option_calculation_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(bs_price_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(bs_price_many, m)?)?;
    m.add_function(wrap_pyfunction!(bs_greeks_many, m)?)?;
    m.add_function(wrap_pyfunction!(delta_hedge, m)?)?;
    m.add_function(wrap_pyfunction!(vanilla_expiry_payoff_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(vanilla_expiry_payoff_curve_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(bs_greeks_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(implied_vol_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(black76_price_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(black76_greeks_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(bachelier_price_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(bachelier_greeks_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(black_shifted_price_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(black_shifted_greeks_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(barrier_option_price_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(asian_option_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(lookback_option_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(quanto_option_wrapper, m)?)?;
    m.add_function(wrap_pyfunction!(heston_price_wrapper, m)?)?;
    Ok(())
}
