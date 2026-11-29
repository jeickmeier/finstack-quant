//! Python wrappers for XVA types (CVA/DVA/FVA configuration and results).

use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, dates_from_py, py_to_date};
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::{py_getters, tabular_methods, wire_methods};
use crate::bindings::module_utils::parse_currency;
use crate::bindings::table_builders::TableBuilder;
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
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyFundingConfig {
    pub(super) inner: xva::FundingConfig,
}

wire_methods!(
    PyFundingConfig,
    xva::FundingConfig,
    "FundingConfig",
    module = "finstack_quant.margin._xva",
    validate
);
py_getters!(PyFundingConfig |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "FundingConfig.funding_spread_bp")]
    funding_spread_bp -> f64 = s.inner.funding_spread_bp;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "FundingConfig.funding_benefit_bp")]
    funding_benefit_bp -> Option<f64> = s.inner.funding_benefit_bp;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "FundingConfig.im_profile")]
    im_profile -> Option<PyImProfile> = s.inner.im_profile.as_ref().map(|inner| PyImProfile {
        inner: inner.clone(),
    });
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "FundingConfig.margin_funding_spread")]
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

    fn __repr__(&self) -> String {
        format!(
            "FundingConfig(funding_spread_bp={}, funding_benefit_bp={}, margin_funding_spread={:?}, im_profile={})",
            self.inner.funding_spread_bp,
            self.inner
                .funding_benefit_bp
                .map_or("None".to_string(), |v| v.to_string()),
            self.inner.margin_funding_spread,
            if self.inner.im_profile.is_some() {
                "ImProfile(...)"
            } else {
                "None"
            },
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureDiagnostics")]
#[pyclass(
    name = "ExposureDiagnostics",
    module = "finstack_quant.margin",
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyExposureDiagnostics {
    pub(super) inner: xva::ExposureDiagnostics,
}

wire_methods!(
    PyExposureDiagnostics,
    xva::ExposureDiagnostics,
    "ExposureDiagnostics",
    module = "finstack_quant.margin._xva"
);
py_getters!(PyExposureDiagnostics |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureDiagnostics.market_roll_failures")]
    market_roll_failures -> usize = s.inner.market_roll_failures;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureDiagnostics.valuation_failures")]
    valuation_failures -> usize = s.inner.valuation_failures;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureDiagnostics.total_time_points")]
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

    fn __repr__(&self) -> String {
        format!(
            "ExposureDiagnostics(market_roll_failures={}, valuation_failures={}, points={})",
            self.inner.market_roll_failures,
            self.inner.valuation_failures,
            self.inner.total_time_points
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile")]
#[pyclass(
    name = "ExposureProfile",
    module = "finstack_quant.margin",
    skip_from_py_object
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

wire_methods!(
    PyExposureProfile,
    xva::ExposureProfile,
    "ExposureProfile",
    module = "finstack_quant.margin._xva",
    validate
);
py_getters!(PyExposureProfile |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.currency")]
    currency -> String = s.inner.currency.to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.diagnostics")]
    diagnostics -> PyExposureDiagnostics = PyExposureDiagnostics {
        inner: s.inner.diagnostics.clone(),
    };
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.times")]
    times -> Vec<f64> = s.inner.times.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.mtm_values")]
    mtm_values -> Vec<f64> = s.inner.mtm_values.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.epe")]
    epe -> Vec<f64> = s.inner.epe.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.ene")]
    ene -> Vec<f64> = s.inner.ene.clone();
});

#[pymethods]
impl PyExposureProfile {
    #[new]
    #[pyo3(signature = (**fields))]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.__init__")]
    fn new(py: Python<'_>, fields: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let fields = fields.map_or_else(|| Ok(PyDict::new(py)), |fields| fields.copy())?;
        if let Some(diagnostics) = fields.get_item("diagnostics")?
            && let Ok(diagnostics) = diagnostics.cast::<PyExposureDiagnostics>()
        {
            fields.set_item("diagnostics", serde_to_py(py, &diagnostics.borrow().inner)?)?;
        }
        let inner: xva::ExposureProfile =
            crate::bindings::module_utils::fields_from_py(py, Some(&fields), "ExposureProfile")?;
        inner.validate().map_err(core_to_py)?;
        Ok(Self::from_inner(inner))
    }

    #[staticmethod]
    #[pyo3(signature = (frame, *, as_of=None, currency=None, basis=None, diagnostics=None, time_col=None))]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.from_dataframe")]
    fn from_dataframe(
        frame: &Bound<'_, PyAny>,
        as_of: Option<&Bound<'_, PyAny>>,
        currency: Option<&str>,
        basis: Option<&Bound<'_, PyAny>>,
        diagnostics: Option<&Bound<'_, PyAny>>,
        time_col: Option<&str>,
    ) -> PyResult<Self> {
        use crate::bindings::dataframe_utils::{
            is_dataframe_like, is_pandas_dataframe, materialize_arrow_input, table_column_to_pylist,
        };
        let py = frame.py();
        if !is_dataframe_like(frame)? && !frame.hasattr("attrs")? {
            return Err(crate::errors::type_error(
                "expected a pandas DataFrame, Polars DataFrame, or Arrow table",
            ));
        }
        let fields = if frame.hasattr("attrs")? {
            let attributes = frame.getattr("attrs")?;
            if let Ok(metadata) = attributes.get_item("finstack_exposure") {
                metadata.cast::<PyDict>()?.copy()?
            } else {
                PyDict::new(py)
            }
        } else {
            PyDict::new(py)
        };
        if let Some(as_of) = as_of {
            fields.set_item(
                "as_of",
                crate::bindings::date_utils::extract_date_iso(as_of)?,
            )?;
        }
        if let Some(currency) = currency {
            fields.set_item("currency", currency)?;
        }
        if let Some(basis) = basis {
            fields.set_item("basis", basis)?;
        }
        if let Some(diagnostics) = diagnostics {
            fields.set_item("diagnostics", diagnostics)?;
        }
        if fields.get_item("as_of")?.is_none() || fields.get_item("currency")?.is_none() {
            return Err(crate::errors::value_error(
                "exposure DataFrame has no finstack_exposure metadata; pass as_of=... and currency=...",
            ));
        }
        let frame = &materialize_arrow_input(frame)?;
        let date_items = table_column_to_pylist(frame, "dates")?.ok_or_else(|| {
            crate::errors::value_error("exposure DataFrame has no 'dates' column")
        })?;
        let iso_dates: Vec<String> = date_items
            .iter()
            .map(crate::bindings::date_utils::extract_date_iso)
            .collect::<PyResult<_>>()?;
        fields.set_item("dates", iso_dates)?;
        for name in ["mtm_values", "epe", "ene"] {
            let col_items = table_column_to_pylist(frame, name)?.ok_or_else(|| {
                crate::errors::value_error(format!("exposure DataFrame has no '{name}' column"))
            })?;
            fields.set_item(name, col_items)?;
        }
        if let Some(col_name) = time_col {
            let time_items = table_column_to_pylist(frame, col_name)?.ok_or_else(|| {
                crate::errors::key_error(format!("exposure DataFrame has no time_col {col_name:?}"))
            })?;
            fields.set_item("times", time_items)?;
        } else if let Some(time_items) = table_column_to_pylist(frame, "times")? {
            fields.set_item("times", time_items)?;
        } else if is_pandas_dataframe(frame)? {
            fields.set_item("times", frame.getattr("index")?.call_method0("tolist")?)?;
        } else {
            return Err(crate::errors::value_error(
                "exposure DataFrame has no 'times' column; pass time_col=... or include a 'times' column",
            ));
        }
        Self::new(py, Some(&fields))
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.as_of")]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::date_utils::date_to_py(py, self.inner.as_of)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.basis")]
    fn basis<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.basis)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ExposureProfile.dates")]
    fn dates<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        self.inner
            .dates
            .iter()
            .map(|&date| crate::bindings::date_utils::date_to_py(py, date))
            .collect()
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
        let table_py = Bound::new(py, self.to_arrow_table()?)?;
        let frame = PyArrowTable::to_pandas(&table_py, py)?;
        let frame = frame.call_method1("set_index", ("times",))?;
        let metadata = PyDict::new(py);
        metadata.set_item("as_of", self.inner.as_of.to_string())?;
        metadata.set_item("currency", self.currency())?;
        metadata.set_item("basis", self.basis(py)?)?;
        metadata.set_item("diagnostics", serde_to_py(py, &self.inner.diagnostics)?)?;
        frame
            .getattr("attrs")?
            .set_item("finstack_exposure", metadata)?;
        Ok(frame)
    }

    fn __repr__(&self) -> String {
        format!(
            "ExposureProfile(as_of={}, currency={}, points={})",
            self.inner.as_of,
            self.inner.currency,
            self.inner.times.len()
        )
    }
}

impl PyExposureProfile {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        TableBuilder::new()
            .f64("times", self.inner.times.clone())?
            .date("dates", &self.inner.dates)?
            .f64("mtm_values", self.inner.mtm_values.clone())?
            .f64("epe", self.inner.epe.clone())?
            .f64("ene", self.inner.ene.clone())?
            .build()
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
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyXvaResult {
    pub(super) inner: xva::XvaResult,
}

wire_methods!(
    PyXvaResult,
    xva::XvaResult,
    "XvaResult",
    module = "finstack_quant.margin._xva"
);
py_getters!(PyXvaResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.cva")]
    cva -> f64 = s.inner.cva;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.dva")]
    dva -> Option<f64> = s.inner.dva;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.fva")]
    fva -> Option<f64> = s.inner.fva;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.mva")]
    mva -> Option<f64> = s.inner.mva;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.mva_detail")]
    mva_detail -> Option<PyMvaResult> = s
        .inner
        .mva_detail
        .clone()
        .map(|inner| PyMvaResult { inner });
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.total_xva")]
    total_xva -> f64 = s.inner.total_xva;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.max_epe")]
    max_epe -> f64 = s.inner.max_epe;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.effective_epe")]
    effective_epe -> f64 = s.inner.effective_epe;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.epe_profile")]
    epe_profile -> Vec<(f64, f64)> = s.inner.epe_profile.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.ene_profile")]
    ene_profile -> Vec<(f64, f64)> = s.inner.ene_profile.clone();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.effective_epe_profile")]
    effective_epe_profile -> Vec<(f64, f64)> = s.inner.effective_epe_profile.clone();
});

#[pymethods]
impl PyXvaResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.cva_rows")]
    #[getter]
    fn cva_rows<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.cva_rows)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.dva_rows")]
    #[getter]
    fn dva_rows<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.dva_rows)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.fva_rows")]
    #[getter]
    fn fva_rows<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.fva_rows)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.meta")]
    #[getter]
    fn meta<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.meta)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "XvaResult.to_profiles_table")]
    fn to_profiles_table(&self) -> PyResult<PyArrowTable> {
        let (times, epe_vals): (Vec<f64>, Vec<f64>) =
            self.inner.epe_profile.iter().copied().unzip();
        let (_, ene_vals): (Vec<f64>, Vec<f64>) = self.inner.ene_profile.iter().copied().unzip();
        let (_, eff_epe_vals): (Vec<f64>, Vec<f64>) =
            self.inner.effective_epe_profile.iter().copied().unzip();

        TableBuilder::new()
            .f64("times", times)?
            .f64("epe", epe_vals)?
            .f64("ene", ene_vals)?
            .f64("effective_epe", eff_epe_vals)?
            .build()
    }

    fn __repr__(&self) -> String {
        fn opt(value: Option<f64>) -> String {
            value.map_or("None".to_string(), |v| format!("{v:.4}"))
        }
        format!(
            "XvaResult(cva={:.4}, dva={}, fva={}, mva={}, total_xva={:.4}, max_epe={:.2})",
            self.inner.cva,
            opt(self.inner.dva),
            opt(self.inner.fva),
            opt(self.inner.mva),
            self.inner.total_xva,
            self.inner.max_epe
        )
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
    skip_from_py_object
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

    fn __repr__(&self) -> String {
        match &self.inner {
            mva::ImDecayProfile::Constant => "ImDecayProfile(constant)".to_string(),
            mva::ImDecayProfile::LinearToMaturity { maturity_years } => {
                format!("ImDecayProfile(linear_to_maturity, maturity_years={maturity_years})")
            }
            mva::ImDecayProfile::SqrtTime { maturity_years } => {
                format!("ImDecayProfile(sqrt_time, maturity_years={maturity_years})")
            }
        }
    }
}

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
        currency: &str,
        netting_set: &super::types::PyNettingSetId,
        scope_source: String,
        dates: Vec<Bound<'_, PyAny>>,
        decay: &PyImDecayProfile,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: mva::ImProjectionSpec {
                as_of: py_to_date(as_of)?,
                currency: parse_currency(currency)?,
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
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyImProfile {
    pub(super) inner: mva::ImProfile,
}

wire_methods!(
    PyImProfile,
    mva::ImProfile,
    "ImProfile",
    module = "finstack_quant.margin._xva",
    validate
);
py_getters!(PyImProfile |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImProfile.currency")]
    currency -> String = s.inner.currency.to_string();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImProfile.times")]
    times -> Vec<f64> = s.inner.times();
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImProfile.im_values")]
    im_values -> Vec<f64> = s.inner.im_values.clone();
});

