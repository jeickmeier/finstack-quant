//! Covenant forecasting: `CovenantForecastConfig`, `CovenantForecast`,
//! `FutureBreach`, `BatchCovenantForecast`, and DataFrame-backed
//! `forecast_covenant` / `forecast_breaches`.

use super::engine::{PyCovenantEngine, extract_metric_frame};
use super::spec::{PyCovenantSpec, opt_covenant_value_to_py, opt_covenant_values_to_py};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::is_bool_scalar;
use crate::bindings::date_utils::{date_to_py, dates_to_pylist, opt_date_to_py, py_to_date};
use crate::bindings::extract::{label, parse_label};
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods,
    wire_methods,
};
use crate::errors::{core_to_py, type_error, value_error};
use finstack_quant_covenants::{
    BatchCovenantForecast, CovenantForecast, CovenantForecastConfig, CovenantScope,
    DatedMetricSeries, ForecastMode, FutureBreach,
};
use pyo3::prelude::*;
use pyo3::types::PyInt;

/// Read a date-indexed metrics frame as a Rust `DatedMetricSeries`.
fn metric_series(
    frame: &Bound<'_, PyAny>,
    date_col: Option<&str>,
    is_actual_col: Option<&str>,
) -> PyResult<DatedMetricSeries> {
    DatedMetricSeries::new(extract_metric_frame(frame, date_col, is_actual_col)?)
        .map_err(core_to_py)
}

/// Extract an explicit `u64` seed, rejecting `bool`, floats, and out-of-range ints.
fn extract_seed_u64(obj: &Bound<'_, PyAny>) -> PyResult<u64> {
    if is_bool_scalar(obj) || !obj.is_instance_of::<PyInt>() {
        return Err(type_error("seed must be an int"));
    }
    obj.extract::<u64>()
        .map_err(|_| value_error("seed must be between 0 and 2**64 - 1"))
}

fn opt_labels_vec<T: serde::Serialize>(values: &[Option<T>]) -> PyResult<Vec<Option<String>>> {
    values
        .iter()
        .map(|item| item.as_ref().map(label).transpose())
        .collect()
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "CovenantForecastConfig")]
#[pyclass(
    name = "CovenantForecastConfig",
    module = "finstack_quant.covenants",
    frozen,
    eq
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
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "CovenantForecastConfig.deterministic")]
    #[staticmethod]
    #[pyo3(text_signature = "(scope)")]
    fn deterministic(scope: &str) -> PyResult<Self> {
        let scope = parse_label::<CovenantScope>(scope, "scope")?;
        Ok(Self::from_inner(CovenantForecastConfig::deterministic(
            scope,
        )))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "CovenantForecastConfig.analytic")]
    #[staticmethod]
    #[pyo3(
        signature = (scope, volatility, reference_date, breach_probability_cutoff),
        text_signature = "(scope, volatility, reference_date, breach_probability_cutoff)"
    )]
    fn analytic(
        scope: &str,
        volatility: f64,
        reference_date: &Bound<'_, PyAny>,
        breach_probability_cutoff: f64,
    ) -> PyResult<Self> {
        let scope = parse_label::<CovenantScope>(scope, "scope")?;
        let mode = ForecastMode::Analytic {
            volatility,
            reference_date: py_to_date(reference_date)?,
        };
        CovenantForecastConfig::new(scope, mode, Some(breach_probability_cutoff))
            .map(Self::from_inner)
            .map_err(core_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "CovenantForecastConfig.monte_carlo")]
    #[staticmethod]
    #[pyo3(
        signature = (scope, volatility, reference_date, num_paths, seed, antithetic, breach_probability_cutoff),
        text_signature = "(scope, volatility, reference_date, num_paths, seed, antithetic, breach_probability_cutoff)"
    )]
    fn monte_carlo(
        scope: &str,
        volatility: f64,
        reference_date: &Bound<'_, PyAny>,
        num_paths: usize,
        seed: &Bound<'_, PyAny>,
        antithetic: bool,
        breach_probability_cutoff: f64,
    ) -> PyResult<Self> {
        let scope = parse_label::<CovenantScope>(scope, "scope")?;
        let mode = ForecastMode::MonteCarlo {
            volatility,
            reference_date: py_to_date(reference_date)?,
            num_paths,
            seed: extract_seed_u64(seed)?,
            antithetic,
        };
        CovenantForecastConfig::new(scope, mode, Some(breach_probability_cutoff))
            .map(Self::from_inner)
            .map_err(core_to_py)
    }
}

