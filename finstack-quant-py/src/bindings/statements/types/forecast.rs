//! Forecast method and forecast specification Python bindings.

use crate::bindings::extract::parse_label;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::macros::wire_methods;
use crate::bindings::pydoc::pydoc;
use crate::errors::statements_to_py;
use indexmap::IndexMap;
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastMethod")]
#[pyclass(
    name = "ForecastMethod",
    module = "finstack_quant.statements",
    frozen,
    eq,
    hash,
    skip_from_py_object
)]
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct PyForecastMethod {
    pub(crate) inner: finstack_quant_statements::types::ForecastMethod,
}

crate::bindings::macros::label_enum!(
    PyForecastMethod,
    finstack_quant_statements::types::ForecastMethod,
    "ForecastMethod",
    module = "finstack_quant.statements._types.forecast",
    variants = static_methods,
    label = |inner| crate::bindings::extract::label(inner),
    repr = |inner, _variant| Ok(format!("ForecastMethod({:?})", crate::bindings::extract::label(inner)?)),
    {
        forward_fill => ForwardFill,
        growth_pct => GrowthPct,
        curve_pct => CurvePct,
        normal => Normal,
        log_normal => LogNormal,
        override_ as "override" => Override,
        time_series => TimeSeries,
        seasonal => Seasonal,
        fade_to_target => FadeToTarget,
        mean_reverting => MeanReverting,
        bootstrap => Bootstrap,
    }
);

