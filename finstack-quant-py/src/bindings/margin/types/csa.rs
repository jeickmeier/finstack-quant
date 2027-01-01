//! CSA specification, eligible collateral schedule, SIMM classification, and OTC margin bindings.

use super::enums::{
    PyClearingStatus, PyImCollateralResult, PyImMethodology, PyMarginTenor, extract_asset_class,
};
use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::extract::parse_label;
use crate::bindings::json_bridge::extract_typed_or_serde;
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::bindings::repr_support::py_bool;
use crate::errors::core_to_py;
use finstack_quant_core::money::Money;
use finstack_quant_margin as fm;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec")]
#[pyclass(name = "CsaSpec", module = "finstack_quant.margin", frozen)]
#[derive(Clone)]
pub struct PyCsaSpec {
    pub(crate) inner: fm::types::CsaSpec,
}

impl PyCsaSpec {
    fn base_money(&self, amount: f64, field: &str) -> PyResult<Money> {
        Money::new(amount, self.inner.base_currency).map_err(|error| {
            crate::errors::kind_to_py(error.kind(), format!("invalid {field}: {error}"))
        })
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpecBuilder")]
#[pyclass(name = "CsaSpecBuilder", module = "finstack_quant.margin")]
pub(crate) struct PyCsaSpecBuilder {
    inner: Option<fm::types::CsaSpecBuilder>,
}

serde_repr!(PyCsaSpec, "CsaSpec");
wire_methods!(
    PyCsaSpec,
    fm::types::CsaSpec,
    "CsaSpec",
    module = "finstack_quant.margin._types.csa",
    validate
);
py_getters!(PyCsaSpec("CsaSpec", module = "finstack_quant.margin._types.csa") |s| {
    id -> &str = &s.inner.id;
    calendar_id -> &str = &s.inner.calendar_id;
    collateral_curve_id -> &str = s.inner.collateral_curve_id.as_str();
    base_currency -> String = s.inner.base_currency.to_string();
    requires_im -> bool = s.inner.requires_im();
    vm_threshold -> PyMoney = PyMoney::from_inner(*s.inner.vm_threshold());
    vm_mta -> PyMoney = PyMoney::from_inner(s.inner.vm_params.mta);
    vm_rounding -> PyMoney = PyMoney::from_inner(s.inner.vm_params.rounding);
    vm_independent_amount -> PyMoney = PyMoney::from_inner(s.inner.vm_params.independent_amount);
    vm_frequency -> PyMarginTenor = PyMarginTenor {
        inner: s.inner.vm_params.frequency,
    };
    vm_settlement_lag -> u32 = s.inner.vm_params.settlement_lag;
    im_methodology -> Option<PyImMethodology> = s.inner.im_params.as_ref().map(|p| PyImMethodology {
        inner: p.methodology,
    });
    im_mpor_days -> Option<u32> = s.inner.im_params.as_ref().map(|p| p.mpor_days);
    im_threshold -> Option<PyMoney> = s.inner.im_threshold().copied().map(PyMoney::from_inner);
    im_mta -> Option<PyMoney> = s.inner.im_params.as_ref().map(|p| PyMoney::from_inner(p.mta));
    im_segregated -> Option<bool> = s.inner.im_params.as_ref().map(|p| p.segregated);
    eligible_collateral -> PyEligibleCollateralSchedule = PyEligibleCollateralSchedule {
        inner: s.inner.eligible_collateral.clone(),
    };
});

impl PyCsaSpecBuilder {
    fn take(&mut self) -> PyResult<fm::types::CsaSpecBuilder> {
        self.inner
            .take()
            .ok_or_else(|| crate::errors::value_error("CSA builder has already been consumed"))
    }
}

#[pymethods]
impl PyCsaSpecBuilder {
    fn __repr__(&self) -> String {
        format!("CsaSpecBuilder(consumed={})", py_bool(self.inner.is_none()))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpecBuilder.build")]
    fn build(&mut self) -> PyResult<PyCsaSpec> {
        Ok(PyCsaSpec {
            inner: self.take()?.build().map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpecBuilder.calendar_id")]
    fn calendar_id<'py>(
        mut slf: PyRefMut<'py, Self>,
        value: &str,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.inner = Some(slf.take()?.calendar_id(value));
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpecBuilder.vm_threshold")]
    fn vm_threshold<'py>(
        mut slf: PyRefMut<'py, Self>,
        threshold: &crate::bindings::core::money::PyMoney,
        mta: &crate::bindings::core::money::PyMoney,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.inner = Some(slf.take()?.vm_threshold(threshold.inner, mta.inner));
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpecBuilder.vm_rounding")]
    fn vm_rounding<'py>(
        mut slf: PyRefMut<'py, Self>,
        rounding: &crate::bindings::core::money::PyMoney,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.inner = Some(slf.take()?.vm_rounding(rounding.inner));
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpecBuilder.im_simm")]
    fn im_simm(mut slf: PyRefMut<'_, Self>) -> PyResult<PyRefMut<'_, Self>> {
        let builder = slf
            .inner
            .as_ref()
            .ok_or_else(|| crate::errors::value_error("CSA builder has already been consumed"))?;
        slf.inner = Some(builder.clone().im_simm().map_err(core_to_py)?);
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpecBuilder.eligible_collateral")]
    fn eligible_collateral<'py>(
        mut slf: PyRefMut<'py, Self>,
        value: &PyEligibleCollateralSchedule,
    ) -> PyResult<PyRefMut<'py, Self>> {
        slf.inner = Some(slf.take()?.eligible_collateral(value.inner.clone()));
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpecBuilder.vm_params")]
    fn vm_params<'py>(
        mut slf: PyRefMut<'py, Self>,
        value: &Bound<'_, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let term = crate::bindings::json_bridge::py_to_serde(value.py(), value, "vm_params")?;
        slf.inner = Some(slf.take()?.vm_params(term));
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpecBuilder.im_params")]
    fn im_params<'py>(
        mut slf: PyRefMut<'py, Self>,
        value: &Bound<'_, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let term = crate::bindings::json_bridge::py_to_serde(value.py(), value, "im_params")?;
        slf.inner = Some(slf.take()?.im_params(term));
        Ok(slf)
    }
}

#[pymethods]
impl PyCsaSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.builder")]
    #[staticmethod]
    fn builder(
        id: &str,
        base_currency: &Bound<'_, PyAny>,
        collateral_curve_id: &str,
    ) -> PyResult<PyCsaSpecBuilder> {
        let currency = crate::bindings::core::currency::extract_currency(base_currency)?;
        Ok(PyCsaSpecBuilder {
            inner: Some(fm::types::CsaSpec::builder(
                id,
                currency,
                collateral_curve_id,
            )),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.to_builder")]
    fn to_builder(&self) -> PyCsaSpecBuilder {
        PyCsaSpecBuilder {
            inner: Some(self.inner.to_builder()),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.usd_regulatory")]
    #[staticmethod]
    #[pyo3(signature = (collateral_curve_id))]
    fn usd_regulatory(collateral_curve_id: &str) -> PyResult<Self> {
        let inner = fm::types::CsaSpec::usd_regulatory(collateral_curve_id).map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.eur_regulatory")]
    #[staticmethod]
    #[pyo3(signature = (collateral_curve_id))]
    fn eur_regulatory(collateral_curve_id: &str) -> PyResult<Self> {
        let inner = fm::types::CsaSpec::eur_regulatory(collateral_curve_id).map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.regulatory")]
    #[staticmethod]
    #[pyo3(signature = (currency, id, collateral_curve_id, config=None))]
    fn regulatory(
        currency: &Bound<'_, PyAny>,
        id: &str,
        collateral_curve_id: &str,
        config: Option<PyRef<'_, PyFinstackConfig>>,
    ) -> PyResult<Self> {
        let inner = fm::types::CsaSpec::regulatory(
            extract_currency(currency)?,
            id,
            collateral_curve_id,
            config.as_deref().map(|cfg| &cfg.inner),
        )
        .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.apply_im_terms")]
    fn apply_im_terms(
        &self,
        gross_initial_margin: f64,
        current_collateral: f64,
    ) -> PyResult<PyImCollateralResult> {
        let gross = self.base_money(gross_initial_margin, "gross_initial_margin")?;
        let current = self.base_money(current_collateral, "current_collateral")?;
        Ok(PyImCollateralResult {
            inner: self
                .inner
                .apply_im_terms(gross, current)
                .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }
}

tabular_methods!(
    PyCsaSpec,
    "CsaSpec",
    module = "finstack_quant.margin._types.csa",
    table = to_table
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "EligibleCollateralSchedule")]
#[pyclass(
    name = "EligibleCollateralSchedule",
    module = "finstack_quant.margin",
    frozen
)]
#[derive(Clone)]
pub struct PyEligibleCollateralSchedule {
    pub(crate) inner: fm::types::EligibleCollateralSchedule,
}

serde_repr!(PyEligibleCollateralSchedule, "EligibleCollateralSchedule");
wire_methods!(
    PyEligibleCollateralSchedule,
    fm::types::EligibleCollateralSchedule,
    "EligibleCollateralSchedule",
    module = "finstack_quant.margin._types.csa"
);
py_getters!(PyEligibleCollateralSchedule("EligibleCollateralSchedule", module = "finstack_quant.margin._types.csa") |s| {
    eligible_count -> usize = s.inner.eligible.len();
    default_haircut -> Option<f64> = s.inner.default_haircut;
});

#[pymethods]
impl PyEligibleCollateralSchedule {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "EligibleCollateralSchedule.cash_only")]
    #[staticmethod]
    fn cash_only() -> PyResult<Self> {
        let inner = fm::types::EligibleCollateralSchedule::cash_only().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "EligibleCollateralSchedule.bcbs_standard")]
    #[staticmethod]
    fn bcbs_standard() -> PyResult<Self> {
        let inner = fm::types::EligibleCollateralSchedule::bcbs_standard().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "EligibleCollateralSchedule.us_treasuries")]
    #[staticmethod]
    fn us_treasuries() -> PyResult<Self> {
        let inner = fm::types::EligibleCollateralSchedule::us_treasuries().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "EligibleCollateralSchedule.from_finstack_config")]
    #[staticmethod]
    #[pyo3(signature = (config, schedule_id))]
    fn from_finstack_config(
        config: PyRef<'_, PyFinstackConfig>,
        schedule_id: &str,
    ) -> PyResult<Self> {
        let inner =
            fm::types::EligibleCollateralSchedule::from_finstack_config(&config.inner, schedule_id)
                .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "EligibleCollateralSchedule.is_eligible")]
    fn is_eligible(&self, asset_class: &Bound<'_, PyAny>) -> PyResult<bool> {
        Ok(self.inner.is_eligible(&extract_asset_class(asset_class)?))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "EligibleCollateralSchedule.haircut_for")]
    fn haircut_for(&self, asset_class: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
        Ok(self.inner.haircut_for(&extract_asset_class(asset_class)?))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "EligibleCollateralSchedule.haircut_for_maturity")]
    #[pyo3(signature = (asset_class, remaining_years))]
    fn haircut_for_maturity(
        &self,
        asset_class: &Bound<'_, PyAny>,
        remaining_years: f64,
    ) -> PyResult<Option<f64>> {
        Ok(self
            .inner
            .haircut_for_maturity(&extract_asset_class(asset_class)?, remaining_years))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "EligibleCollateralSchedule.check_concentration_limits")]
    fn check_concentration_limits<'py>(
        &self,
        allocations: Vec<(Bound<'py, PyAny>, f64)>,
    ) -> PyResult<PyArrowTable> {
        let allocations: Vec<(fm::types::CollateralAssetClass, f64)> = allocations
            .iter()
            .map(|(asset_class, amount)| Ok((extract_asset_class(asset_class)?, *amount)))
            .collect::<PyResult<_>>()?;
        let breaches = self
            .inner
            .check_concentration_limits(&allocations)
            .map_err(core_to_py)?;
        let table = fm::types::ConcentrationBreach::to_table(&breaches).map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyEligibleCollateralSchedule,
    "EligibleCollateralSchedule",
    module = "finstack_quant.margin._types.csa",
    table = to_table
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "SimmCreditClassification")]
#[pyclass(
    name = "SimmCreditClassification",
    module = "finstack_quant.margin",
    frozen
)]
#[derive(Clone)]
pub(crate) struct PySimmCreditClassification {
    inner: fm::types::SimmCreditClassification,
}

crate::bindings::macros::serde_repr!(PySimmCreditClassification, "SimmCreditClassification");
crate::bindings::macros::wire_methods!(
    PySimmCreditClassification,
    fm::types::SimmCreditClassification,
    "SimmCreditClassification",
    module = "finstack_quant.margin._types.csa"
);
py_getters!(PySimmCreditClassification("SimmCreditClassification", module = "finstack_quant.margin._types.csa") |s| {
    risk_class -> PyResult<&'static str> = match s.inner {
        fm::types::SimmCreditClassification::Qualifying { .. } => Ok("qualifying"),
        fm::types::SimmCreditClassification::NonQualifying => Ok("non_qualifying"),
        _ => Err(crate::errors::value_error("unrecognized SIMM credit classification")),
    };
    sector -> Option<String> = match s.inner {
        fm::types::SimmCreditClassification::Qualifying { sector } => Some(sector.to_string()),
        _ => None,
    };
});

