//! CSA specification, eligible collateral schedule, SIMM classification, and OTC margin bindings.

use super::enums::{PyImCollateralResult, PyImMethodology, PyMarginTenor, extract_asset_class};
use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{py_getters, tabular_methods, wire_methods};
use crate::bindings::module_utils::parse_currency;
use crate::bindings::repr_support::py_bool;
use crate::errors::core_to_py;
use finstack_quant_core::money::Money;
use finstack_quant_margin as fm;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec")]
#[pyclass(
    name = "CsaSpec",
    module = "finstack_quant.margin",
    skip_from_py_object
)]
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
#[pyclass(
    name = "CsaSpecBuilder",
    module = "finstack_quant.margin",
    skip_from_py_object
)]
pub(crate) struct PyCsaSpecBuilder {
    inner: Option<fm::types::CsaSpecBuilder>,
}

wire_methods!(
    PyCsaSpec,
    fm::types::CsaSpec,
    "CsaSpec",
    module = "finstack_quant.margin._types.csa",
    validate
);
py_getters!(PyCsaSpec |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.id")]
    id -> &str = &s.inner.id;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.calendar_id")]
    calendar_id -> &str = &s.inner.calendar_id;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.collateral_curve_id")]
    collateral_curve_id -> &str = s.inner.collateral_curve_id.as_str();

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.base_currency")]
    base_currency -> String = s.inner.base_currency.to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.requires_im")]
    requires_im -> bool = s.inner.requires_im();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.vm_threshold")]
    vm_threshold -> f64 = s.inner.vm_threshold().amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.vm_mta")]
    vm_mta -> f64 = s.inner.vm_params.mta.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.vm_rounding")]
    vm_rounding -> f64 = s.inner.vm_params.rounding.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.vm_independent_amount")]
    vm_independent_amount -> f64 = s.inner.vm_params.independent_amount.amount();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.vm_frequency")]
    vm_frequency -> PyMarginTenor = PyMarginTenor {
        inner: s.inner.vm_params.frequency,
    };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.vm_settlement_lag")]
    vm_settlement_lag -> u32 = s.inner.vm_params.settlement_lag;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.im_methodology")]
    im_methodology -> Option<PyImMethodology> = s.inner.im_params.as_ref().map(|p| PyImMethodology {
        inner: p.methodology,
    });
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.im_mpor_days")]
    im_mpor_days -> Option<u32> = s.inner.im_params.as_ref().map(|p| p.mpor_days);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.im_threshold")]
    im_threshold -> Option<f64> = s.inner.im_threshold().map(Money::amount);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.im_mta")]
    im_mta -> Option<f64> = s.inner.im_params.as_ref().map(|p| p.mta.amount());
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.im_segregated")]
    im_segregated -> Option<bool> = s.inner.im_params.as_ref().map(|p| p.segregated);
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.eligible_collateral")]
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
        let term = crate::bindings::module_utils::py_to_serde(value.py(), value, "vm_params")?;
        slf.inner = Some(slf.take()?.vm_params(term));
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpecBuilder.im_params")]
    fn im_params<'py>(
        mut slf: PyRefMut<'py, Self>,
        value: &Bound<'_, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let term = crate::bindings::module_utils::py_to_serde(value.py(), value, "im_params")?;
        slf.inner = Some(slf.take()?.im_params(term));
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpecBuilder.call_timing")]
    fn call_timing<'py>(
        mut slf: PyRefMut<'py, Self>,
        value: &Bound<'_, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let term = crate::bindings::module_utils::py_to_serde(value.py(), value, "call_timing")?;
        slf.inner = Some(slf.take()?.call_timing(term));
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
    fn usd_regulatory() -> PyResult<Self> {
        let inner = fm::types::CsaSpec::usd_regulatory().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.eur_regulatory")]
    #[staticmethod]
    fn eur_regulatory() -> PyResult<Self> {
        let inner = fm::types::CsaSpec::eur_regulatory().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.regulatory")]
    #[staticmethod]
    #[pyo3(signature = (currency, id, collateral_curve))]
    fn regulatory(currency: &str, id: &str, collateral_curve: &str) -> PyResult<Self> {
        let inner = fm::types::CsaSpec::regulatory(parse_currency(currency)?, id, collateral_curve)
            .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.regulatory_from_config")]
    #[staticmethod]
    #[pyo3(signature = (config, currency, id, collateral_curve))]
    fn regulatory_from_config(
        config: PyRef<'_, PyFinstackConfig>,
        currency: &str,
        id: &str,
        collateral_curve: &str,
    ) -> PyResult<Self> {
        let inner = fm::types::CsaSpec::regulatory_from_config(
            &config.inner,
            parse_currency(currency)?,
            id,
            collateral_curve,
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.call_timing")]
    #[getter]
    fn call_timing<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.call_timing)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "CsaSpec.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }

    fn __repr__(&self) -> String {
        let im = match self.inner.im_params.as_ref() {
            Some(p) => format!(
                "im={}(mpor={}, threshold={:.2}, mta={:.2})",
                p.methodology,
                p.mpor_days,
                p.threshold.amount(),
                p.mta.amount()
            ),
            None => "im=None".to_string(),
        };
        format!(
            "CsaSpec(id={:?}, currency={}, vm_threshold={:.2}, vm_mta={:.2}, vm_frequency={}, {im})",
            self.inner.id,
            self.inner.base_currency,
            self.vm_threshold(),
            self.vm_mta(),
            self.inner.vm_params.frequency,
        )
    }
}

impl PyCsaSpec {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyCsaSpec,
    "CsaSpec",
    module = "finstack_quant.margin._types.csa"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "EligibleCollateralSchedule")]
#[pyclass(
    name = "EligibleCollateralSchedule",
    module = "finstack_quant.margin",
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyEligibleCollateralSchedule {
    pub(crate) inner: fm::types::EligibleCollateralSchedule,
}

wire_methods!(
    PyEligibleCollateralSchedule,
    fm::types::EligibleCollateralSchedule,
    "EligibleCollateralSchedule",
    module = "finstack_quant.margin._types.csa"
);
py_getters!(PyEligibleCollateralSchedule |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "EligibleCollateralSchedule.rehypothecation_allowed")]
    rehypothecation_allowed -> bool = s.inner.rehypothecation_allowed;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "EligibleCollateralSchedule.eligible_count")]
    eligible_count -> usize = s.inner.eligible.len();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "EligibleCollateralSchedule.default_haircut")]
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
        let breaches = self.inner.check_concentration_limits(&allocations);
        let table = fm::types::ConcentrationBreach::to_table(&breaches).map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __repr__(&self) -> String {
        let classes: Vec<String> = self
            .inner
            .eligible
            .iter()
            .map(|e| e.asset_class.to_string())
            .collect();
        format!(
            "EligibleCollateralSchedule(eligible=[{}], default_haircut={}, rehypothecation_allowed={})",
            classes.join(", "),
            self.inner
                .default_haircut
                .map_or("None".to_string(), |h| h.to_string()),
            if self.inner.rehypothecation_allowed {
                "True"
            } else {
                "False"
            }
        )
    }
}

