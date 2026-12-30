//! CDS tranche Python wrappers: `CdsTranche`, its fluent builder and the
//! `CdsTrancheParams` descriptor used by `CdsTranche.standard`.

use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_getters, py_typed_instrument};
use crate::bindings::core::dates::calendar::extract_business_day_convention;
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::dates::schedule::extract_stub_kind_or;
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use crate::bindings::json_bridge::{py_to_serde, serde_to_py};
use crate::bindings::repr_support::date_repr;
use crate::bindings::repr_support::float_repr;
use crate::bindings::repr_support::money_repr;
use finstack_quant_core::dates::StubKind;
use pyo3::prelude::*;

use crate::bindings::core::dates::daycount::PyDayCount;
use crate::bindings::core::dates::schedule::PyStubKind;
use crate::bindings::core::dates::tenor::PyTenor;
use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::{date_to_py, py_to_date};
use crate::errors::core_to_py;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::PayReceive;
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::{
    self, CdsTrancheParams, PoolLossDistribution, PoolLossParams,
};

use super::super::super::convert::{attributes_from_py, dated_money_from_py};
use crate::bindings::extract::extract_basis_points;

use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTrancheBuilder;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "CdsTrancheParams",
    frozen
)]
#[derive(Clone)]
pub struct PyCdsTrancheParams {
    /// Inner canonical Rust tranche parameters.
    pub(crate) inner: CdsTrancheParams,
}

crate::bindings::macros::wire_methods!(
    PyCdsTrancheParams,
    CdsTrancheParams,
    "CdsTrancheParams",
    module = "finstack_quant.valuations.instruments._credit.cds_tranche"
);

#[pymethods]
impl PyCdsTrancheParams {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams.__init__")]
    #[new]
    #[pyo3(
        signature = (**fields),
        text_signature = "(*, index_name, series, attach_pct, detach_pct, notional, maturity, coupon_bp, index_version, credit_events, copula)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: CdsTrancheParams =
            crate::bindings::json_bridge::fields_from_py(py, fields, "CdsTrancheParams")?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams.gaussian_equity_tranche")]
    #[staticmethod]
    #[pyo3(text_signature = "(index_name, series, notional, maturity, coupon_bp)")]
    fn gaussian_equity_tranche(
        index_name: &str,
        series: u16,
        notional: &PyMoney,
        maturity: &Bound<'_, PyAny>,
        coupon_bp: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        CdsTrancheParams::gaussian_equity_tranche(
            index_name,
            series,
            notional.inner,
            py_to_date(maturity)?,
            extract_basis_points(coupon_bp, "coupon_bp")?,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams.gaussian_mezzanine_tranche")]
    #[staticmethod]
    #[pyo3(text_signature = "(index_name, series, notional, maturity, coupon_bp)")]
    fn gaussian_mezzanine_tranche(
        index_name: &str,
        series: u16,
        notional: &PyMoney,
        maturity: &Bound<'_, PyAny>,
        coupon_bp: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        CdsTrancheParams::gaussian_mezzanine_tranche(
            index_name,
            series,
            notional.inner,
            py_to_date(maturity)?,
            extract_basis_points(coupon_bp, "coupon_bp")?,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams.maturity")]
    #[getter]
    fn maturity<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.maturity)
    }

    fn __repr__(&self) -> String {
        format!(
            "CdsTrancheParams(index_name={:?}, series={}, attach_pct={}, detach_pct={}, notional={}, maturity={}, coupon_bp={}, index_version={}, credit_events={:?}, copula={:?})",
            self.inner.index_name,
            self.inner.series,
            float_repr(self.inner.attach_pct),
            float_repr(self.inner.detach_pct),
            money_repr(self.inner.notional),
            date_repr(self.inner.maturity),
            float_repr(self.inner.coupon_bp),
            self.inner.index_version,
            self.inner.credit_events,
            self.inner.copula,
        )
    }
}

crate::bindings::macros::py_getters!(PyCdsTrancheParams("CdsTrancheParams", module = "finstack_quant.valuations.instruments._credit.cds_tranche") |s| {
    index_name -> String = s.inner.index_name.clone();

    series -> u16 = s.inner.series;

    attach_pct -> f64 = s.inner.attach_pct;

    detach_pct -> f64 = s.inner.detach_pct;

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    coupon_bp -> f64 = s.inner.coupon_bp;

    index_version -> u16 = s.inner.index_version;
});

py_typed_instrument!(
    PyCdsTranche("CdsTranche"), finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranche,
    PyCdsTrancheBuilder("CdsTrancheBuilder"), CdsTrancheBuilder,
    module = "finstack_quant.valuations.instruments._credit.cds_tranche", seed = finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranche::builder(),
    instrument_expiry,
    example,
);

#[pymethods]
impl PyCdsTranche {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTranche.standard")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, params, discount_curve_id, credit_index_id, side)")]
    fn standard(
        id: &str,
        params: PyRef<'_, PyCdsTrancheParams>,
        discount_curve_id: &str,
        credit_index_id: &str,
        side: &str,
    ) -> PyResult<Self> {
        let side: PayReceive = parse_label(side, "side")?;
        let inner = finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranche::standard(
            InstrumentId::new(id.to_string()),
            &params.inner,
            CurveId::new(discount_curve_id.to_string()),
            CurveId::new(credit_index_id.to_string()),
            side,
        )
        .map_err(core_to_py)?;
        Ok(Self { inner })
    }
}

