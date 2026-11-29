//! CDS tranche Python wrappers: `CdsTranche`, its fluent builder and the
//! `CdsTrancheParams` descriptor used by `CdsTranche.standard`.

use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::core::dates::calendar::extract_business_day_convention;
use crate::bindings::core::dates::daycount::extract_day_count;
use crate::bindings::core::dates::schedule::extract_stub_kind_or;
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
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
use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTrancheParams;

use super::super::super::convert::{attributes_from_py, dated_money_from_py, money_from_py};
use crate::bindings::extract::extract_basis_points;

use finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTrancheBuilder;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "CdsTrancheParams",
    frozen,
    skip_from_py_object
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
        text_signature = "(*, index_name, series, attach_pct, detach_pct, notional, maturity, coupon_bp, realized_loss=0.0)"
    )]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<Self> {
        let inner: CdsTrancheParams =
            crate::bindings::module_utils::fields_from_py(py, fields, "CdsTrancheParams")?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams.equity_tranche")]
    #[staticmethod]
    #[pyo3(text_signature = "(index_name, series, notional, maturity, coupon_bp)")]
    fn equity_tranche(
        index_name: &str,
        series: u16,
        notional: &Bound<'_, PyAny>,
        maturity: &Bound<'_, PyAny>,
        coupon_bp: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        CdsTrancheParams::equity_tranche(
            index_name,
            series,
            money_from_py(notional, "notional")?,
            py_to_date(maturity)?,
            extract_basis_points(coupon_bp, "coupon_bp")?,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams.mezzanine_tranche")]
    #[staticmethod]
    #[pyo3(text_signature = "(index_name, series, notional, maturity, coupon_bp)")]
    fn mezzanine_tranche(
        index_name: &str,
        series: u16,
        notional: &Bound<'_, PyAny>,
        maturity: &Bound<'_, PyAny>,
        coupon_bp: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        CdsTrancheParams::mezzanine_tranche(
            index_name,
            series,
            money_from_py(notional, "notional")?,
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
            "CdsTrancheParams(index_name={:?}, series={}, attach_pct={}, detach_pct={}, notional={}, maturity={}, coupon_bp={}, realized_loss={})",
            self.inner.index_name,
            self.inner.series,
            float_repr(self.inner.attach_pct),
            float_repr(self.inner.detach_pct),
            money_repr(self.inner.notional),
            date_repr(self.inner.maturity),
            float_repr(self.inner.coupon_bp),
            float_repr(self.inner.realized_loss),
        )
    }
}

crate::bindings::macros::py_getters!(PyCdsTrancheParams |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams.index_name")]
    index_name -> String = s.inner.index_name.clone();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams.series")]
    series -> u16 = s.inner.series;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams.attach_pct")]
    attach_pct -> f64 = s.inner.attach_pct;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams.detach_pct")]
    detach_pct -> f64 = s.inner.detach_pct;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams.notional")]
    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams.coupon_bp")]
    coupon_bp -> f64 = s.inner.coupon_bp;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTrancheParams.realized_loss")]
    realized_loss -> f64 = s.inner.realized_loss;
});

py_typed_instrument!(
    PyCdsTranche("CdsTranche"), finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranche,
    PyCdsTrancheBuilder("CdsTrancheBuilder"), CdsTrancheBuilder,
    CdsTranche, module = "finstack_quant.valuations.instruments._credit.cds_tranche", seed = finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranche::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyCdsTranche {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_tranche", "CdsTranche.example")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example() -> PyResult<Self> {
        Ok(Self {
            inner: finstack_quant_valuations::instruments::credit_derivatives::cds_tranche::CdsTranche::example()
                .map_err(core_to_py)?,
        })
    }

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

py_instrument_getters!(PyCdsTranche("CdsTranche", module = "finstack_quant.valuations.instruments._credit.cds_tranche") |s| {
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

    realized_loss -> f64 = s.inner.realized_loss;

    date_regime -> String = s.inner.date_regime.to_string();

    stub -> PyStubKind = PyStubKind::from_inner(s.inner.stub);
});

/// Register the tranche helper classes on the instruments submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyCdsTrancheParams>()?;
    Ok(())
}

py_builder_setters!(PyCdsTrancheBuilder("CdsTrancheBuilder", module = "finstack_quant.valuations.instruments._credit.cds_tranche") |slf| {
    #[pyo3(text_signature = "($self, value)")]
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    index_name(value: &str) => |b| b.index_name(value.to_string());
    #[pyo3(text_signature = "($self, value)")]
    series(value: u16) => |b| b.series(value);
    #[pyo3(text_signature = "($self, value)")]
    attach_pct(value: f64) => |b| b.attach_pct(value);
    #[pyo3(text_signature = "($self, value)")]
    detach_pct(value: f64) => |b| b.detach_pct(value);
    #[pyo3(text_signature = "($self, value)")]
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    #[pyo3(text_signature = "($self, value)")]
    maturity(value: &Bound<'_, PyAny>) {
        let maturity = py_to_date(value)?;
    } => |b| b.maturity(maturity);
    #[pyo3(text_signature = "($self, value)")]
    coupon_bp(value: &Bound<'_, PyAny>) {
        let bp = extract_basis_points(value, "coupon_bp")?;
    } => |b| b.coupon_bp(bp);
    #[pyo3(text_signature = "($self, value)")]
    frequency(value: &Bound<'_, PyAny>) {
        let tenor = crate::bindings::core::dates::tenor::extract_tenor(value)?;
    } => |b| b.frequency(tenor);
    #[pyo3(text_signature = "($self, value)")]
    day_count(value: &Bound<'_, PyAny>) {
        let day_count = extract_day_count(value)?;
    } => |b| b.day_count(day_count);
    #[pyo3(text_signature = "($self, value)")]
    business_day_convention(value: &Bound<'_, PyAny>) {
        let convention = extract_business_day_convention(value)?;
    } => |b| b.business_day_convention(convention);
    #[pyo3(text_signature = "($self, value)")]
    calendar_id(value: &str) => |b| b.calendar_id(value.into());
    #[pyo3(text_signature = "($self, value)")]
    discount_curve_id(value: &str) => |b| b.discount_curve_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    credit_index_id(value: &str) => |b| b.credit_index_id(CurveId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    side(value: &str) {
        let side: PayReceive = parse_label(value, "side")?;
    } => |b| b.side(side);
    #[pyo3(text_signature = "($self, value)")]
    start_date(value: &Bound<'_, PyAny>) {
        let start_date = py_to_date(value)?;
    } => |b| b.start_date(start_date);
    #[pyo3(text_signature = "($self, value)")]
    realized_loss(value: f64) => |b| b.realized_loss(value);
    #[pyo3(text_signature = "($self, value)")]
    date_regime(value: &str) {
        let regime: finstack_quant_valuations::instruments::credit_derivatives::CdsDateRegime =
            value.parse().map_err(crate::errors::core_to_py)?;
    } => |b| b.date_regime(regime);
    #[pyo3(text_signature = "($self, value)")]
    stub(value: &Bound<'_, PyAny>) {
        let stub = extract_stub_kind_or(value, StubKind::ShortFront)?;
    } => |b| b.stub(stub);
    #[pyo3(text_signature = "($self, value)")]
    upfront(value: &Bound<'_, PyAny>) {
        let (date, money) = dated_money_from_py(value, "upfront")?;
    } => |b| b.upfront((date, money));
    #[pyo3(text_signature = "($self, value)")]
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyCdsTranche("CdsTranche", module = "finstack_quant.valuations.instruments._credit.cds_tranche") |s, py, 'py| {
    maturity -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.maturity);
    start_date -> PyResult<Option<Bound<'py, PyAny>>> = s.inner.start_date.map(|d| date_to_py(py, d)).transpose();
    upfront -> PyResult<Option<(Bound<'py, PyAny>, PyMoney)>> = {
        s.inner
            .upfront
            .map(|(date, money)| Ok((date_to_py(py, date)?, PyMoney::from_inner(money))))
            .transpose()
    };
});
