//! Promoted bond analytics: multi-curve ASW, quoted-yield risk, constant-yield
//! horizon repricing, explicit-basis MOIC, Moosmüller / fixed-path I-spread
//! price inversion, and strict settlement resolution.

use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::fixed_income::bond::{
    self, AswSwapLegSpec, BondYieldRisk, IssuePrice, YieldCompounding,
};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PySequence};

use super::PyBond;
use crate::bindings::core::dates::calendar::extract_business_day_convention;
use crate::bindings::core::dates::daycount::{PyDayCount, extract_day_count};
use crate::bindings::core::dates::schedule::extract_stub_kind_or;
use crate::bindings::core::dates::tenor::{PyTenor, extract_tenor};
use crate::bindings::core::market_data::context::PyMarketContext;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::bindings::extract::label;
use crate::bindings::json_bridge::{extract_typed_or_serde, py_to_serde};
use crate::errors::{core_to_py, type_error, value_error};

/// Wire-compatible JSON representation for `BondYieldRisk`.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct BondYieldRiskJson {
    yield_rate: f64,
    price: f64,
    duration_mac: f64,
    duration_mod: f64,
    convexity: f64,
    yield_dv01: f64,
}

impl From<BondYieldRisk> for BondYieldRiskJson {
    fn from(v: BondYieldRisk) -> Self {
        Self {
            yield_rate: v.yield_rate,
            price: v.price,
            duration_mac: v.duration_mac,
            duration_mod: v.duration_mod,
            convexity: v.convexity,
            yield_dv01: v.yield_dv01,
        }
    }
}

impl From<BondYieldRiskJson> for BondYieldRisk {
    fn from(v: BondYieldRiskJson) -> Self {
        Self {
            yield_rate: v.yield_rate,
            price: v.price,
            duration_mac: v.duration_mac,
            duration_mod: v.duration_mod,
            convexity: v.convexity,
            yield_dv01: v.yield_dv01,
        }
    }
}

fn extract_money_value(py: Python<'_>, value: &Bound<'_, PyAny>) -> PyResult<Money> {
    if let Ok(money) = value.extract::<PyRef<'_, PyMoney>>() {
        return Ok(money.inner);
    }
    py_to_serde(py, value, "Money")
}

fn extract_dated_money_flows(
    py: Python<'_>,
    flows: &Bound<'_, PyAny>,
) -> PyResult<Vec<(Date, Money)>> {
    let seq = flows
        .cast::<PySequence>()
        .map_err(|_| type_error("flows must be a sequence of (date, Money) pairs"))?;
    let len = seq.len()?;
    let mut out = Vec::with_capacity(len);
    for idx in 0..len {
        let item = seq.get_item(idx)?;
        let pair = item
            .cast::<PySequence>()
            .map_err(|_| type_error("each flow entry must be a 2-element (date, Money) pair"))?;
        if pair.len()? != 2 {
            return Err(value_error(
                "each flow entry must be a 2-element (date, Money) pair",
            ));
        }
        let date = py_to_date(&pair.get_item(0)?)?;
        let amount = extract_money_value(py, &pair.get_item(1)?)?;
        out.push((date, amount));
    }
    Ok(out)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "AswSwapLegSpec")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "AswSwapLegSpec",
    frozen
)]
#[derive(Clone)]
pub struct PyAswSwapLegSpec {
    /// Inner canonical Rust swap leg spec.
    pub(crate) inner: AswSwapLegSpec,
}

