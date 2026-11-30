//! Covenant forecasting: `CovenantForecastConfig`, `CovenantForecast`,
//! `FutureBreach` and the DataFrame-backed `forecast_covenant` /
//! `forecast_breaches` entry points.
//!
//! A date-indexed `pandas.DataFrame` is read into the Rust
//! `DatedMetricSeries`, which owns the period mapping (every date is a daily
//! period ending on itself), ordering and duplicate-date checks, so no
//! statement model is needed.

use super::engine::{PyCovenantEngine, extract_metric_frame};
use super::spec::PyCovenantSpec;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::date_utils::{date_to_py, dates_to_pylist, py_to_date};
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::core_to_py;
use finstack_quant_covenants::{
    CovenantForecast, CovenantForecastConfig, DatedMetricSeries, FutureBreach,
};
use pyo3::prelude::*;

/// Read a date-indexed metrics frame as a Rust `DatedMetricSeries`.
///
/// Each frame row is one forecast period on its index date. Rows carry no
/// period start, so Rust requires `reference_date` for stochastic forecasts.
fn metric_series(frame: &Bound<'_, PyAny>, date_col: Option<&str>) -> PyResult<DatedMetricSeries> {
    DatedMetricSeries::new(extract_metric_frame(frame, date_col)?).map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "CovenantForecastConfig")]
#[pyclass(
    name = "CovenantForecastConfig",
    module = "finstack_quant.covenants",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenantForecastConfig {
    pub(crate) inner: CovenantForecastConfig,
}

impl PyCovenantForecastConfig {
    pub(crate) fn from_inner(inner: CovenantForecastConfig) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyCovenantForecastConfig {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "CovenantForecastConfig.__init__")]
    #[new]
    #[pyo3(
        signature = (stochastic=None, num_paths=None, volatility=None, random_seed=None, antithetic=None, reference_date=None, breach_probability_threshold=None),
        text_signature = "(stochastic=None, num_paths=None, volatility=None, random_seed=None, antithetic=None, reference_date=None, breach_probability_threshold=None)"
    )]
    fn new(
        stochastic: Option<bool>,
        num_paths: Option<usize>,
        volatility: Option<f64>,
        random_seed: Option<u64>,
        antithetic: Option<bool>,
        reference_date: Option<&Bound<'_, PyAny>>,
        breach_probability_threshold: Option<f64>,
    ) -> PyResult<Self> {
        let defaults = CovenantForecastConfig::default();
        let reference_date = reference_date.map(py_to_date).transpose()?;
        Ok(Self::from_inner(CovenantForecastConfig {
            stochastic: stochastic.unwrap_or(defaults.stochastic),
            num_paths: num_paths.unwrap_or(defaults.num_paths),
            volatility: volatility.or(defaults.volatility),
            random_seed: random_seed.or(defaults.random_seed),
            antithetic: antithetic.unwrap_or(defaults.antithetic),
            reference_date: reference_date.or(defaults.reference_date),
            breach_probability_threshold: breach_probability_threshold
                .unwrap_or(defaults.breach_probability_threshold),
            ..defaults
        }))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "CovenantForecastConfig.with_scope")]
    #[pyo3(text_signature = "(scope)")]
    fn with_scope(&self, scope: &str) -> PyResult<Self> {
        Ok(Self::from_inner(self.inner.clone().with_scope(
            crate::bindings::extract::parse_label::<finstack_quant_covenants::CovenantScope>(
                scope, "scope",
            )?,
        )))
    }
}

serde_repr!(PyCovenantForecastConfig, "CovenantForecastConfig");

wire_methods!(
    PyCovenantForecastConfig,
    CovenantForecastConfig,
    "CovenantForecastConfig",
    module = "finstack_quant.covenants._forecast"
);
py_getters!(PyCovenantForecastConfig("CovenantForecastConfig", module = "finstack_quant.covenants._forecast") |s| {
    scope -> PyResult<String> = crate::bindings::extract::label(&s.inner.scope);
    stochastic -> bool = s.inner.stochastic;
    num_paths -> usize = s.inner.num_paths;
    volatility -> Option<f64> = s.inner.volatility;
    random_seed -> Option<u64> = s.inner.random_seed;
    antithetic -> bool = s.inner.antithetic;
    breach_probability_threshold -> f64 = s.inner.breach_probability_threshold;
});
py_py_getters!(PyCovenantForecastConfig("CovenantForecastConfig", module = "finstack_quant.covenants._forecast") |s, py, 'py| {
    reference_date -> PyResult<Option<Bound<'py, PyAny>>> = s
        .inner
        .reference_date
        .map(|date| date_to_py(py, date))
        .transpose();
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "CovenantForecast")]
#[pyclass(
    name = "CovenantForecast",
    module = "finstack_quant.covenants",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyCovenantForecast {
    pub(crate) inner: CovenantForecast,
}