#[pymethods]
impl PySimmCreditClassification {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "SimmCreditClassification.qualifying")]
    #[staticmethod]
    fn qualifying(sector: &str) -> PyResult<Self> {
        let sector = parse_label(sector, "SIMM credit sector")?;
        Ok(Self {
            inner: fm::types::SimmCreditClassification::qualifying(sector),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "SimmCreditClassification.non_qualifying")]
    #[staticmethod]
    fn non_qualifying() -> Self {
        Self {
            inner: fm::types::SimmCreditClassification::non_qualifying(),
        }
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "OtcMarginSpec")]
#[pyclass(name = "OtcMarginSpec", module = "finstack_quant.margin", frozen)]
pub(crate) struct PyOtcMarginSpec {
    inner: fm::types::OtcMarginSpec,
}

crate::bindings::macros::serde_repr!(PyOtcMarginSpec, "OtcMarginSpec");
crate::bindings::macros::wire_methods!(
    PyOtcMarginSpec,
    fm::types::OtcMarginSpec,
    "OtcMarginSpec",
    module = "finstack_quant.margin._types.csa",
    validate
);
py_getters!(PyOtcMarginSpec("OtcMarginSpec", module = "finstack_quant.margin._types.csa") |s| {
    csa -> PyCsaSpec = PyCsaSpec {
        inner: s.inner.csa.clone(),
    };
    clearing_status -> PyClearingStatus = PyClearingStatus {
        inner: s.inner.clearing_status.clone(),
    };
    simm_credit_classification -> Option<PySimmCreditClassification> = s
        .inner
        .simm_credit_classification
        .map(|inner| PySimmCreditClassification { inner });
    is_cleared -> bool = s.inner.is_cleared();
    is_bilateral -> bool = s.inner.is_bilateral();
    ccp -> Option<&str> = s.inner.ccp();
    counterparty_id -> Option<&str> = s.inner.counterparty_id.as_deref();
    base_currency -> String = s.inner.base_currency().to_string();
});