#[pymethods]
impl PyAswSwapLegSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "AswSwapLegSpec.__init__")]
    #[new]
    #[pyo3(signature = (**kwargs))]
    #[pyo3(
        text_signature = "(*, swap_discount_curve_id=None, float_forward_curve_id=None, float_index_id=None, float_spread_bp=0.0, float_frequency=None, float_day_count=None, float_stub=None, float_calendar_id=None, float_business_day_convention=None, seasoned_start=None)"
    )]
    fn new(kwargs: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let mut inner = AswSwapLegSpec::default();
        if let Some(dict) = kwargs {
            for (k, v) in dict.iter() {
                let key: String = k.extract()?;
                match key.as_str() {
                    "swap_discount_curve_id" => {
                        inner.swap_discount_curve_id = if v.is_none() {
                            None
                        } else {
                            Some(v.extract::<String>()?.into())
                        };
                    }
                    "float_forward_curve_id" => {
                        inner.float_forward_curve_id = if v.is_none() {
                            None
                        } else {
                            Some(v.extract::<String>()?.into())
                        };
                    }
                    "float_index_id" => {
                        inner.float_index_id = if v.is_none() {
                            None
                        } else {
                            Some(v.extract::<String>()?.into())
                        };
                    }
                    "float_spread_bp" => {
                        inner.float_spread_bp = v.extract::<f64>()?;
                    }
                    "float_frequency" => {
                        inner.float_frequency = if v.is_none() {
                            None
                        } else if let Ok(tenor) = extract_tenor(&v) {
                            Some(tenor)
                        } else {
                            Some(py_to_serde(v.py(), &v, "float_frequency")?)
                        };
                    }
                    "float_day_count" => {
                        inner.float_day_count = if v.is_none() {
                            None
                        } else {
                            Some(extract_day_count(&v)?)
                        };
                    }
                    "float_stub" => {
                        inner.float_stub = if v.is_none() {
                            None
                        } else {
                            Some(extract_stub_kind_or(
                                &v,
                                finstack_quant_core::dates::StubKind::ShortBack,
                            )?)
                        };
                    }
                    "float_calendar_id" => {
                        inner.float_calendar_id = if v.is_none() {
                            None
                        } else {
                            Some(v.extract::<String>()?.into())
                        };
                    }
                    "float_business_day_convention" => {
                        inner.float_business_day_convention = if v.is_none() {
                            None
                        } else {
                            Some(extract_business_day_convention(&v)?)
                        };
                    }
                    "seasoned_start" => {
                        inner.seasoned_start = if v.is_none() {
                            None
                        } else {
                            Some(py_to_date(&v)?)
                        };
                    }
                    unknown => {
                        return Err(type_error(format!(
                            "AswSwapLegSpec() got an unexpected keyword argument '{unknown}'"
                        )));
                    }
                }
            }
        }
        Ok(Self { inner })
    }
}

crate::bindings::macros::wire_methods!(
    PyAswSwapLegSpec,
    AswSwapLegSpec,
    "AswSwapLegSpec",
    module = "finstack_quant.valuations.instruments._bond_analytics"
);

crate::bindings::macros::serde_repr!(PyAswSwapLegSpec, "AswSwapLegSpec");

crate::bindings::macros::py_getters!(PyAswSwapLegSpec("AswSwapLegSpec", module = "finstack_quant.valuations.instruments._bond_analytics") |s| {
    swap_discount_curve_id -> Option<String> = s.inner.swap_discount_curve_id.as_ref().map(ToString::to_string);

    float_forward_curve_id -> Option<String> = s.inner.float_forward_curve_id.as_ref().map(ToString::to_string);

    float_index_id -> Option<String> = s.inner.float_index_id.as_ref().map(ToString::to_string);

    float_spread_bp -> f64 = s.inner.float_spread_bp;

    float_frequency -> Option<PyTenor> = s.inner.float_frequency.map(PyTenor::from_inner);

    float_day_count -> Option<PyDayCount> = s.inner.float_day_count.map(PyDayCount::from_inner);

    float_stub -> PyResult<Option<String>> = s.inner.float_stub.as_ref().map(label).transpose();

    float_calendar_id -> Option<String> = s.inner.float_calendar_id.as_ref().map(ToString::to_string);

    float_business_day_convention -> PyResult<Option<String>> =
        s.inner.float_business_day_convention.as_ref().map(label).transpose();
});

crate::bindings::macros::py_py_getters!(PyAswSwapLegSpec("AswSwapLegSpec", module = "finstack_quant.valuations.instruments._bond_analytics") |s, py, 'py| {
    seasoned_start -> PyResult<Option<Bound<'py, PyAny>>> =
        s.inner.seasoned_start.map(|d| date_to_py(py, d)).transpose();
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "BondYieldRisk")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "BondYieldRisk",
    frozen
)]
#[derive(Clone)]
pub struct PyBondYieldRisk {
    /// Inner canonical Rust yield risk bundle.
    pub(crate) inner: BondYieldRisk,
}

