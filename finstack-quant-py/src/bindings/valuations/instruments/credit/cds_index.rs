//! CDS index Python wrappers: `CdsIndex`, its fluent builder, the
//! `CdsIndexParams` preset descriptor and the `CdsIndexConstituent` row.

use super::super::macros::py_py_getters;
use super::super::macros::{py_builder_setters, py_instrument_getters, py_typed_instrument};
use crate::bindings::extract::label;
use crate::bindings::extract::parse_label;
use crate::bindings::repr_support::float_repr;
use crate::bindings::repr_support::opt_repr;
use crate::bindings::repr_support::py_bool;
use pyo3::prelude::*;

use crate::bindings::core::money::PyMoney;
use crate::bindings::date_utils::date_to_py;
use crate::errors::core_to_py;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations::instruments::credit_derivatives::CreditParams;
use finstack_quant_valuations::instruments::credit_derivatives::cds_index::{
    CdsIndexConstituent, CdsIndexParams, IndexPricing,
};
use finstack_quant_valuations::market::conventions::{CdsConvention, CdsValuationConvention};

use super::super::super::convert::{attributes_from_py, dated_money_from_py, typed_list_from_py};
use super::super::legs::{PyPremiumLegSpec, PyProtectionLegSpec};
use crate::bindings::extract::extract_basis_points;

use finstack_quant_valuations::instruments::credit_derivatives::cds_index::CdsIndexBuilder;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexParams")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "CdsIndexParams",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyCdsIndexParams {
    /// Inner canonical Rust preset.
    pub(crate) inner: CdsIndexParams,
}

crate::bindings::macros::wire_methods!(
    PyCdsIndexParams,
    CdsIndexParams,
    "CdsIndexParams",
    module = "finstack_quant.valuations.instruments._credit.cds_index"
);

#[pymethods]
impl PyCdsIndexParams {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexParams.__init__")]
    #[new]
    #[pyo3(signature = (index_name, series, version, coupon_bp, convention="isda_na", num_constituents=None))]
    #[pyo3(
        text_signature = "(index_name, series, version, coupon_bp, convention='isda_na', num_constituents=None)"
    )]
    fn new(
        index_name: &str,
        series: u16,
        version: u16,
        coupon_bp: &Bound<'_, PyAny>,
        convention: &str,
        num_constituents: Option<u32>,
    ) -> PyResult<Self> {
        let mut inner = CdsIndexParams::new(
            index_name,
            series,
            version,
            extract_basis_points(coupon_bp, "coupon_bp")?,
            parse_label::<CdsConvention>(convention, "convention")?,
        );
        if let Some(n) = num_constituents {
            inner = inner.with_num_constituents(n);
        }
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexParams.cdx_na_ig")]
    #[staticmethod]
    #[pyo3(text_signature = "(series, version, coupon_bp)")]
    fn cdx_na_ig(series: u16, version: u16, coupon_bp: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: CdsIndexParams::cdx_na_ig(
                series,
                version,
                extract_basis_points(coupon_bp, "coupon_bp")?,
            ),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexParams.cdx_na_hy")]
    #[staticmethod]
    #[pyo3(text_signature = "(series, version, coupon_bp)")]
    fn cdx_na_hy(series: u16, version: u16, coupon_bp: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: CdsIndexParams::cdx_na_hy(
                series,
                version,
                extract_basis_points(coupon_bp, "coupon_bp")?,
            ),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexParams.itraxx_europe")]
    #[staticmethod]
    #[pyo3(text_signature = "(series, version, coupon_bp)")]
    fn itraxx_europe(series: u16, version: u16, coupon_bp: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: CdsIndexParams::itraxx_europe(
                series,
                version,
                extract_basis_points(coupon_bp, "coupon_bp")?,
            ),
        })
    }

    fn __repr__(&self) -> String {
        format!(
            "CdsIndexParams(index_name={:?}, series={}, version={}, coupon_bp={}, convention={:?}, num_constituents={})",
            self.inner.index_name,
            self.inner.series,
            self.inner.version,
            float_repr(self.inner.coupon_bp),
            label(&self.inner.convention).unwrap_or_default(),
            opt_repr(self.inner.num_constituents),
        )
    }
}