impl PyCovenantForecast {
    pub(crate) fn from_inner(inner: CovenantForecast) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyCovenantForecast,
    CovenantForecast,
    "CovenantForecast",
    module = "finstack_quant.covenants._forecast"
);
py_getters!(PyCovenantForecast("CovenantForecast", module = "finstack_quant.covenants._forecast") |s| {
    covenant_id -> &str = &s.inner.covenant_id;
    covenant_description -> &str = &s.inner.covenant_description;
    comparator -> PyResult<String> = crate::bindings::extract::label(&s.inner.comparator);
    projected_values -> Vec<Option<f64>> = s.inner.projected_values.clone();
    thresholds -> Vec<f64> = s.inner.thresholds.clone();
    headroom -> Vec<Option<f64>> = s.inner.headroom.clone();
    headroom_raw -> Vec<Option<f64>> = s.inner.headroom_raw.clone();
    breach_probability -> Vec<f64> = s.inner.breach_probability.clone();
    breach_probability_stderr -> Vec<f64> = s.inner.breach_probability_stderr.clone();
    min_headroom_value -> Option<f64> = s.inner.min_headroom_value;
});
py_py_getters!(PyCovenantForecast("CovenantForecast", module = "finstack_quant.covenants._forecast") |s, py, 'py| {
    test_dates -> PyResult<Vec<Bound<'py, PyAny>>> = dates_to_pylist(py, &s.inner.test_dates);
    first_breach_date -> PyResult<Option<Bound<'py, PyAny>>> = s
        .inner
        .first_breach_date
        .map(|date| date_to_py(py, date))
        .transpose();
    min_headroom_date -> PyResult<Option<Bound<'py, PyAny>>> = s
        .inner
        .min_headroom_date
        .map(|date| date_to_py(py, date))
        .transpose();
});
serde_repr!(PyCovenantForecast, "CovenantForecast");

#[pymethods]
impl PyCovenantForecast {
    fn __len__(&self) -> usize {
        self.inner.test_dates.len()
    }
}

impl PyCovenantForecast {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyCovenantForecast,
    "CovenantForecast",
    module = "finstack_quant.covenants._forecast"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "FutureBreach")]
#[pyclass(
    name = "FutureBreach",
    module = "finstack_quant.covenants",
    frozen,
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyFutureBreach {
    pub(crate) inner: FutureBreach,
}

impl PyFutureBreach {
    pub(crate) fn from_inner(inner: FutureBreach) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyFutureBreach,
    FutureBreach,
    "FutureBreach",
    module = "finstack_quant.covenants._forecast"
);
py_getters!(PyFutureBreach("FutureBreach", module = "finstack_quant.covenants._forecast") |s| {
    covenant_id -> &str = &s.inner.covenant_id;
    covenant_description -> &str = &s.inner.covenant_description;
    projected_value -> Option<f64> = s.inner.projected_value;
    threshold -> f64 = s.inner.threshold;
    headroom -> Option<f64> = s.inner.headroom;
    headroom_raw -> Option<f64> = s.inner.headroom_raw;
    breach_probability -> f64 = s.inner.breach_probability;
});
py_py_getters!(PyFutureBreach("FutureBreach", module = "finstack_quant.covenants._forecast") |s, py, 'py| {
    breach_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.breach_date);
});
serde_repr!(PyFutureBreach, "FutureBreach");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "forecast_covenant")]
#[pyfunction]
#[pyo3(signature = (spec, metrics, config=None, *, date_col=None), text_signature = "(spec, metrics, config=None, *, date_col=None)")]
pub(crate) fn forecast_covenant(
    py: Python<'_>,
    spec: PyRef<'_, PyCovenantSpec>,
    metrics: &Bound<'_, PyAny>,
    config: Option<PyRef<'_, PyCovenantForecastConfig>>,
    date_col: Option<&str>,
) -> PyResult<PyCovenantForecast> {
    let series = metric_series(metrics, date_col)?;
    let config = config.map_or_else(CovenantForecastConfig::default, |c| c.inner.clone());
    let spec = spec.inner.clone();
    py.detach(|| {
        finstack_quant_covenants::forecast_covenant(&spec, &series, config)
            .map(PyCovenantForecast::from_inner)
            .map_err(core_to_py)
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "forecast_breaches")]
#[pyfunction]
#[pyo3(signature = (engine, metrics, config=None, *, date_col=None), text_signature = "(engine, metrics, config=None, *, date_col=None)")]
pub(crate) fn forecast_breaches(
    py: Python<'_>,
    engine: PyRef<'_, PyCovenantEngine>,
    metrics: &Bound<'_, PyAny>,
    config: Option<PyRef<'_, PyCovenantForecastConfig>>,
    date_col: Option<&str>,
) -> PyResult<Vec<PyFutureBreach>> {
    let series = metric_series(metrics, date_col)?;
    let config = config.map_or_else(CovenantForecastConfig::default, |c| c.inner.clone());
    let engine = engine.inner.clone();
    py.detach(|| {
        finstack_quant_covenants::forecast_breaches(&engine, &series, config)
            .map(|breaches| {
                breaches
                    .into_iter()
                    .map(PyFutureBreach::from_inner)
                    .collect()
            })
            .map_err(core_to_py)
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "breaches_table")]
#[pyfunction]
#[pyo3(text_signature = "(breaches)")]
pub(crate) fn breaches_table(breaches: Vec<PyRef<'_, PyFutureBreach>>) -> PyResult<PyArrowTable> {
    let table =
        FutureBreach::to_table(breaches.iter().map(|breach| &breach.inner)).map_err(core_to_py)?;
    PyArrowTable::from_envelope(&table)
}
