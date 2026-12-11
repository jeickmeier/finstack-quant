//! Python wrappers for XVA types (CVA/DVA/FVA configuration and results).

use crate::bindings::core::currency::extract_currency;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, dates_from_py, dates_to_pylist, py_to_date};
use crate::bindings::json_bridge::{py_to_serde, serde_to_py};
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::core_to_py;
use finstack_quant_margin::xva::types as xva;
use pyo3::prelude::*;
use pyo3::types::PyDict;

use finstack_quant_margin::xva::cva;
use finstack_quant_margin::xva::mva;

use crate::bindings::core::market_data::curves::{PyDiscountCurve, PyHazardCurve};
use crate::bindings::margin::im::{PySimmCalculator, PySimmSensitivities};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "FundingConfig")]
#[pyclass(
    name = "FundingConfig",
    module = "finstack_quant.margin",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyFundingConfig {
    pub(super) inner: xva::FundingConfig,
}

serde_repr!(PyFundingConfig, "FundingConfig");
wire_methods!(
    PyFundingConfig,
    xva::FundingConfig,
    "FundingConfig",
    module = "finstack_quant.margin._xva",
    validate
);
py_getters!(PyFundingConfig("FundingConfig", module = "finstack_quant.margin._xva") |s| {
    funding_spread_bp -> f64 = s.inner.funding_spread_bp;
    funding_benefit_bp -> Option<f64> = s.inner.funding_benefit_bp;
    im_profile -> Option<PyImProfile> = s.inner.im_profile.as_ref().map(|inner| PyImProfile {
        inner: inner.clone(),
    });
    margin_funding_spread -> Option<PyMarginFundingSpread> = s
        .inner
        .margin_funding_spread
        .clone()
        .map(|inner| PyMarginFundingSpread { inner });
});