#[pymethods]
impl PyBondYieldRisk {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "BondYieldRisk.from_json")]
    #[staticmethod]
    #[pyo3(text_signature = "(json)")]
    fn from_json(json: &str) -> PyResult<Self> {
        let dto: BondYieldRiskJson = serde_json::from_str(json)
            .map_err(|e| value_error(format!("invalid BondYieldRisk JSON: {e}")))?;
        Ok(Self { inner: dto.into() })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "BondYieldRisk.to_json")]
    fn to_json(&self) -> PyResult<String> {
        let dto: BondYieldRiskJson = self.inner.into();
        serde_json::to_string(&dto)
            .map_err(|e| value_error(format!("failed to serialize BondYieldRisk: {e}")))
    }

    fn __repr__(&self) -> String {
        format!(
            "BondYieldRisk(yield_rate={}, price={}, duration_mac={}, duration_mod={}, convexity={}, yield_dv01={})",
            self.inner.yield_rate,
            self.inner.price,
            self.inner.duration_mac,
            self.inner.duration_mod,
            self.inner.convexity,
            self.inner.yield_dv01,
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "BondYieldRisk.__reduce__")]
    fn __reduce__<'py>(slf: &Bound<'py, Self>) -> PyResult<(Bound<'py, PyAny>, (String,))> {
        let cls = slf.get_type();
        let from_json = cls.getattr("from_json")?;
        let payload = slf.borrow().to_json()?;
        Ok((from_json, (payload,)))
    }
}

crate::bindings::macros::py_getters!(PyBondYieldRisk("BondYieldRisk", module = "finstack_quant.valuations.instruments._bond_analytics") |s| {
    yield_rate -> f64 = s.inner.yield_rate;

    price -> f64 = s.inner.price;

    duration_mac -> f64 = s.inner.duration_mac;

    duration_mod -> f64 = s.inner.duration_mod;

    convexity -> f64 = s.inner.convexity;

    yield_dv01 -> f64 = s.inner.yield_dv01;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "asw_par_with_spec")]
#[pyfunction]
#[pyo3(text_signature = "(bond, market, as_of, dirty_price_currency, spec)")]
fn asw_par_with_spec(
    bond: PyRef<'_, PyBond>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    dirty_price_currency: f64,
    spec: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    let py = market.py();
    let as_of = py_to_date(as_of)?;
    let spec: AswSwapLegSpec =
        extract_typed_or_serde(spec, "AswSwapLegSpec", |s: &PyAswSwapLegSpec| {
            s.inner.clone()
        })?;
    let bond = &bond.inner;
    let market = &market.inner;
    py.detach(|| bond::asw_par_with_spec(bond, market, as_of, dirty_price_currency, &spec))
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "asw_market_with_spec")]
#[pyfunction]
#[pyo3(text_signature = "(bond, market, as_of, dirty_price_currency, spec)")]
fn asw_market_with_spec(
    bond: PyRef<'_, PyBond>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    dirty_price_currency: f64,
    spec: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    let py = market.py();
    let as_of = py_to_date(as_of)?;
    let spec: AswSwapLegSpec =
        extract_typed_or_serde(spec, "AswSwapLegSpec", |s: &PyAswSwapLegSpec| {
            s.inner.clone()
        })?;
    let bond = &bond.inner;
    let market = &market.inner;
    py.detach(|| bond::asw_market_with_spec(bond, market, as_of, dirty_price_currency, &spec))
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "asw_par_at_price_with_forward")]
#[pyfunction]
#[pyo3(
    text_signature = "(bond, market, as_of, forward_curve_id, float_spread_bp, dirty_price_currency)"
)]
fn asw_par_at_price_with_forward(
    bond: PyRef<'_, PyBond>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    forward_curve_id: &str,
    float_spread_bp: f64,
    dirty_price_currency: f64,
) -> PyResult<f64> {
    let py = market.py();
    let as_of = py_to_date(as_of)?;
    let bond = &bond.inner;
    let market = &market.inner;
    py.detach(|| {
        bond::asw_par_at_price_with_forward(
            bond,
            market,
            as_of,
            forward_curve_id,
            float_spread_bp,
            dirty_price_currency,
        )
    })
    .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "asw_par_with_forward")]