crate::bindings::macros::py_getters!(PyCdsIndexParams |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexParams.index_name")]
    index_name -> String = s.inner.index_name.clone();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexParams.series")]
    series -> u16 = s.inner.series;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexParams.version")]
    version -> u16 = s.inner.version;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexParams.coupon_bp")]
    coupon_bp -> f64 = s.inner.coupon_bp;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexParams.convention")]
    convention -> PyResult<String> = label(&s.inner.convention);

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexParams.num_constituents")]
    num_constituents -> Option<u32> = s.inner.num_constituents;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexConstituent")]
#[pyclass(
    module = "finstack_quant.valuations.instruments",
    name = "CdsIndexConstituent",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyCdsIndexConstituent {
    /// Inner canonical Rust constituent.
    pub(crate) inner: CdsIndexConstituent,
}

#[pymethods]
impl PyCdsIndexConstituent {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexConstituent.__init__")]
    #[new]
    #[pyo3(signature = (reference_entity, recovery_rate, credit_curve_id, weight, defaulted=false))]
    #[pyo3(
        text_signature = "(reference_entity, recovery_rate, credit_curve_id, weight, defaulted=False)"
    )]
    fn new(
        reference_entity: &str,
        recovery_rate: f64,
        credit_curve_id: &str,
        weight: f64,
        defaulted: bool,
    ) -> Self {
        Self {
            inner: CdsIndexConstituent {
                credit: CreditParams::new(
                    reference_entity,
                    recovery_rate,
                    CurveId::new(credit_curve_id.to_string()),
                ),
                weight,
                defaulted,
            },
        }
    }

    fn __repr__(&self) -> String {
        format!(
            "CdsIndexConstituent(reference_entity={:?}, recovery_rate={}, credit_curve_id={:?}, weight={}, defaulted={})",
            self.inner.credit.reference_entity,
            float_repr(self.inner.credit.recovery_rate),
            self.inner.credit.credit_curve_id.as_str(),
            float_repr(self.inner.weight),
            py_bool(self.inner.defaulted),
        )
    }
}

crate::bindings::macros::py_getters!(PyCdsIndexConstituent |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexConstituent.reference_entity")]
    reference_entity -> String = s.inner.credit.reference_entity.clone();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexConstituent.recovery_rate")]
    recovery_rate -> f64 = s.inner.credit.recovery_rate;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexConstituent.credit_curve_id")]
    credit_curve_id -> String = s.inner.credit.credit_curve_id.to_string();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexConstituent.weight")]
    weight -> f64 = s.inner.weight;

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndexConstituent.defaulted")]
    defaulted -> bool = s.inner.defaulted;
});

py_typed_instrument!(
    PyCdsIndex("CdsIndex"),
    finstack_quant_valuations::instruments::credit_derivatives::cds_index::CdsIndex,
    PyCdsIndexBuilder("CdsIndexBuilder"),
    CdsIndexBuilder,
    CdsIndex,
    module = "finstack_quant.valuations.instruments._credit.cds_index",
    seed =
        finstack_quant_valuations::instruments::credit_derivatives::cds_index::CdsIndex::builder(),
    instrument_expiry,
);