#[pymethods]
impl PyFundingConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "FundingConfig.__init__")]
    #[new]
    #[pyo3(signature = (
        funding_spread_bp,
        funding_benefit_bp=None,
        im_profile=None,
        margin_funding_spread=None,
    ))]
    fn new(
        funding_spread_bp: f64,
        funding_benefit_bp: Option<f64>,
        im_profile: Option<&PyImProfile>,
        margin_funding_spread: Option<&PyMarginFundingSpread>,
    ) -> PyResult<Self> {
        let inner = xva::FundingConfig {
            funding_spread_bp,
            funding_benefit_bp,
            im_profile: im_profile.map(|p| p.inner.clone()),
            margin_funding_spread: margin_funding_spread.map(|spread| spread.inner.clone()),
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "FundingConfig.effective_benefit_bp")]
    fn effective_benefit_bp(&self) -> f64 {
        self.inner.effective_benefit_bp()
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureDiagnostics")]
#[pyclass(
    name = "ExposureDiagnostics",
    module = "finstack_quant.margin",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyExposureDiagnostics {
    pub(super) inner: xva::ExposureDiagnostics,
}

serde_repr!(PyExposureDiagnostics, "ExposureDiagnostics");
wire_methods!(
    PyExposureDiagnostics,
    xva::ExposureDiagnostics,
    "ExposureDiagnostics",
    module = "finstack_quant.margin._xva"
);
py_getters!(PyExposureDiagnostics("ExposureDiagnostics", module = "finstack_quant.margin._xva") |s| {
    market_roll_failures -> usize = s.inner.market_roll_failures;
    valuation_failures -> usize = s.inner.valuation_failures;
    total_time_points -> usize = s.inner.total_time_points;
});

#[pymethods]
impl PyExposureDiagnostics {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureDiagnostics.__init__")]
    #[new]
    #[pyo3(signature = (market_roll_failures = 0, valuation_failures = 0, total_time_points = 0))]
    fn new(
        market_roll_failures: usize,
        valuation_failures: usize,
        total_time_points: usize,
    ) -> Self {
        Self {
            inner: xva::ExposureDiagnostics {
                market_roll_failures,
                valuation_failures,
                total_time_points,
            },
        }
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile")]
#[pyclass(
    name = "ExposureProfile",
    module = "finstack_quant.margin",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyExposureProfile {
    pub(super) inner: xva::ExposureProfile,
}

impl PyExposureProfile {
    pub(crate) fn from_inner(inner: xva::ExposureProfile) -> Self {
        Self { inner }
    }
}

serde_repr!(PyExposureProfile, "ExposureProfile");
wire_methods!(
    PyExposureProfile,
    xva::ExposureProfile,
    "ExposureProfile",
    module = "finstack_quant.margin._xva",
    validate
);
py_getters!(PyExposureProfile("ExposureProfile", module = "finstack_quant.margin._xva") |s| {
    currency -> String = s.inner.currency.to_string();
    diagnostics -> PyExposureDiagnostics = PyExposureDiagnostics {
        inner: s.inner.diagnostics.clone(),
    };
    times -> Vec<f64> = s.inner.times.clone();
    mtm_values -> Vec<f64> = s.inner.mtm_values.clone();
    epe -> Vec<f64> = s.inner.epe.clone();
    ene -> Vec<f64> = s.inner.ene.clone();
});
py_py_getters!(PyExposureProfile("ExposureProfile", module = "finstack_quant.margin._xva") |s, py, 'py| {
    as_of -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.as_of);
    dates -> PyResult<Vec<Bound<'py, PyAny>>> = dates_to_pylist(py, &s.inner.dates);
});
serde_getters!(
    PyExposureProfile("ExposureProfile", module = "finstack_quant.margin._xva") | s | {
        basis = &s.inner.basis;
    }
);

#[pymethods]
impl PyExposureProfile {
    #[new]
    #[pyo3(signature = (**fields))]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let inner: xva::ExposureProfile =
            crate::bindings::json_bridge::fields_from_py(py, fields, "ExposureProfile")?;
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }

    #[staticmethod]
    #[pyo3(signature = (frame, *, as_of=None, currency=None, basis=None, diagnostics=None, time_col=None))]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.from_dataframe")]
    fn from_dataframe<'py>(
        frame: &Bound<'py, PyAny>,
        as_of: Option<&Bound<'py, PyAny>>,
        currency: Option<&Bound<'py, PyAny>>,
        basis: Option<&Bound<'py, PyAny>>,
        diagnostics: Option<&Bound<'py, PyAny>>,
        time_col: Option<&str>,
    ) -> PyResult<Self> {
        use crate::bindings::dataframe_utils::{
            extract_real_f64, is_dataframe_like, is_pandas_dataframe, materialize_arrow_input,
            table_column_to_pylist,
        };
        let py = frame.py();
        if !is_dataframe_like(frame)? && !frame.hasattr("attrs")? {
            return Err(crate::errors::type_error(
                "expected a pandas DataFrame, Polars DataFrame, or Arrow table",
            ));
        }
        let attrs_meta: Option<Bound<'py, PyDict>> = if frame.hasattr("attrs")? {
            let attributes = frame.getattr("attrs")?;
            match attributes.get_item("finstack_exposure") {
                Ok(metadata) => Some(metadata.cast_into::<PyDict>()?),
                Err(err) if err.is_instance_of::<pyo3::exceptions::PyKeyError>(py) => None,
                Err(err) => return Err(err),
            }
        } else {
            None
        };
        let meta_or = |explicit: Option<&Bound<'py, PyAny>>,
                       key: &str|
         -> PyResult<Option<Bound<'py, PyAny>>> {
            if let Some(value) = explicit {
                return Ok(Some(value.clone()));
            }
            match attrs_meta.as_ref() {
                Some(dict) => dict.get_item(key),
                None => Ok(None),
            }
        };
        let (Some(as_of_obj), Some(currency_obj)) =
            (meta_or(as_of, "as_of")?, meta_or(currency, "currency")?)
        else {
            return Err(crate::errors::value_error(
                "exposure DataFrame has no finstack_exposure metadata; pass as_of=... and currency=...",
            ));
        };
        let as_of = py_to_date(&as_of_obj)?;
        let currency = extract_currency(&currency_obj)?;
        let basis_obj = meta_or(basis, "basis")?.ok_or_else(|| {
            crate::errors::value_error("ExposureProfile: missing required field 'basis'")
        })?;
        let basis: xva::ExposureBasis = py_to_serde(py, &basis_obj, "ExposureBasis")?;
        let diag_obj = meta_or(diagnostics, "diagnostics")?.ok_or_else(|| {
            crate::errors::value_error("ExposureProfile: missing required field 'diagnostics'")
        })?;
        let diagnostics: xva::ExposureDiagnostics =
            crate::bindings::json_bridge::extract_typed_or_serde(
                &diag_obj,
                "ExposureDiagnostics",
                |typed: &PyExposureDiagnostics| typed.inner.clone(),
            )?;

        let frame = &materialize_arrow_input(frame)?;
        let read_floats = |name: &str| -> PyResult<Vec<f64>> {
            let items = table_column_to_pylist(frame, name)?.ok_or_else(|| {
                crate::errors::value_error(format!("exposure DataFrame has no '{name}' column"))
            })?;
            items
                .iter()
                .map(|item| extract_real_f64(item, name))
                .collect()
        };
        let date_items = table_column_to_pylist(frame, "dates")?.ok_or_else(|| {
            crate::errors::value_error("exposure DataFrame has no 'dates' column")
        })?;
        let dates: Vec<finstack_quant_core::dates::Date> =
            date_items.iter().map(py_to_date).collect::<PyResult<_>>()?;
        let mtm_values = read_floats("mtm_values")?;
        let epe = read_floats("epe")?;
        let ene = read_floats("ene")?;
        let time_items: Vec<Bound<'_, PyAny>> = if let Some(col_name) = time_col {
            table_column_to_pylist(frame, col_name)?.ok_or_else(|| {
                crate::errors::key_error(format!("exposure DataFrame has no time_col {col_name:?}"))
            })?
        } else if let Some(time_items) = table_column_to_pylist(frame, "times")? {
            time_items
        } else if is_pandas_dataframe(frame)? {
            frame
                .getattr("index")?
                .call_method0("tolist")?
                .try_iter()?
                .collect::<PyResult<Vec<_>>>()?
        } else {
            return Err(crate::errors::value_error(
                "exposure DataFrame has no 'times' column; pass time_col=... or include a 'times' column",
            ));
        };
        let times: Vec<f64> = time_items
            .iter()
            .map(|item| extract_real_f64(item, "times"))
            .collect::<PyResult<_>>()?;
        let n = times.len();
        if dates.len() != n || mtm_values.len() != n || epe.len() != n || ene.len() != n {
            return Err(crate::errors::value_error(format!(
                "ExposureProfile: column lengths must be equal (dates={}, times={}, mtm={}, epe={}, ene={})",
                dates.len(),
                n,
                mtm_values.len(),
                epe.len(),
                ene.len()
            )));
        }
        let rows: Vec<finstack_quant_margin::table::ExposureRow> = (0..n)
            .map(|i| finstack_quant_margin::table::ExposureRow {
                time: times[i],
                date: dates[i],
                mtm: mtm_values[i],
                epe: epe[i],
                ene: ene[i],
            })
            .collect();
        let inner = xva::ExposureProfile::from_rows(as_of, currency, basis, diagnostics, &rows)
            .map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.__len__")]
    fn __len__(&self) -> usize {
        self.inner.times.len()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.to_pandas")]
    fn to_pandas<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        let table_py = Bound::new(py, PyArrowTable::from_envelope(&table)?)?;
        let frame = PyArrowTable::to_pandas(&table_py, py)?;
        let frame = frame.call_method1("set_index", ("times",))?;
        frame
            .getattr("attrs")?
            .set_item("finstack_exposure", serde_to_py(py, &table.metadata)?)?;
        Ok(frame)
    }
}