pub(crate) fn extract_otc_margin_spec(
    value: &Bound<'_, PyAny>,
) -> PyResult<fm::types::OtcMarginSpec> {
    extract_typed_or_serde(value, "margin_spec", |spec: &PyOtcMarginSpec| {
        spec.inner.clone()
    })
}

pub(crate) fn extract_opt_otc_margin_spec(
    value: &Bound<'_, PyAny>,
) -> PyResult<Option<fm::types::OtcMarginSpec>> {
    if value.is_none() {
        return Ok(None);
    }
    extract_otc_margin_spec(value).map(Some)
}

#[pymethods]
impl PyOtcMarginSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "OtcMarginSpec.bilateral_simm")]
    #[staticmethod]
    fn bilateral_simm(csa: &PyCsaSpec) -> Self {
        Self {
            inner: fm::types::OtcMarginSpec::bilateral_simm(csa.inner.clone()),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "OtcMarginSpec.bilateral_schedule")]
    #[staticmethod]
    fn bilateral_schedule(csa: &PyCsaSpec) -> Self {
        Self {
            inner: fm::types::OtcMarginSpec::bilateral_schedule(csa.inner.clone()),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "OtcMarginSpec.cleared")]
    #[staticmethod]
    #[pyo3(signature = (ccp, currency, collateral_curve_id))]
    fn cleared(
        ccp: &str,
        currency: &Bound<'_, PyAny>,
        collateral_curve_id: &str,
    ) -> PyResult<Self> {
        let inner = fm::types::OtcMarginSpec::cleared(
            ccp,
            extract_currency(currency)?,
            collateral_curve_id,
        )
        .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "OtcMarginSpec.usd_bilateral")]
    #[staticmethod]
    #[pyo3(signature = (collateral_curve_id))]
    fn usd_bilateral(collateral_curve_id: &str) -> PyResult<Self> {
        let inner =
            fm::types::OtcMarginSpec::usd_bilateral(collateral_curve_id).map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "OtcMarginSpec.with_simm_credit_classification")]
    fn with_simm_credit_classification(&self, classification: &PySimmCreditClassification) -> Self {
        Self {
            inner: self
                .inner
                .clone()
                .with_simm_credit_classification(classification.inner),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "OtcMarginSpec.with_counterparty_id")]
    fn with_counterparty_id(&self, counterparty_id: &str) -> Self {
        Self {
            inner: self.inner.clone().with_counterparty_id(counterparty_id),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "OtcMarginSpec.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "OtcMarginSpec.validate_for_credit")]
    fn validate_for_credit(&self) -> PyResult<()> {
        self.inner.validate_for_credit().map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "OtcMarginSpec.get_im_methodology")]
    fn get_im_methodology(&self) -> Option<PyImMethodology> {
        self.inner
            .get_im_methodology()
            .map(|inner| PyImMethodology { inner })
    }
}