serde_repr!(PyCovenantForecastConfig, "CovenantForecastConfig");

wire_methods!(
    PyCovenantForecastConfig,
    CovenantForecastConfig,
    "CovenantForecastConfig",
    module = "finstack_quant.covenants._forecast",
    rust_json
);
py_getters!(PyCovenantForecastConfig("CovenantForecastConfig", module = "finstack_quant.covenants._forecast") |s| {
    scope -> PyResult<String> = label(&s.inner.scope);
    mode_kind -> &'static str = s.inner.mode.kind();
    breach_probability_cutoff -> Option<f64> = s.inner.breach_probability_cutoff;
});
py_py_getters!(PyCovenantForecastConfig("CovenantForecastConfig", module = "finstack_quant.covenants._forecast") |s, py, 'py| {
    reference_date -> PyResult<Option<Bound<'py, PyAny>>> =
        opt_date_to_py(py, s.inner.mode.reference_date());
});
serde_getters!(
    PyCovenantForecastConfig(
        "CovenantForecastConfig",
        module = "finstack_quant.covenants._forecast"
    ) | s
        | {
            mode = &s.inner.mode;
        }
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "CovenantForecast")]
#[pyclass(
    name = "CovenantForecast",
    module = "finstack_quant.covenants",
    frozen,
    eq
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

plot_accessor!(
    PyCovenantForecast,
    "CovenantForecast",
    module = "finstack_quant.covenants._forecast"
);

wire_methods!(
    PyCovenantForecast,
    CovenantForecast,
    "CovenantForecast",
    module = "finstack_quant.covenants._forecast",
    rust_json
);
py_getters!(PyCovenantForecast("CovenantForecast", module = "finstack_quant.covenants._forecast") |s| {
    covenant_id -> &str = &s.inner.covenant_id;
    covenant_description -> &str = &s.inner.covenant_description;
    effective_descriptions -> Vec<String> = s.inner.effective_descriptions.clone();
    comparator -> PyResult<Option<String>> = s.inner.comparator.as_ref().map(label).transpose();
    resolved_config -> PyCovenantForecastConfig =
        PyCovenantForecastConfig::from_inner(s.inner.resolved_config.clone());
    outcomes -> PyResult<Vec<String>> = s.inner.outcomes.iter().map(label).collect();
    threshold_sources -> PyResult<Vec<Option<String>>> = opt_labels_vec(&s.inner.threshold_sources);
    headroom -> Vec<Option<f64>> = s.inner.headroom.clone();
    headroom_overflow -> PyResult<Vec<Option<String>>> = opt_labels_vec(&s.inner.headroom_overflow);
    indeterminate_reasons -> PyResult<Vec<Option<String>>> = opt_labels_vec(&s.inner.indeterminate_reasons);
    missing_metrics -> Vec<Option<String>> = s.inner.missing_metrics.clone();
    breach_probability -> Vec<Option<f64>> = s.inner.breach_probability.clone();
    breach_probability_stderr -> Vec<Option<f64>> = s.inner.breach_probability_stderr.clone();
    sampling_endpoint_flags -> PyResult<Vec<Option<String>>> = opt_labels_vec(&s.inner.sampling_endpoint_flags);
    min_headroom_value -> Option<f64> = s.inner.min_headroom_value;
});
py_py_getters!(PyCovenantForecast("CovenantForecast", module = "finstack_quant.covenants._forecast") |s, py, 'py| {
    test_dates -> PyResult<Vec<Bound<'py, PyAny>>> = dates_to_pylist(py, &s.inner.test_dates);
    projected_values -> PyResult<Vec<Option<Bound<'py, PyAny>>>> =
        opt_covenant_values_to_py(py, &s.inner.projected_values);
    thresholds -> PyResult<Vec<Option<Bound<'py, PyAny>>>> =
        opt_covenant_values_to_py(py, &s.inner.thresholds);
    headroom_raw -> PyResult<Vec<Option<Bound<'py, PyAny>>>> =
        opt_covenant_values_to_py(py, &s.inner.headroom_raw);
    first_breach_date -> PyResult<Option<Bound<'py, PyAny>>> =
        opt_date_to_py(py, s.inner.first_breach_date);
    min_headroom_date -> PyResult<Option<Bound<'py, PyAny>>> =
        opt_date_to_py(py, s.inner.min_headroom_date);
    min_headroom_raw_date -> PyResult<Option<Bound<'py, PyAny>>> =
        opt_date_to_py(py, s.inner.min_headroom_raw_date);
    min_headroom_raw_value -> PyResult<Option<Bound<'py, PyAny>>> =
        opt_covenant_value_to_py(py, s.inner.min_headroom_raw_value);
});
serde_getters!(
    PyCovenantForecast(
        "CovenantForecast",
        module = "finstack_quant.covenants._forecast"
    ) | s
        | {
            sampling_meta = &s.inner.sampling_meta;
        }
);
serde_repr!(PyCovenantForecast, "CovenantForecast");