#[pyfunction]
#[pyo3(signature = (bond, market, as_of, forward_curve_id, float_spread_bp, dirty_price_currency, fixed_leg_day_count=None))]
#[pyo3(
    text_signature = "(bond, market, as_of, forward_curve_id, float_spread_bp, dirty_price_currency, fixed_leg_day_count=None)"
)]
fn asw_par_with_forward(
    bond: PyRef<'_, PyBond>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    forward_curve_id: &str,
    float_spread_bp: f64,
    dirty_price_currency: f64,
    fixed_leg_day_count: Option<&Bound<'_, PyAny>>,
) -> PyResult<f64> {
    let py = market.py();
    let as_of = py_to_date(as_of)?;
    let fixed_leg_day_count = fixed_leg_day_count
        .filter(|v| !v.is_none())
        .map(extract_day_count)
        .transpose()?;
    let bond = &bond.inner;
    let market = &market.inner;
    py.detach(|| {
        bond::asw_par_with_forward(
            bond,
            market,
            as_of,
            forward_curve_id,
            float_spread_bp,
            dirty_price_currency,
            fixed_leg_day_count,
        )
    })
    .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "bond_yield_risk")]
#[pyfunction]
#[pyo3(text_signature = "(bond, market, as_of, compounding)")]
fn bond_yield_risk(
    bond: PyRef<'_, PyBond>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    compounding: &Bound<'_, PyAny>,
) -> PyResult<PyBondYieldRisk> {
    let py = market.py();
    let as_of = py_to_date(as_of)?;
    let compounding: YieldCompounding = py_to_serde(py, compounding, "YieldCompounding")?;
    let bond = &bond.inner;
    let market = &market.inner;
    let inner = py
        .detach(|| bond::bond_yield_risk(bond, market, as_of, compounding))
        .map_err(core_to_py)?;
    Ok(PyBondYieldRisk { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "horizon_constant_yield_value")]
#[pyfunction]
#[pyo3(text_signature = "(bond, market, rolled_date, ytm, compounding)")]
fn horizon_constant_yield_value(
    bond: PyRef<'_, PyBond>,
    market: PyRef<'_, PyMarketContext>,
    rolled_date: &Bound<'_, PyAny>,
    ytm: f64,
    compounding: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    let py = market.py();
    let rolled_date = py_to_date(rolled_date)?;
    let compounding: YieldCompounding = py_to_serde(py, compounding, "YieldCompounding")?;
    let bond = &bond.inner;
    let market = &market.inner;
    py.detach(|| bond::horizon_constant_yield_value(bond, market, rolled_date, ytm, compounding))
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "moic_with_issue_basis")]
#[pyfunction]
#[pyo3(signature = (bond, market, as_of, issue_price, settled_history=None))]
#[pyo3(text_signature = "(bond, market, as_of, issue_price, settled_history=None)")]
fn moic_with_issue_basis(
    bond: PyRef<'_, PyBond>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    issue_price: &Bound<'_, PyAny>,
    settled_history: Option<&Bound<'_, PyAny>>,
) -> PyResult<f64> {
    let py = market.py();
    let as_of = py_to_date(as_of)?;
    let issue_price: IssuePrice = py_to_serde(py, issue_price, "IssuePrice")?;
    let settled = settled_history
        .filter(|v| !v.is_none())
        .map(|v| extract_dated_money_flows(py, v))
        .transpose()?;
    let bond = &bond.inner;
    let market = &market.inner;
    py.detach(|| bond::moic_with_issue_basis(bond, market, as_of, issue_price, settled.as_deref()))
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "moic_to_worst_with_issue_basis")]
#[pyfunction]
#[pyo3(signature = (bond, market, as_of, issue_price, settled_history=None))]
#[pyo3(text_signature = "(bond, market, as_of, issue_price, settled_history=None)")]
fn moic_to_worst_with_issue_basis(
    bond: PyRef<'_, PyBond>,
    market: PyRef<'_, PyMarketContext>,
    as_of: &Bound<'_, PyAny>,
    issue_price: &Bound<'_, PyAny>,
    settled_history: Option<&Bound<'_, PyAny>>,
) -> PyResult<f64> {
    let py = market.py();
    let as_of = py_to_date(as_of)?;
    let issue_price: IssuePrice = py_to_serde(py, issue_price, "IssuePrice")?;
    let settled = settled_history
        .filter(|v| !v.is_none())
        .map(|v| extract_dated_money_flows(py, v))
        .transpose()?;
    let bond = &bond.inner;
    let market = &market.inner;
    py.detach(|| {
        bond::moic_to_worst_with_issue_basis(bond, market, as_of, issue_price, settled.as_deref())
    })
    .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "price_from_moosmuller_ytm")]