#[pymethods]
impl PyForecastMethod {
    #[doc = pydoc!("finstack_quant.statements._types.forecast", "ForecastMethod.kind")]
    #[getter]
    fn kind(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner)
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec")]
#[pyclass(
    name = "ForecastSpec",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyForecastSpec {
    pub(crate) inner: finstack_quant_statements::types::ForecastSpec,
}

impl PyForecastSpec {
    fn wrap(inner: finstack_quant_statements::types::ForecastSpec) -> Self {
        Self { inner }
    }
}

wire_methods!(
    PyForecastSpec,
    finstack_quant_statements::types::ForecastSpec,
    "ForecastSpec",
    module = "finstack_quant.statements._types.forecast"
);

#[pymethods]
impl PyForecastSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec.__init__")]
    #[new]
    #[pyo3(signature = (method, params=None), text_signature = "(method, params=None)")]
    fn new(
        py: Python<'_>,
        method: PyRef<'_, PyForecastMethod>,
        params: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let params = parse_params(py, params)?;
        let inner =
            finstack_quant_statements::types::ForecastSpec::from_params(method.inner, params)
                .map_err(statements_to_py)?;
        inner.validate().map_err(statements_to_py)?;
        Ok(Self { inner })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec.forward_fill")]
    #[staticmethod]
    fn forward_fill() -> Self {
        Self::wrap(finstack_quant_statements::types::ForecastSpec::forward_fill())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec.growth")]
    #[staticmethod]
    fn growth(rate: f64) -> Self {
        Self::wrap(finstack_quant_statements::types::ForecastSpec::growth(rate))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec.curve")]
    #[staticmethod]
    fn curve(curve: Vec<f64>) -> Self {
        Self::wrap(finstack_quant_statements::types::ForecastSpec::curve(curve))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec.normal")]
    #[staticmethod]
    fn normal(mean: f64, std_dev: f64, seed: u64) -> Self {
        Self::wrap(finstack_quant_statements::types::ForecastSpec::normal(
            mean, std_dev, seed,
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec.log_normal")]
    #[staticmethod]
    fn log_normal(mean: f64, std_dev: f64, seed: u64) -> Self {
        Self::wrap(finstack_quant_statements::types::ForecastSpec::log_normal(
            mean, std_dev, seed,
        ))
    }

    #[doc = pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec.overrides")]
    #[staticmethod]
    #[pyo3(text_signature = "(overrides)")]
    fn overrides(overrides: &Bound<'_, PyAny>) -> PyResult<Self> {
        let pairs = super::super::extract_scalar_series(overrides)?;
        let map: IndexMap<finstack_quant_core::dates::PeriodId, f64> = pairs.into_iter().collect();
        Ok(Self::wrap(
            finstack_quant_statements::types::ForecastSpec::overrides(map),
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec.seasonal")]
    #[staticmethod]
    #[pyo3(signature = (historical, season_length, mode), text_signature = "(historical, season_length, mode)")]
    fn seasonal(historical: Vec<f64>, season_length: usize, mode: &str) -> PyResult<Self> {
        let mode = parse_label(mode, "seasonal mode")?;
        Ok(Self::wrap(
            finstack_quant_statements::types::ForecastSpec::seasonal(
                historical,
                season_length,
                mode,
            ),
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec.time_series")]
    #[staticmethod]
    fn time_series(historical: Vec<f64>, method: &str) -> PyResult<Self> {
        Ok(Self::wrap(
            finstack_quant_statements::types::ForecastSpec::time_series(
                historical,
                parse_label(method, "forecast method")?,
            ),
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec.fade_to_target")]
    #[staticmethod]
    fn fade_to_target(target: f64, shape: &str) -> PyResult<Self> {
        Ok(Self::wrap(
            finstack_quant_statements::types::ForecastSpec::fade_to_target(
                target,
                parse_label(shape, "forecast shape")?,
            ),
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec.mean_reverting")]
    #[staticmethod]
    fn mean_reverting(long_run_mean: f64, reversion_speed: f64, std_dev: f64, seed: u64) -> Self {
        Self::wrap(
            finstack_quant_statements::types::ForecastSpec::mean_reverting(
                long_run_mean,
                reversion_speed,
                std_dev,
                seed,
            ),
        )
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec.bootstrap")]
    #[staticmethod]
    fn bootstrap(historical: Vec<f64>, mode: &str, seed: u64) -> PyResult<Self> {
        Ok(Self::wrap(
            finstack_quant_statements::types::ForecastSpec::bootstrap(
                historical,
                parse_label(mode, "forecast mode")?,
                seed,
            ),
        ))
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec.method")]
    #[getter]
    fn method(&self) -> PyForecastMethod {
        PyForecastMethod {
            inner: self.inner.method(),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._types.forecast", "ForecastSpec.params")]
    #[getter]
    fn params<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        serde_to_py(py, &python_params(&self.inner))
    }

    fn __repr__(&self) -> PyResult<String> {
        let params = serde_json::Value::Object(python_params(&self.inner).into_iter().collect());
        Ok(format!(
            "ForecastSpec(method={:?}, params={})",
            crate::bindings::extract::label(&self.inner.method())?,
            super::super::python_literal(&params)
        ))
    }
}

/// A forecast's parameters as Python reads them: the wire object with the
/// seed as an integer.
fn python_params(
    spec: &finstack_quant_statements::types::ForecastSpec,
) -> IndexMap<String, serde_json::Value> {
    let mut params = spec.params();
    if let Some(seed) = params.get_mut("seed")
        && let Some(exact) = seed.as_str().and_then(|text| text.parse::<u64>().ok())
    {
        *seed = serde_json::Value::from(exact);
    }
    params
}

/// Parse the ``params`` argument of ``ForecastSpec`` from a dict, a JSON
/// object string, or ``None``.
fn parse_params(
    py: Python<'_>,
    params: Option<&Bound<'_, PyAny>>,
) -> PyResult<IndexMap<String, serde_json::Value>> {
    let Some(params) = params else {
        return Ok(IndexMap::new());
    };
    let value = crate::bindings::module_utils::py_to_json_value(py, params, "forecast params")?;
    match value {
        serde_json::Value::Object(map) => Ok(map
            .into_iter()
            .map(|(key, value)| {
                // A Python seed is an int; the wire form is its decimal text.
                let value = match (key.as_str(), value.as_u64()) {
                    ("seed", Some(seed)) => serde_json::Value::String(seed.to_string()),
                    _ => value,
                };
                (key, value)
            })
            .collect()),
        other => Err(crate::errors::value_error(format!(
            "forecast params must be a dict, got {other}"
        ))),
    }
}