#[pymethods]
impl PyCovenantForecast {
    fn __len__(&self) -> usize {
        self.inner.test_dates.len()
    }
}

tabular_methods!(
    PyCovenantForecast,
    "CovenantForecast",
    module = "finstack_quant.covenants._forecast",
    table = to_table
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "FutureBreach")]
#[pyclass(name = "FutureBreach", module = "finstack_quant.covenants", frozen, eq)]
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
    module = "finstack_quant.covenants._forecast",
    rust_json
);
py_getters!(PyFutureBreach("FutureBreach", module = "finstack_quant.covenants._forecast") |s| {
    covenant_id -> &str = &s.inner.covenant_id;
    covenant_description -> &str = &s.inner.covenant_description;
    outcome -> PyResult<String> = label(&s.inner.outcome);
    threshold_source -> PyResult<String> = label(&s.inner.threshold_source);
    headroom -> Option<f64> = s.inner.headroom;
    headroom_overflow -> PyResult<Option<String>> = s.inner.headroom_overflow.as_ref().map(label).transpose();
    indeterminate_reason -> PyResult<Option<String>> = s.inner.indeterminate_reason.as_ref().map(label).transpose();
    breach_probability -> Option<f64> = s.inner.breach_probability;
    breach_probability_stderr -> Option<f64> = s.inner.breach_probability_stderr;
    sampling_endpoint_flag -> PyResult<Option<String>> = s.inner.sampling_endpoint_flag.as_ref().map(label).transpose();
    inclusion_reasons -> PyResult<Vec<String>> = s.inner.inclusion_reasons.iter().map(label).collect();
});
py_py_getters!(PyFutureBreach("FutureBreach", module = "finstack_quant.covenants._forecast") |s, py, 'py| {
    breach_date -> PyResult<Bound<'py, PyAny>> = date_to_py(py, s.inner.breach_date);
    projected_value -> PyResult<Option<Bound<'py, PyAny>>> =
        opt_covenant_value_to_py(py, s.inner.projected_value);
    threshold -> PyResult<Bound<'py, PyAny>> =
        super::spec::covenant_value_to_py(py, s.inner.threshold);
    headroom_raw -> PyResult<Option<Bound<'py, PyAny>>> =
        opt_covenant_value_to_py(py, s.inner.headroom_raw);
});
serde_repr!(PyFutureBreach, "FutureBreach");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "BatchCovenantForecast")]
#[pyclass(
    name = "BatchCovenantForecast",
    module = "finstack_quant.covenants",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub(crate) struct PyBatchCovenantForecast {
    pub(crate) inner: BatchCovenantForecast,
}