py_getters!(PyCdsTranche("CdsTranche", module = "finstack_quant.valuations.instruments._credit.cds_tranche") |s| {
    index_name -> String = s.inner.index_name.clone();

    series -> u16 = s.inner.series;

    attach_pct -> f64 = s.inner.attach_pct;

    detach_pct -> f64 = s.inner.detach_pct;

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    coupon_bp -> f64 = s.inner.coupon_bp;

    frequency -> PyTenor = PyTenor::from_inner(s.inner.frequency);

    day_count -> PyDayCount = PyDayCount::from_inner(s.inner.day_count);

    business_day_convention -> PyResult<String> =
        label(&s.inner.business_day_convention);

    calendar_id -> Option<String> = s.inner.calendar_id.as_ref().map(ToString::to_string);

    discount_curve_id -> String = s.inner.discount_curve_id.to_string();

    credit_index_id -> String = s.inner.credit_index_id.to_string();

    side -> PyResult<String> = label(&s.inner.side);

    index_version -> u16 = s.inner.index_version;

    date_regime -> String = s.inner.date_regime.to_string();

    stub -> PyStubKind = PyStubKind::from_inner(s.inner.stub);
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "expected_pool_loss")]
#[pyfunction]
fn expected_pool_loss(py: Python<'_>, params: &Bound<'_, PyAny>, cap: f64) -> PyResult<f64> {
    let params: PoolLossParams = py_to_serde(py, params, "PoolLossParams")?;
    py.detach(|| cds_tranche::expected_pool_loss(&params, cap))
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "PoolLossDistribution")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "PoolLossDistribution",
    frozen
)]
pub struct PyPoolLossDistribution {
    inner: PoolLossDistribution,
}

crate::bindings::macros::wire_methods!(
    PyPoolLossDistribution,
    PoolLossDistribution,
    "PoolLossDistribution",
    module = "finstack_quant.valuations.instruments._credit.cds_tranche"
);

py_getters!(PyPoolLossDistribution("PoolLossDistribution", module = "finstack_quant.valuations.instruments._credit.cds_tranche") |s| {
    losses -> Vec<f64> = s.inner.losses.clone();
    probabilities -> Vec<f64> = s.inner.probabilities.clone();
});

#[pymethods]
impl PyPoolLossDistribution {
    fn __repr__(&self) -> String {
        format!("PoolLossDistribution(levels={})", self.inner.losses.len())
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "pool_loss_distribution")]
#[pyfunction]
fn pool_loss_distribution(
    py: Python<'_>,
    params: &Bound<'_, PyAny>,
) -> PyResult<PyPoolLossDistribution> {
    let params: PoolLossParams = py_to_serde(py, params, "PoolLossParams")?;
    py.detach(|| cds_tranche::pool_loss_distribution(&params))
        .map(|inner| PyPoolLossDistribution { inner })
        .map_err(core_to_py)
}