#[pyfunction]
#[pyo3(text_signature = "(bond, flows, as_of, ytm)")]
fn price_from_moosmuller_ytm(
    bond: PyRef<'_, PyBond>,
    flows: &Bound<'_, PyAny>,
    as_of: &Bound<'_, PyAny>,
    ytm: f64,
) -> PyResult<f64> {
    let py = bond.py();
    let flows = extract_dated_money_flows(py, flows)?;
    let as_of = py_to_date(as_of)?;
    let bond = &bond.inner;
    py.detach(|| bond::price_from_moosmuller_ytm(bond, &flows, as_of, ytm))
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "price_from_i_spread_on_path")]
#[pyfunction]
#[pyo3(text_signature = "(bond, market, quote_date, path_flows, horizon, i_spread)")]
fn price_from_i_spread_on_path(
    bond: PyRef<'_, PyBond>,
    market: PyRef<'_, PyMarketContext>,
    quote_date: &Bound<'_, PyAny>,
    path_flows: &Bound<'_, PyAny>,
    horizon: &Bound<'_, PyAny>,
    i_spread: f64,
) -> PyResult<f64> {
    let py = market.py();
    let quote_date = py_to_date(quote_date)?;
    let path_flows = extract_dated_money_flows(py, path_flows)?;
    let horizon = py_to_date(horizon)?;
    let bond = &bond.inner;
    let market = &market.inner;
    py.detach(|| {
        bond::price_from_i_spread_on_path(bond, market, quote_date, &path_flows, horizon, i_spread)
    })
    .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._bond_analytics", "resolve_settlement_date_strict")]
#[pyfunction]
#[pyo3(
    text_signature = "(settlement_days, calendar_id, business_day_convention, issue_date, as_of)"
)]
fn resolve_settlement_date_strict<'py>(
    py: Python<'py>,
    settlement_days: u32,
    calendar_id: &str,
    business_day_convention: &Bound<'_, PyAny>,
    issue_date: &Bound<'_, PyAny>,
    as_of: &Bound<'_, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let business_day_convention = extract_business_day_convention(business_day_convention)?;
    let issue_date = py_to_date(issue_date)?;
    let as_of = py_to_date(as_of)?;
    let settled = bond::resolve_settlement_date_strict(
        settlement_days,
        calendar_id,
        business_day_convention,
        issue_date,
        as_of,
    )
    .map_err(core_to_py)?;
    date_to_py(py, settled)
}

pub(crate) const EXPORTS: &[&str] = &[
    "AswSwapLegSpec",
    "BondYieldRisk",
    "asw_market_with_spec",
    "asw_par_at_price_with_forward",
    "asw_par_with_forward",
    "asw_par_with_spec",
    "bond_yield_risk",
    "horizon_constant_yield_value",
    "moic_to_worst_with_issue_basis",
    "moic_with_issue_basis",
    "price_from_i_spread_on_path",
    "price_from_moosmuller_ytm",
    "resolve_settlement_date_strict",
];

/// Register promoted bond analytics on the instruments submodule.
pub(crate) fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyAswSwapLegSpec>()?;
    m.add_class::<PyBondYieldRisk>()?;
    m.add_function(pyo3::wrap_pyfunction!(asw_par_with_spec, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(asw_market_with_spec, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(asw_par_at_price_with_forward, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(asw_par_with_forward, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(bond_yield_risk, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(horizon_constant_yield_value, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(moic_with_issue_basis, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(moic_to_worst_with_issue_basis, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(price_from_moosmuller_ytm, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(price_from_i_spread_on_path, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(resolve_settlement_date_strict, m)?)?;
    Ok(())
}