impl PyExposureProfile {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyExposureProfile,
    "ExposureProfile",
    module = "finstack_quant.margin._xva",
    custom_pandas
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult")]
#[pyclass(
    name = "XvaResult",
    module = "finstack_quant.margin",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyXvaResult {
    pub(super) inner: xva::XvaResult,
}

serde_repr!(PyXvaResult, "XvaResult");
wire_methods!(
    PyXvaResult,
    xva::XvaResult,
    "XvaResult",
    module = "finstack_quant.margin._xva"
);
py_getters!(PyXvaResult("XvaResult", module = "finstack_quant.margin._xva") |s| {
    cva -> f64 = s.inner.cva;
    dva -> Option<f64> = s.inner.dva;
    fva -> Option<f64> = s.inner.fva;
    mva -> Option<f64> = s.inner.mva;
    mva_detail -> Option<PyMvaResult> = s
        .inner
        .mva_detail
        .clone()
        .map(|inner| PyMvaResult { inner });
    total_xva -> f64 = s.inner.total_xva;
    max_epe -> f64 = s.inner.max_epe;
    effective_epe -> f64 = s.inner.effective_epe;
    epe_profile -> Vec<(f64, f64)> = s.inner.epe_profile.clone();
    ene_profile -> Vec<(f64, f64)> = s.inner.ene_profile.clone();
    effective_epe_profile -> Vec<(f64, f64)> = s.inner.effective_epe_profile.clone();
});
serde_getters!(
    PyXvaResult("XvaResult", module = "finstack_quant.margin._xva") | s | {
        cva_rows = &s.inner.cva_rows;
        dva_rows = &s.inner.dva_rows;
        fva_rows = &s.inner.fva_rows;
        meta = &s.inner.meta;
    }
);

#[pymethods]
impl PyXvaResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.to_profiles_table")]
    fn to_profiles_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_profiles_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

impl PyXvaResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyXvaResult,
    "XvaResult",
    module = "finstack_quant.margin._xva"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImDecayProfile")]
#[pyclass(
    name = "ImDecayProfile",
    module = "finstack_quant.margin",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyImDecayProfile {
    pub(super) inner: mva::ImDecayProfile,
}

wire_methods!(
    PyImDecayProfile,
    mva::ImDecayProfile,
    "ImDecayProfile",
    module = "finstack_quant.margin._xva",
    validate
);

#[pymethods]
impl PyImDecayProfile {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImDecayProfile.constant")]
    #[staticmethod]
    fn constant() -> Self {
        Self {
            inner: mva::ImDecayProfile::Constant,
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImDecayProfile.linear_to_maturity")]
    #[staticmethod]
    fn linear_to_maturity(maturity_years: f64) -> PyResult<Self> {
        let inner = mva::ImDecayProfile::linear_to_maturity(maturity_years).map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImDecayProfile.sqrt_time")]
    #[staticmethod]
    fn sqrt_time(maturity_years: f64) -> PyResult<Self> {
        let inner = mva::ImDecayProfile::sqrt_time(maturity_years).map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImDecayProfile.factor")]
    fn factor(&self, t: f64) -> f64 {
        self.inner.factor(t)
    }
}

crate::bindings::macros::serde_repr!(PyImDecayProfile, "ImDecayProfile", enum_fields);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImProjectionSpec")]
#[pyclass(
    name = "ImProjectionSpec",
    module = "finstack_quant.margin",
    frozen,
    skip_from_py_object
)]
struct PyImProjectionSpec {
    inner: mva::ImProjectionSpec,
}

crate::bindings::macros::serde_repr!(PyImProjectionSpec, "ImProjectionSpec");
crate::bindings::macros::wire_methods!(
    PyImProjectionSpec,
    mva::ImProjectionSpec,
    "ImProjectionSpec",
    module = "finstack_quant.margin._xva"
);

#[pymethods]
impl PyImProjectionSpec {
    #[new]
    #[pyo3(signature = (*, as_of, currency, netting_set, scope_source, dates, decay))]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImProjectionSpec.__init__")]
    fn new(
        as_of: &Bound<'_, PyAny>,
        currency: &Bound<'_, PyAny>,
        netting_set: &super::types::PyNettingSetId,
        scope_source: String,
        dates: Vec<Bound<'_, PyAny>>,
        decay: &PyImDecayProfile,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: mva::ImProjectionSpec {
                as_of: py_to_date(as_of)?,
                currency: extract_currency(currency)?,
                netting_set: netting_set.inner.clone(),
                scope_source,
                dates: dates_from_py(&dates)?,
                decay: decay.inner.clone(),
            },
        })
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "MarginFundingSpread")]
#[pyclass(
    name = "MarginFundingSpread",
    module = "finstack_quant.margin",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
struct PyMarginFundingSpread {
    inner: mva::MarginFundingSpread,
}

crate::bindings::macros::serde_repr!(PyMarginFundingSpread, "MarginFundingSpread");
crate::bindings::macros::wire_methods!(
    PyMarginFundingSpread,
    mva::MarginFundingSpread,
    "MarginFundingSpread",
    module = "finstack_quant.margin._xva"
);

#[pymethods]
impl PyMarginFundingSpread {
    #[staticmethod]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "MarginFundingSpread.flat")]
    fn flat(spread_bp: f64) -> Self {
        Self {
            inner: mva::MarginFundingSpread::Flat { spread_bp },
        }
    }