#[pymethods]
impl PyCdsIndex {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndex.example")]
    #[staticmethod]
    #[pyo3(text_signature = "()")]
    fn example() -> PyResult<Self> {
        Ok(Self {
            inner: finstack_quant_valuations::instruments::credit_derivatives::cds_index::CdsIndex::example()
                .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.valuations.instruments._credit.cds_index", "CdsIndex.from_preset")]
    #[staticmethod]
    #[pyo3(text_signature = "(preset, params)")]
    fn from_preset(
        preset: PyRef<'_, PyCdsIndexParams>,
        params: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let params = crate::bindings::module_utils::py_to_serde::<
            finstack_quant_valuations::instruments::credit_derivatives::cds::CdsTradeParams,
        >(params.py(), params, "CdsTradeParams")?;
        finstack_quant_valuations::instruments::credit_derivatives::cds_index::CdsIndex::from_preset(
            &preset.inner,
            params,
        )
        .map(|inner| Self { inner })
        .map_err(core_to_py)
    }
}

py_instrument_getters!(PyCdsIndex("CdsIndex", module = "finstack_quant.valuations.instruments._credit.cds_index") |s| {
    constituents -> Vec<PyCdsIndexConstituent> = s.inner
        .constituents
        .iter()
        .map(|row| PyCdsIndexConstituent { inner: row.clone() })
        .collect();

    include_valuation_date_cashflows -> bool = s.inner.include_valuation_date_cashflows;

    index_name -> String = s.inner.index_name.clone();

    series -> u16 = s.inner.series;

    version -> u16 = s.inner.version;

    notional -> PyMoney = PyMoney::from_inner(s.inner.notional);

    index_factor -> f64 = s.inner.index_factor;

    side -> PyResult<String> = label(&s.inner.side);

    convention -> PyResult<String> = label(&s.inner.convention);

    premium_leg -> PyPremiumLegSpec = PyPremiumLegSpec { inner: s.inner.premium_leg.clone() };

    protection_leg -> PyProtectionLegSpec =
        PyProtectionLegSpec { inner: s.inner.protection_leg.clone() };

    pricing -> PyResult<String> = label(&s.inner.pricing);

    num_constituents -> Option<u32> = s.inner.num_constituents;

    valuation_convention -> PyResult<String> = label(&s.inner.valuation_convention);
});

/// Register the CDS-index helper classes on the instruments submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyCdsIndexParams>()?;
    m.add_class::<PyCdsIndexConstituent>()?;
    Ok(())
}

crate::bindings::macros::wire_methods!(
    PyCdsIndexConstituent,
    CdsIndexConstituent,
    "CdsIndexConstituent",
    module = "finstack_quant.valuations.instruments._credit.cds_index"
);

py_builder_setters!(PyCdsIndexBuilder("CdsIndexBuilder", module = "finstack_quant.valuations.instruments._credit.cds_index") |slf| {
    #[pyo3(text_signature = "($self, value)")]
    id(value: &str) => |b| b.id(InstrumentId::new(value.to_string()));
    #[pyo3(text_signature = "($self, value)")]
    index_name(value: &str) => |b| b.index_name(value.to_string());
    #[pyo3(text_signature = "($self, value)")]
    series(value: u16) => |b| b.series(value);
    #[pyo3(text_signature = "($self, value)")]
    version(value: u16) => |b| b.version(value);
    #[pyo3(text_signature = "($self, value)")]
    notional(value: &Bound<'_, PyAny>) {
        let value = crate::bindings::valuations::convert::money_from_py(value, "notional")?;
    } => |b| b.notional(value);
    #[pyo3(text_signature = "($self, value)")]
    index_factor(value: f64) => |b| b.index_factor(value);
    #[pyo3(text_signature = "($self, value)")]
    side(value: &str) {
        let side = parse_label(value, "side")?;
    } => |b| b.side(side);
    #[pyo3(text_signature = "($self, value)")]
    convention(value: &str) {
        let convention = parse_label::<CdsConvention>(value, "convention")?;
    } => |b| b.convention(convention);
    #[pyo3(text_signature = "($self, value)")]
    premium_leg(value: PyRef<'_, PyPremiumLegSpec>) {
        let leg = value.inner.clone();
    } => |b| b.premium_leg(leg);
    #[pyo3(text_signature = "($self, value)")]
    protection_leg(value: PyRef<'_, PyProtectionLegSpec>) {
        let leg = value.inner.clone();
    } => |b| b.protection_leg(leg);
    #[pyo3(text_signature = "($self, value)")]
    pricing(value: &str) {
        let pricing: IndexPricing = parse_label(value, "pricing")?;
    } => |b| b.pricing(pricing);
    #[pyo3(text_signature = "($self, value)")]
    constituents(py: Python<'py>, value: &Bound<'py, PyAny>) {
        let constituents =
            typed_list_from_py(py, value, "constituents", |row: &PyCdsIndexConstituent| {
                row.inner.clone()
            })?;
    } => |b| b.constituents(constituents);
    #[pyo3(text_signature = "($self, value)")]
    num_constituents(value: u32) => |b| b.num_constituents(value);
    #[pyo3(text_signature = "($self, value)")]
    valuation_convention(value: &str) {
        let convention: CdsValuationConvention = parse_label(value, "valuation_convention")?;
    } => |b| b.valuation_convention(convention);
    #[pyo3(text_signature = "($self, value)")]
    include_valuation_date_cashflows(value: bool) => |b| b.include_valuation_date_cashflows(value);
    #[pyo3(text_signature = "($self, value)")]
    upfront(value: &Bound<'_, PyAny>) {
        let (date, money) = dated_money_from_py(value, "upfront")?;
    } => |b| b.upfront((date, money));
    #[pyo3(text_signature = "($self, value)")]
    margin_spec(py: Python<'py>, value: &Bound<'py, PyAny>) {
        let spec = crate::bindings::margin::types::extract_otc_margin_spec(py, value)?;
    } => |b| b.margin_spec(spec);
    #[pyo3(text_signature = "($self, value)")]
    attributes(value: &Bound<'_, PyAny>) {
        let attrs = attributes_from_py(value)?;
    } => |b| b.attributes(attrs);
});

py_py_getters!(PyCdsIndex("CdsIndex", module = "finstack_quant.valuations.instruments._credit.cds_index") |s, py, 'py| {
    upfront -> PyResult<Option<(Bound<'py, PyAny>, PyMoney)>> = {
        s.inner
            .upfront
            .map(|(date, money)| Ok((date_to_py(py, date)?, PyMoney::from_inner(money))))
            .transpose()
    };
    margin_spec -> PyResult<Option<Bound<'py, PyAny>>> = {
        s.inner
            .margin_spec
            .as_ref()
            .map(|spec| crate::bindings::json_bridge::serde_to_py(py, spec))
            .transpose()
    };
});