#[pymethods]
impl PyImProfile {
    #[new]
    #[pyo3(signature = (*, as_of, currency, netting_set, source_id, dates, im_values))]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImProfile.__init__")]
    fn new(
        as_of: &Bound<'_, PyAny>,
        currency: &str,
        netting_set: &super::types::PyNettingSetId,
        source_id: String,
        dates: Vec<Bound<'_, PyAny>>,
        im_values: Vec<f64>,
    ) -> PyResult<Self> {
        let inner = mva::ImProfile {
            as_of: py_to_date(as_of)?,
            currency: parse_currency(currency)?,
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

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImProfile.as_of")]
    fn as_of<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        date_to_py(py, self.inner.as_of)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImProfile.basis")]
    fn basis<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.basis)
    }

    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "ImProfile.dates")]
    fn dates<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        self.inner
            .dates
            .iter()
            .map(|&date| date_to_py(py, date))
            .collect()
    }

    fn __len__(&self) -> usize {
        self.inner.dates.len()
    }

    fn __repr__(&self) -> String {
        format!("ImProfile(points={})", self.inner.dates.len())
    }
}

impl PyImProfile {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        TableBuilder::new()
            .f64("times", self.inner.times())?
            .date("date", &self.inner.dates)?
            .f64("im", self.inner.im_values.clone())?
            .build()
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
py_getters!(PyMvaResult |s| {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "MvaResult.mva")]
    mva -> f64 = s.inner.mva;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "MvaResult.average_im")]
    average_im -> f64 = s.inner.average_im;
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "MvaResult.im_profile")]
    im_profile -> PyImProfile = PyImProfile {
        inner: s.inner.im_profile.clone(),
    };
});

#[pymethods]
impl PyMvaResult {
    #[getter]
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.margin._xva", "MvaResult.intervals")]
    fn intervals<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &self.inner.intervals)
    }
}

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
    Ok(())
}
