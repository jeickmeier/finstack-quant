//! Python bindings for direct initial-margin calculators.
//!
//! These bindings expose the explicit calculator helper methods that do not
//! require a Python representation of the Rust `Marginable` trait.

use super::calculators::PyImResult;
use super::frame::sensitivity_rows;
use super::im_curvature::PySimmCurvatureSensitivity;
use super::types::{PyEligibleCollateralSchedule, extract_asset_class};
use crate::bindings::core::config::PyFinstackConfig;
use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::py_to_date;
use crate::bindings::extract::parse_label;
use crate::bindings::macros::{py_getters, tabular_methods, wire_methods};
use crate::errors::core_to_py;
use finstack_quant_margin as fm;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities")]
#[pyclass(
    name = "SimmSensitivities",
    module = "finstack_quant.margin",
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PySimmSensitivities {
    pub(crate) inner: fm::types::SimmSensitivities,
}

wire_methods!(
    PySimmSensitivities,
    fm::types::SimmSensitivities,
    "SimmSensitivities",
    module = "finstack_quant.margin._im",
    rust_json
);
py_getters!(PySimmSensitivities("SimmSensitivities", module = "finstack_quant.margin._im") |s| {
    base_currency -> String = s.inner.base_currency.to_string();
});

#[pymethods]
impl PySimmSensitivities {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.__init__")]
    #[new]
    #[pyo3(signature = (base_currency))]
    fn new(base_currency: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            inner: fm::types::SimmSensitivities::new(extract_currency(base_currency)?),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.from_dataframe")]
    #[staticmethod]
    #[pyo3(signature = (frame, base_currency))]
    fn from_dataframe(
        frame: &Bound<'_, PyAny>,
        base_currency: &Bound<'_, PyAny>,
    ) -> PyResult<Self> {
        let inner = fm::types::SimmSensitivities::from_rows(
            extract_currency(base_currency)?,
            &sensitivity_rows(frame)?,
        )
        .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.add_ir_delta")]
    #[pyo3(signature = (currency, tenor, amount))]
    fn add_ir_delta(
        &mut self,
        currency: &Bound<'_, PyAny>,
        tenor: &str,
        amount: f64,
    ) -> PyResult<()> {
        self.inner
            .add_ir_delta(extract_currency(currency)?, tenor, amount);
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.add_ir_vega")]
    #[pyo3(signature = (currency, tenor, amount))]
    fn add_ir_vega(
        &mut self,
        currency: &Bound<'_, PyAny>,
        tenor: &str,
        amount: f64,
    ) -> PyResult<()> {
        self.inner
            .add_ir_vega(extract_currency(currency)?, tenor, amount);
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.add_credit_qualifying_delta")]
    #[pyo3(signature = (sector, name, tenor, amount))]
    fn add_credit_qualifying_delta(
        &mut self,
        sector: &str,
        name: &str,
        tenor: &str,
        amount: f64,
    ) -> PyResult<()> {
        self.inner
            .add_credit_qualifying_delta(parse_label(sector, "sector")?, name, tenor, amount);
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.add_credit_qualifying_vega")]
    #[pyo3(signature = (sector, name, tenor, amount))]
    fn add_credit_qualifying_vega(
        &mut self,
        sector: &str,
        name: &str,
        tenor: &str,
        amount: f64,
    ) -> PyResult<()> {
        self.inner
            .add_credit_qualifying_vega(parse_label(sector, "sector")?, name, tenor, amount);
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.add_credit_non_qualifying_delta")]
    #[pyo3(signature = (name, tenor, amount))]
    fn add_credit_non_qualifying_delta(&mut self, name: &str, tenor: &str, amount: f64) {
        self.inner
            .add_credit_non_qualifying_delta(name, tenor, amount);
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.add_credit_non_qualifying_vega")]
    #[pyo3(signature = (name, tenor, amount))]
    fn add_credit_non_qualifying_vega(&mut self, name: &str, tenor: &str, amount: f64) {
        self.inner
            .add_credit_non_qualifying_vega(name, tenor, amount);
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.add_equity_delta")]
    #[pyo3(signature = (underlier, amount))]
    fn add_equity_delta(&mut self, underlier: &str, amount: f64) {
        self.inner.add_equity_delta(underlier, amount);
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.add_equity_vega")]
    #[pyo3(signature = (underlier, amount))]
    fn add_equity_vega(&mut self, underlier: &str, amount: f64) {
        self.inner.add_equity_vega(underlier, amount);
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.add_fx_delta")]
    #[pyo3(signature = (currency, amount))]
    fn add_fx_delta(&mut self, currency: &Bound<'_, PyAny>, amount: f64) -> PyResult<()> {
        self.inner.add_fx_delta(extract_currency(currency)?, amount);
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.add_fx_vega")]
    #[pyo3(signature = (ccy1, ccy2, amount))]
    fn add_fx_vega(
        &mut self,
        ccy1: &Bound<'_, PyAny>,
        ccy2: &Bound<'_, PyAny>,
        amount: f64,
    ) -> PyResult<()> {
        self.inner
            .add_fx_vega(extract_currency(ccy1)?, extract_currency(ccy2)?, amount);
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.add_commodity_delta")]
    #[pyo3(signature = (bucket, amount))]
    fn add_commodity_delta(&mut self, bucket: &str, amount: f64) {
        self.inner.add_commodity_delta(bucket, amount);
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.add_commodity_vega")]
    #[pyo3(signature = (bucket, amount))]
    fn add_commodity_vega(&mut self, bucket: &str, amount: f64) {
        self.inner.add_commodity_vega(bucket, amount);
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.add_curvature")]
    #[pyo3(signature = (sensitivity))]
    fn add_curvature(&mut self, sensitivity: &PySimmCurvatureSensitivity) {
        self.inner.add_curvature(sensitivity.inner.clone());
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.merge")]
    fn merge(&mut self, other: &PySimmSensitivities) -> PyResult<()> {
        self.inner.merge(&other.inner).map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.scaled")]
    fn scaled(&self, factor: f64) -> Self {
        Self {
            inner: self.inner.scaled(factor),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.scaled_to_currency")]
    #[pyo3(signature = (target_currency, fx_rate))]
    fn scaled_to_currency(
        &self,
        target_currency: &Bound<'_, PyAny>,
        fx_rate: f64,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: self
                .inner
                .scaled_to_currency(extract_currency(target_currency)?, fx_rate),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.total_ir_delta")]
    fn total_ir_delta(&self) -> f64 {
        self.inner.total_ir_delta()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.total_equity_delta")]
    fn total_equity_delta(&self) -> f64 {
        self.inner.total_equity_delta()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmSensitivities.is_empty")]
    fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    fn __repr__(&self) -> String {
        let s = &self.inner;
        format!(
            "SimmSensitivities(base_currency={}, ir_delta={}, ir_vega={}, credit_qualifying={}, \
             credit_non_qualifying={}, equity={}, fx={}, commodity={}, curvature={})",
            s.base_currency,
            s.ir_delta.len(),
            s.ir_vega.len(),
            s.credit_qualifying_delta.len() + s.credit_qualifying_vega.len(),
            s.credit_non_qualifying_delta.len() + s.credit_non_qualifying_vega.len(),
            s.equity_delta.len() + s.equity_vega.len(),
            s.fx_delta.len() + s.fx_vega.len(),
            s.commodity_delta.len() + s.commodity_vega.len(),
            s.curvature.len(),
        )
    }
}

impl PySimmSensitivities {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PySimmSensitivities,
    "SimmSensitivities",
    module = "finstack_quant.margin._im"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmCalculator")]
#[pyclass(
    name = "SimmCalculator",
    module = "finstack_quant.margin",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PySimmCalculator {
    pub(super) inner: fm::calculators::im::SimmCalculator,
}

py_getters!(PySimmCalculator("SimmCalculator", module = "finstack_quant.margin._im") |s| {
    version -> &'static str = s.inner.version().as_str();
    mpor_days -> u32 = s.inner.mpor_days();
});

#[pymethods]
impl PySimmCalculator {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmCalculator.__init__")]
    #[new]
    #[pyo3(signature = (version = None, mpor_days = None))]
    fn new(version: Option<&str>, mpor_days: Option<u32>) -> PyResult<Self> {
        let version = match version {
            Some(version) => parse_label(version, "version")?,
            None => fm::SimmVersion::default(),
        };
        let mut inner = fm::calculators::im::SimmCalculator::new(version).map_err(core_to_py)?;
        if let Some(days) = mpor_days {
            inner = inner.with_mpor(days);
        }
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmCalculator.from_finstack_config")]
    #[staticmethod]
    #[pyo3(signature = (version, config))]
    fn from_finstack_config(version: &str, config: PyRef<'_, PyFinstackConfig>) -> PyResult<Self> {
        let inner = fm::calculators::im::SimmCalculator::from_finstack_config(
            parse_label(version, "version")?,
            &config.inner,
        )
        .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    fn __repr__(&self) -> String {
        format!(
            "SimmCalculator(version={:?}, mpor_days={})",
            self.inner.version().as_str(),
            self.inner.mpor_days()
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "SimmCalculator.calculate_from_sensitivities")]
    #[pyo3(signature = (sensitivities, currency, as_of))]
    fn calculate_from_sensitivities(
        &self,
        py: Python<'_>,
        sensitivities: &PySimmSensitivities,
        currency: &Bound<'_, PyAny>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PyImResult> {
        let ccy = extract_currency(currency)?;
        let as_of = py_to_date(as_of)?;
        let inner = py
            .detach(|| {
                self.inner
                    .calculate_from_sensitivities(&sensitivities.inner, ccy, as_of)
            })
            .map_err(core_to_py)?;
        Ok(PyImResult::from_inner(inner))
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "ScheduleImCalculator")]
#[pyclass(
    name = "ScheduleImCalculator",
    module = "finstack_quant.margin",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyScheduleImCalculator {
    inner: fm::calculators::im::schedule::ScheduleImCalculator,
}

py_getters!(PyScheduleImCalculator("ScheduleImCalculator", module = "finstack_quant.margin._im") |s| {
    mpor_days -> u32 = s.inner.mpor_days;
});

#[pymethods]
impl PyScheduleImCalculator {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "ScheduleImCalculator.from_registry_id")]
    #[staticmethod]
    fn from_registry_id(schedule_id: &str) -> PyResult<Self> {
        Ok(Self {
            inner: fm::calculators::im::schedule::ScheduleImCalculator::from_registry_id(
                schedule_id,
            )
            .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "ScheduleImCalculator.from_finstack_config")]
    #[staticmethod]
    #[pyo3(signature = (config))]
    fn from_finstack_config(config: PyRef<'_, PyFinstackConfig>) -> PyResult<Self> {
        Ok(Self {
            inner: fm::calculators::im::schedule::ScheduleImCalculator::from_finstack_config(
                &config.inner,
            )
            .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "ScheduleImCalculator.rate")]
    fn rate(&self, asset_class: &str, maturity_years: f64) -> PyResult<f64> {
        self.inner
            .rate(parse_label(asset_class, "asset_class")?, maturity_years)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "ScheduleImCalculator.calculate_for_notional")]
    #[pyo3(signature = (notional, currency, asset_class, maturity_years, as_of))]
    fn calculate_for_notional(
        &self,
        notional: f64,
        currency: &Bound<'_, PyAny>,
        asset_class: &str,
        maturity_years: f64,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PyImResult> {
        let ccy = extract_currency(currency)?;
        let as_of = py_to_date(as_of)?;
        let asset_class = parse_label(asset_class, "asset_class")?;
        Ok(PyImResult::from_inner(
            self.inner
                .calculate_for_notional(
                    finstack_quant_core::money::Money::new(notional, ccy).map_err(core_to_py)?,
                    asset_class,
                    maturity_years,
                    as_of,
                )
                .map_err(core_to_py)?,
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "ScheduleImCalculator.calculate_netting_set_with_ngr")]
    #[pyo3(signature = (positions, currency, as_of))]
    fn calculate_netting_set_with_ngr(
        &self,
        py: Python<'_>,
        positions: Vec<(f64, f64, String, f64)>,
        currency: &Bound<'_, PyAny>,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<Option<PyImResult>> {
        let ccy = extract_currency(currency)?;
        let as_of = py_to_date(as_of)?;
        let money_positions: Vec<_> = positions
            .into_iter()
            .map(|(mtm, notional, asset_class, maturity)| {
                Ok((
                    finstack_quant_core::money::Money::new(mtm, ccy).map_err(core_to_py)?,
                    finstack_quant_core::money::Money::new(notional, ccy).map_err(core_to_py)?,
                    parse_label(&asset_class, "asset_class")?,
                    maturity,
                ))
            })
            .collect::<PyResult<_>>()?;
        Ok(py
            .detach(|| {
                self.inner
                    .calculate_netting_set_with_ngr(&money_positions, as_of)
            })
            .map_err(core_to_py)?
            .map(PyImResult::from_inner))
    }

    fn __repr__(&self) -> String {
        format!(
            "ScheduleImCalculator(default_asset_class={:?}, default_maturity_years={}, mpor_days={})",
            self.inner.default_asset_class.as_str(),
            self.inner.default_maturity_years,
            self.inner.mpor_days
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "HaircutImCalculator")]
#[pyclass(
    name = "HaircutImCalculator",
    module = "finstack_quant.margin",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyHaircutImCalculator {
    inner: fm::calculators::im::HaircutImCalculator,
}

py_getters!(PyHaircutImCalculator("HaircutImCalculator", module = "finstack_quant.margin._im") |s| {
    eligible_collateral -> PyEligibleCollateralSchedule = PyEligibleCollateralSchedule {
        inner: s.inner.eligible_collateral().clone(),
    };
    mpor_days -> u32 = s.inner.mpor_days();
});

#[pymethods]
impl PyHaircutImCalculator {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "HaircutImCalculator.from_schedule")]
    #[staticmethod]
    fn from_schedule(schedule: &PyEligibleCollateralSchedule) -> Self {
        Self {
            inner: fm::calculators::im::HaircutImCalculator::from_schedule(schedule.inner.clone()),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "HaircutImCalculator.with_collateral_terms")]
    #[pyo3(signature = (remaining_years, rating=None))]
    fn with_collateral_terms(&self, remaining_years: f64, rating: Option<&str>) -> PyResult<Self> {
        let rating = rating.map(str::parse).transpose().map_err(core_to_py)?;
        Ok(Self {
            inner: self
                .inner
                .clone()
                .with_collateral_terms(remaining_years, rating)
                .map_err(core_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "HaircutImCalculator.haircut_for")]
    fn haircut_for(&self, asset_class: &Bound<'_, PyAny>) -> PyResult<f64> {
        self.inner
            .haircut_for(&extract_asset_class(asset_class)?)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._im", "HaircutImCalculator.calculate_for_collateral")]
    #[pyo3(signature = (collateral_value, currency, asset_class, currency_mismatch, as_of))]
    fn calculate_for_collateral(
        &self,
        collateral_value: f64,
        currency: &Bound<'_, PyAny>,
        asset_class: &Bound<'_, PyAny>,
        currency_mismatch: bool,
        as_of: &Bound<'_, PyAny>,
    ) -> PyResult<PyImResult> {
        let ccy = extract_currency(currency)?;
        let as_of = py_to_date(as_of)?;
        Ok(PyImResult::from_inner(
            self.inner
                .calculate_for_collateral(
                    finstack_quant_core::money::Money::new(collateral_value, ccy)
                        .map_err(core_to_py)?,
                    &extract_asset_class(asset_class)?,
                    currency_mismatch,
                    as_of,
                )
                .map_err(core_to_py)?,
        ))
    }

    fn __repr__(&self) -> String {
        format!(
            "HaircutImCalculator(default_asset_class={}, posted_collateral_currency={}, eligible={}, mpor_days={})",
            self.inner.default_asset_class(),
            self.inner
                .posted_collateral_currency()
                .map_or("None".to_string(), |c| format!("{c:?}")),
            self.inner.eligible_collateral().eligible.len(),
            self.inner.mpor_days()
        )
    }
}

/// Register direct IM calculator bindings.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PySimmCurvatureSensitivity>()?;
    m.add_class::<PySimmSensitivities>()?;
    m.add_class::<PySimmCalculator>()?;
    m.add_class::<PyScheduleImCalculator>()?;
    m.add_class::<PyHaircutImCalculator>()?;
    Ok(())
}