    #[staticmethod]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "MarginFundingSpread.dated")]
    fn dated(knots: &Bound<'_, PyAny>) -> PyResult<Self> {
        let knots = super::frame::dated_pairs_from_series_or_list(knots)?;
        Ok(Self {
            inner: mva::MarginFundingSpread::Dated { knots },
        })
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImProfile")]
#[pyclass(
    name = "ImProfile",
    module = "finstack_quant.margin",
    skip_from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyImProfile {
    pub(super) inner: mva::ImProfile,
}

serde_repr!(PyImProfile, "ImProfile");
wire_methods!(
    PyImProfile,
    mva::ImProfile,
    "ImProfile",
    module = "finstack_quant.margin._xva",
    validate
);
py_getters!(PyImProfile("ImProfile", module = "finstack_quant.margin._xva") |s| {
    currency -> String = s.inner.currency.to_string();
    times -> Vec<f64> = s.inner.times();
    im_values -> Vec<f64> = s.inner.im_values.clone();
});
py_py_getters!(PyImProfile("ImProfile", module = "finstack_quant.margin._xva") |s, py, 'py| {
    as_of -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.as_of);
    dates -> PyResult<Vec<Bound<'py, PyAny>>> = dates_to_pylist(py, &s.inner.dates);
});
serde_getters!(
    PyImProfile("ImProfile", module = "finstack_quant.margin._xva") | s | {
        basis = &s.inner.basis;
    }
);

#[pymethods]
impl PyImProfile {
    #[new]
    #[pyo3(signature = (*, as_of, currency, netting_set, source_id, dates, im_values))]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImProfile.__init__")]
    fn new(
        as_of: &Bound<'_, PyAny>,
        currency: &Bound<'_, PyAny>,
        netting_set: &super::types::PyNettingSetId,
        source_id: String,
        dates: Vec<Bound<'_, PyAny>>,
        im_values: Vec<f64>,
    ) -> PyResult<Self> {
        let inner = mva::ImProfile {
            as_of: py_to_date(as_of)?,
            currency: extract_currency(currency)?,
            basis: mva::ImProjectionBasis::External {
                source_id,
                netting_set: netting_set.inner.clone(),
            },
            dates: dates_from_py(&dates)?,
            im_values,
        };
        inner.validate().map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImProfile.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }

    fn __len__(&self) -> usize {
        self.inner.dates.len()
    }
}

impl PyImProfile {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyImProfile,
    "ImProfile",
    module = "finstack_quant.margin._xva",
    index = "times"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "MvaResult")]
#[pyclass(
    name = "MvaResult",
    module = "finstack_quant.margin",
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyMvaResult {
    pub(super) inner: mva::MvaResult,
}

wire_methods!(
    PyMvaResult,
    mva::MvaResult,
    "MvaResult",
    module = "finstack_quant.margin._xva"
);
py_getters!(PyMvaResult("MvaResult", module = "finstack_quant.margin._xva") |s| {
    mva -> f64 = s.inner.mva;
    average_im -> f64 = s.inner.average_im;
    im_profile -> PyImProfile = PyImProfile {
        inner: s.inner.im_profile.clone(),
    };
});
serde_getters!(
    PyMvaResult("MvaResult", module = "finstack_quant.margin._xva") | s | {
        intervals = &s.inner.intervals;
    }
);

impl PyMvaResult {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

crate::bindings::macros::serde_repr!(PyMvaResult, "MvaResult");
tabular_methods!(
    PyMvaResult,
    "MvaResult",
    module = "finstack_quant.margin._xva"
);

#[pyfunction]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "im_profile_from_simm")]
fn im_profile_from_simm(
    py: Python<'_>,
    calculator: &PySimmCalculator,
    sensitivities: &PySimmSensitivities,
    spec: &PyImProjectionSpec,
) -> PyResult<PyImProfile> {
    let inner = py
        .detach(|| mva::im_profile_from_simm(&calculator.inner, &sensitivities.inner, &spec.inner))
        .map_err(core_to_py)?;
    Ok(PyImProfile { inner })
}

#[pyfunction]
#[pyo3(signature = (im_profile, funding_spread, discount_curve, own_survival))]
#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "compute_mva")]
fn compute_mva(
    py: Python<'_>,
    im_profile: &PyImProfile,
    funding_spread: &PyMarginFundingSpread,
    discount_curve: &PyDiscountCurve,
    own_survival: Option<&PyHazardCurve>,
) -> PyResult<PyMvaResult> {
    let inner = py
        .detach(|| {
            mva::compute_mva(
                &im_profile.inner,
                &funding_spread.inner,
                &discount_curve.inner,
                own_survival.map(|curve| curve.inner.as_ref()),
            )
        })
        .map_err(core_to_py)?;
    Ok(PyMvaResult { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "compute_bilateral_xva")]
#[pyfunction]
#[pyo3(signature = (
    exposure_profile,
    counterparty_hazard_curve,
    own_hazard_curve,
    discount_curve,
    counterparty_recovery_rate,
    own_recovery_rate,
    funding=None,
))]
fn compute_bilateral_xva(
    exposure_profile: PyRef<'_, PyExposureProfile>,
    counterparty_hazard_curve: &PyHazardCurve,
    own_hazard_curve: &PyHazardCurve,
    discount_curve: &PyDiscountCurve,
    counterparty_recovery_rate: f64,
    own_recovery_rate: f64,
    funding: Option<&PyFundingConfig>,
) -> PyResult<PyXvaResult> {
    let py = exposure_profile.py();
    let exposure_profile = &exposure_profile.inner;
    let inner = py
        .detach(|| {
            cva::compute_bilateral_xva(
                exposure_profile,
                counterparty_hazard_curve.inner.as_ref(),
                own_hazard_curve.inner.as_ref(),
                &discount_curve.inner,
                counterparty_recovery_rate,
                own_recovery_rate,
                funding.map(|f| &f.inner),
            )
        })
        .map_err(core_to_py)?;
    Ok(PyXvaResult { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "compute_cva")]
#[pyfunction]
#[pyo3(signature = (exposure_profile, counterparty_hazard_curve, discount_curve, recovery_rate))]
fn compute_cva(
    exposure_profile: PyRef<'_, PyExposureProfile>,
    counterparty_hazard_curve: &PyHazardCurve,
    discount_curve: &PyDiscountCurve,
    recovery_rate: f64,
) -> PyResult<PyXvaResult> {
    let py = exposure_profile.py();
    let exposure_profile = &exposure_profile.inner;
    let inner = py
        .detach(|| {
            cva::compute_cva(
                exposure_profile,
                counterparty_hazard_curve.inner.as_ref(),
                &discount_curve.inner,
                recovery_rate,
            )
        })
        .map_err(core_to_py)?;
    Ok(PyXvaResult { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "compute_dva")]
#[pyfunction]
#[pyo3(signature = (exposure_profile, own_hazard_curve, discount_curve, own_recovery_rate))]
fn compute_dva(
    exposure_profile: PyRef<'_, PyExposureProfile>,
    own_hazard_curve: &PyHazardCurve,
    discount_curve: &PyDiscountCurve,
    own_recovery_rate: f64,
) -> PyResult<f64> {
    let py = exposure_profile.py();
    let exposure_profile = &exposure_profile.inner;
    py.detach(|| {
        cva::compute_dva(
            exposure_profile,
            own_hazard_curve.inner.as_ref(),
            &discount_curve.inner,
            own_recovery_rate,
        )
    })
    .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "compute_fva")]
#[pyfunction]
#[pyo3(signature = (exposure_profile, discount_curve, funding_spread_bp, funding_benefit_bp))]
fn compute_fva(
    exposure_profile: PyRef<'_, PyExposureProfile>,
    discount_curve: &PyDiscountCurve,
    funding_spread_bp: f64,
    funding_benefit_bp: f64,
) -> PyResult<f64> {
    let py = exposure_profile.py();
    let exposure_profile = &exposure_profile.inner;
    py.detach(|| {
        cva::compute_fva(
            exposure_profile,
            &discount_curve.inner,
            funding_spread_bp,
            funding_benefit_bp,
        )
    })
    .map_err(core_to_py)
}

/// Register XVA classes.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyFundingConfig>()?;
    m.add_class::<PyExposureDiagnostics>()?;
    m.add_class::<PyExposureProfile>()?;
    m.add_class::<PyXvaResult>()?;
    m.add_class::<PyImDecayProfile>()?;
    m.add_class::<PyImProjectionSpec>()?;
    m.add_class::<PyMarginFundingSpread>()?;
    m.add_class::<PyImProfile>()?;
    m.add_class::<PyMvaResult>()?;
    m.add_function(pyo3::wrap_pyfunction!(im_profile_from_simm, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(compute_mva, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(compute_bilateral_xva, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(compute_cva, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(compute_dva, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(compute_fva, m)?)?;
    Ok(())
}