impl PyEligibleCollateralSchedule {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyEligibleCollateralSchedule,
    "EligibleCollateralSchedule",
    module = "finstack_quant.margin._types.csa"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "SimmCreditClassification")]
#[pyclass(
    name = "SimmCreditClassification",
    module = "finstack_quant.margin",
    frozen,
    skip_from_py_object
)]
pub(crate) struct PySimmCreditClassification {
    inner: fm::types::SimmCreditClassification,
}

crate::bindings::macros::serde_repr!(PySimmCreditClassification, "SimmCreditClassification");
crate::bindings::macros::wire_methods!(
    PySimmCreditClassification,
    fm::types::SimmCreditClassification,
    "SimmCreditClassification",
    module = "finstack_quant.margin._types.csa",
    to_dict
);

#[pymethods]
impl PySimmCreditClassification {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._types.csa", "SimmCreditClassification.qualifying")]
    #[staticmethod]
    fn qualifying(sector: &Bound<'_, PyAny>) -> PyResult<Self> {
        let sector =
            crate::bindings::module_utils::py_to_serde(sector.py(), sector, "SIMM credit sector")?;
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
#[pyclass(
    name = "OtcMarginSpec",
    module = "finstack_quant.margin",
    frozen,
    skip_from_py_object
)]
pub(crate) struct PyOtcMarginSpec {
    inner: fm::types::OtcMarginSpec,
}

crate::bindings::macros::serde_repr!(PyOtcMarginSpec, "OtcMarginSpec");
crate::bindings::macros::wire_methods!(
    PyOtcMarginSpec,
    fm::types::OtcMarginSpec,
    "OtcMarginSpec",
    module = "finstack_quant.margin._types.csa",
    validate,
    to_dict
);

pub(crate) fn extract_otc_margin_spec(
    py: Python<'_>,
    value: &Bound<'_, PyAny>,
) -> PyResult<fm::types::OtcMarginSpec> {
    if let Ok(spec) = value.cast::<PyOtcMarginSpec>() {
        return Ok(spec.borrow().inner.clone());
    }
    crate::bindings::module_utils::py_to_serde(py, value, "margin_spec")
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
    fn cleared(ccp: &str, currency: &str) -> PyResult<Self> {
        let inner = fm::types::OtcMarginSpec::cleared(ccp, parse_currency(currency)?)
            .map_err(core_to_py)?;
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
}