impl PyBatchCovenantForecast {
    pub(crate) fn from_inner(inner: BatchCovenantForecast) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyBatchCovenantForecast,
    BatchCovenantForecast,
    "BatchCovenantForecast",
    module = "finstack_quant.covenants._forecast",
    rust_json
);
py_getters!(PyBatchCovenantForecast("BatchCovenantForecast", module = "finstack_quant.covenants._forecast") |s| {
    config -> PyCovenantForecastConfig =
        PyCovenantForecastConfig::from_inner(s.inner.config.clone());
    breaches -> Vec<PyFutureBreach> = s
        .inner
        .breaches
        .iter()
        .cloned()
        .map(PyFutureBreach::from_inner)
        .collect();
});
py_py_getters!(PyBatchCovenantForecast("BatchCovenantForecast", module = "finstack_quant.covenants._forecast") |s, py, 'py| {
    test_dates -> PyResult<Vec<Bound<'py, PyAny>>> = dates_to_pylist(py, &s.inner.test_dates);
});
serde_getters!(
    PyBatchCovenantForecast(
        "BatchCovenantForecast",
        module = "finstack_quant.covenants._forecast"
    ) | s
        | {
            sampling_meta = &s.inner.sampling_meta;
            coverage = &s.inner.coverage;
        }
);
serde_repr!(PyBatchCovenantForecast, "BatchCovenantForecast");

#[pymethods]
impl PyBatchCovenantForecast {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "BatchCovenantForecast.coverage_table")]
    #[pyo3(text_signature = "($self)")]
    fn coverage_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.coverage_table().map_err(core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyBatchCovenantForecast,
    "BatchCovenantForecast",
    module = "finstack_quant.covenants._forecast",
    table = to_table
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "forecast_covenant")]
#[pyfunction]
#[pyo3(
    signature = (spec, metrics, config, *, date_col=None, is_actual_col=None),
    text_signature = "(spec, metrics, config, *, date_col=None, is_actual_col=None)"
)]
pub(crate) fn forecast_covenant(
    py: Python<'_>,
    spec: PyRef<'_, PyCovenantSpec>,
    metrics: &Bound<'_, PyAny>,
    config: PyRef<'_, PyCovenantForecastConfig>,
    date_col: Option<&str>,
    is_actual_col: Option<&str>,
) -> PyResult<PyCovenantForecast> {
    let series = metric_series(metrics, date_col, is_actual_col)?;
    let config = config.inner.clone();
    let spec = spec.inner.clone();
    py.detach(|| {
        finstack_quant_covenants::forecast_covenant(&spec, &series, config)
            .map(PyCovenantForecast::from_inner)
            .map_err(core_to_py)
    })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.covenants._forecast", "forecast_breaches")]
#[pyfunction]
#[pyo3(
    signature = (engine, metrics, config, *, date_col=None, is_actual_col=None),
    text_signature = "(engine, metrics, config, *, date_col=None, is_actual_col=None)"
)]
pub(crate) fn forecast_breaches(
    py: Python<'_>,
    engine: PyRef<'_, PyCovenantEngine>,
    metrics: &Bound<'_, PyAny>,
    config: PyRef<'_, PyCovenantForecastConfig>,
    date_col: Option<&str>,
    is_actual_col: Option<&str>,
) -> PyResult<PyBatchCovenantForecast> {
    let series = metric_series(metrics, date_col, is_actual_col)?;
    let config = config.inner.clone();
    let engine = engine.inner.clone();
    py.detach(|| {
        finstack_quant_covenants::forecast_breaches(&engine, &series, config)
            .map(PyBatchCovenantForecast::from_inner)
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