/// Register the tranche helper classes and the pool-loss functions on the instruments submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyCdsTrancheParams>()?;
    m.add_class::<PyPoolLossDistribution>()?;
    m.add_function(wrap_pyfunction!(expected_pool_loss, m)?)?;
    m.add_function(wrap_pyfunction!(pool_loss_distribution, m)?)?;
    Ok(())
}

py_builder_setters!(PyCdsTrancheBuilder("CdsTrancheBuilder", module = "finstack_quant.valuations.instruments._credit.cds_tranche") |slf| {
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    index_name(value: &str) => |b| b.index_name(value.to_string());
    series(value: u16) => |b| b.series(value);
    attach_pct(value: f64) => |b| b.attach_pct(value);
    detach_pct(value: f64) => |b| b.detach_pct(value);
    notional(value: &PyMoney) => |b| b.notional(value.inner);
    maturity(value: &Bound<'_, PyAny>) {
        let maturity = py_to_date(value)?;
    } => |b| b.maturity(maturity);
    coupon_bp(value: &Bound<'_, PyAny>) {
        let bp = extract_basis_points(value, "coupon_bp")?;
    } => |b| b.coupon_bp(bp);
    frequency(value: &Bound<'_, PyAny>) {
        let tenor = crate::bindings::core::dates::tenor::extract_tenor(value)?;
    } => |b| b.frequency(tenor);
    day_count(value: &Bound<'_, PyAny>) {
        let day_count = extract_day_count(value)?;
    } => |b| b.day_count(day_count);
    business_day_convention(value: &Bound<'_, PyAny>) {
        let convention = extract_business_day_convention(value)?;
    } => |b| b.business_day_convention(convention);
    calendar_id(value: &str) => |b| b.calendar_id(value.into());
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value.to_string()));
    credit_index_id(value: &str) => |b| b.credit_index_id(CurveId::new(value.to_string()));
    side(value: &str) {
        let side: PayReceive = parse_label(value, "side")?;
    } => |b| b.side(side);
    start_date(value: &Bound<'_, PyAny>) {
        let start_date = py_to_date(value)?;
    } => |b| b.start_date(start_date);
    index_version(value: u16) => |b| b.index_version(value);
    credit_events(value: &Bound<'_, PyAny>) {
        let events = py_to_serde(value.py(), value, "credit_events")?;
    } => |b| b.credit_events(events);
    copula(value: &Bound<'_, PyAny>) {
        let copula = py_to_serde(value.py(), value, "copula")?;
    } => |b| b.copula(copula);
    date_regime(value: &str) {
        let regime: finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime =
            value.parse().map_err(crate::errors::core_to_py)?;
    } => |b| b.date_regime(regime);
    stub(value: &Bound<'_, PyAny>) {
        let stub = extract_stub_kind_or(value, StubKind::ShortFront)?;
    } => |b| b.stub(stub);
    upfront(value: &Bound<'_, PyAny>) {
        let (date, money) = dated_money_from_py(value, "upfront")?;
    } => |b| b.upfront((date, money));
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyCdsTrancheParams("CdsTrancheParams", module = "finstack_quant.valuations.instruments._credit.cds_tranche") |s, py, 'py| {
    credit_events -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.credit_events);
    copula -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.copula);
});

py_py_getters!(PyCdsTranche("CdsTranche", module = "finstack_quant.valuations.instruments._credit.cds_tranche") |s, py, 'py| {
    credit_events -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.credit_events);
    copula -> PyResult<Bound<'py, PyAny>> = serde_to_py(py, &s.inner.copula);
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    start_date -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::date_utils::opt_date_to_py(py, s.inner.start_date);
    upfront -> PyResult<Option<(Bound<'py, PyAny>, PyMoney)>> = {
        s.inner
            .upfront
            .map(|(date, money)| Ok((date_to_py(py, date)?, PyMoney::from_inner(money))))
            .transpose()
    };
});
