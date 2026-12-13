//! Sensitivity, variance, and scenario-set configuration Python bindings.

use crate::bindings::extract::{label, parse_label};
use crate::bindings::macros::{py_getters, serde_getters, serde_repr, wire_methods};
use crate::bindings::statements::types::PyForecastSpec;
use crate::bindings::statements::{extract_amount_or_scalar, parse_period_id};
use finstack_quant_statements_analytics::analysis::{
    MarketRateShock, ParameterSpec as RustParameterSpec, PathShockMode, RateShockCurveKind,
    ScenarioDefinition, ScenarioSet as RustScenarioSet, SensitivityConfig as RustSensitivityConfig,
    SensitivityMode, SensitivityTarget, VarianceConfig as RustVarianceConfig,
};
use indexmap::IndexMap;
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// Split a scenario's ``{node: value | {period: value} | ForecastSpec}`` dict
/// into the overrides of a `ScenarioDefinition` (parent left unset).
fn extract_overrides(value: &Bound<'_, PyAny>) -> PyResult<ScenarioDefinition> {
    let values = value.cast::<PyDict>()?;
    let mut definition = ScenarioDefinition::default();
    for (node_id, value) in values.iter() {
        let node_id: String = node_id.extract()?;
        match value.extract::<PyRef<'_, PyForecastSpec>>() {
            Ok(forecast) => {
                definition
                    .forecast_overrides
                    .insert(node_id, forecast.inner.clone());
            }
            _ => match value.cast::<PyDict>() {
                Ok(by_period) => {
                    let entry = definition.period_overrides.entry(node_id).or_default();
                    for (period, value) in by_period.iter() {
                        let period = parse_period_id(&period.extract::<String>()?)?;
                        entry.insert(period, extract_amount_or_scalar(&value)?);
                    }
                }
                _ => {
                    definition
                        .overrides
                        .insert(node_id, extract_amount_or_scalar(&value)?);
                }
            },
        }
    }
    Ok(definition)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.config", "ParameterSpec")]
#[pyclass(
    name = "ParameterSpec",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyParameterSpec {
    pub(crate) inner: RustParameterSpec,
}

serde_repr!(PyParameterSpec, "ParameterSpec", field_order);

#[pymethods]
impl PyParameterSpec {
    #[new]
    #[pyo3(text_signature = "(node_id, period, base_value, perturbations)")]
    fn new(
        node_id: &str,
        period: &str,
        base_value: f64,
        perturbations: Vec<f64>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: RustParameterSpec::new(
                node_id,
                parse_period_id(period)?,
                base_value,
                perturbations,
            ),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.config", "ParameterSpec.with_percentages")]
    #[staticmethod]
    #[pyo3(text_signature = "(node_id, period, base_value, pct_range)")]
    fn with_percentages(
        node_id: &str,
        period: &str,
        base_value: f64,
        pct_range: Vec<f64>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: RustParameterSpec::with_percentages(
                node_id,
                parse_period_id(period)?,
                base_value,
                pct_range,
            )
            .map_err(crate::errors::statements_to_py)?,
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.config", "ParameterSpec.forecast_path")]
    #[staticmethod]
    #[pyo3(text_signature = "(node_id, mode, perturbations)")]
    fn forecast_path(node_id: &str, mode: &str, perturbations: Vec<f64>) -> PyResult<Self> {
        let mode = parse_label::<PathShockMode>(mode, "mode")?;
        Ok(Self {
            inner: RustParameterSpec::forecast_path(node_id, mode, perturbations),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.config", "ParameterSpec.curve_parallel_bp")]
    #[staticmethod]
    #[pyo3(text_signature = "(curve_id, curve_kind, perturbations)")]
    fn curve_parallel_bp(
        curve_id: &str,
        curve_kind: &str,
        perturbations: Vec<f64>,
    ) -> PyResult<Self> {
        let curve_kind = parse_label::<RateShockCurveKind>(curve_kind, "curve_kind")?;
        Ok(Self {
            inner: RustParameterSpec::curve_parallel_bp(curve_id, curve_kind, perturbations),
        })
    }
}

py_getters!(PyParameterSpec("ParameterSpec", module = "finstack_quant.statements_analytics._analysis.config") |s| {
    node_id -> &str = match &s.inner.target {
        SensitivityTarget::Cell { node_id, .. }
        | SensitivityTarget::ForecastPath { node_id, .. } => node_id.as_str(),
        SensitivityTarget::CurveParallelBp { curve_id, .. } => curve_id.as_str(),
    };
    period -> Option<String> = match &s.inner.target {
        SensitivityTarget::Cell { period_id, .. } => Some(period_id.to_string()),
        SensitivityTarget::ForecastPath { .. } | SensitivityTarget::CurveParallelBp { .. } => None,
    };
    base_value -> f64 = s.inner.base_value;
    perturbations -> Vec<f64> = s.inner.perturbations().collect();
    parameter_key -> String = s.inner.parameter_key();
});

serde_getters!(
    PyParameterSpec(
        "ParameterSpec",
        module = "finstack_quant.statements_analytics._analysis.config"
    ) | s
        | {
            target = &s.inner.target;
        }
);

wire_methods!(
    PyParameterSpec,
    RustParameterSpec,
    "ParameterSpec",
    module = "finstack_quant.statements_analytics._analysis.config"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.config", "SensitivityConfig")]
#[pyclass(
    name = "SensitivityConfig",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PySensitivityConfig {
    pub(crate) inner: RustSensitivityConfig,
}

crate::bindings::macros::serde_repr!(PySensitivityConfig, "SensitivityConfig", field_order);

#[pymethods]
impl PySensitivityConfig {
    #[new]
    #[pyo3(signature = (mode, parameters=Vec::new(), target_metrics=Vec::new()))]
    fn new(
        mode: &str,
        parameters: Vec<PyParameterSpec>,
        target_metrics: Vec<String>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: RustSensitivityConfig {
                mode: parse_label::<SensitivityMode>(mode, "mode")?,
                parameters: parameters.into_iter().map(|spec| spec.inner).collect(),
                target_metrics,
            },
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.config", "SensitivityConfig.add_parameter")]
    #[pyo3(text_signature = "($self, param)")]
    fn add_parameter(&mut self, param: PyParameterSpec) {
        self.inner.add_parameter(param.inner);
    }
}

py_getters!(PySensitivityConfig("SensitivityConfig", module = "finstack_quant.statements_analytics._analysis.config") |s| {
    parameters -> Vec<PyParameterSpec> = s
        .inner
        .parameters
        .iter()
        .cloned()
        .map(|inner| PyParameterSpec { inner })
        .collect();
    mode -> PyResult<String> = label(&s.inner.mode);
    target_metrics -> Vec<String> = s.inner.target_metrics.clone();
    parameter_count -> usize = s.inner.parameter_count();
});

wire_methods!(
    PySensitivityConfig,
    RustSensitivityConfig,
    "SensitivityConfig",
    module = "finstack_quant.statements_analytics._analysis.config"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.config", "VarianceConfig")]
#[pyclass(
    name = "VarianceConfig",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyVarianceConfig {
    pub(crate) inner: RustVarianceConfig,
}

serde_repr!(PyVarianceConfig, "VarianceConfig", field_order);

#[pymethods]
impl PyVarianceConfig {
    #[new]
    fn new(
        baseline_label: &str,
        comparison_label: &str,
        metrics: Vec<String>,
        periods: Vec<String>,
    ) -> PyResult<Self> {
        let periods = periods
            .iter()
            .map(|period| parse_period_id(period))
            .collect::<PyResult<Vec<_>>>()?;
        Ok(Self {
            inner: RustVarianceConfig::new(baseline_label, comparison_label, metrics, periods),
        })
    }
}

py_getters!(PyVarianceConfig("VarianceConfig", module = "finstack_quant.statements_analytics._analysis.config") |s| {
    baseline_label -> &str = &s.inner.baseline_label;
    comparison_label -> &str = &s.inner.comparison_label;
    metrics -> Vec<String> = s.inner.metrics.clone();
    periods -> Vec<String> = s.inner.periods.iter().map(ToString::to_string).collect();
});

wire_methods!(
    PyVarianceConfig,
    RustVarianceConfig,
    "VarianceConfig",
    module = "finstack_quant.statements_analytics._analysis.config"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.config", "ScenarioSet")]
#[pyclass(
    name = "ScenarioSet",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyScenarioSet {
    pub(crate) inner: RustScenarioSet,
}

serde_repr!(PyScenarioSet, "ScenarioSet", field_order);

#[pymethods]
impl PyScenarioSet {
    #[new]
    #[pyo3(signature = (scenarios, parents=None, market_shocks=None))]
    fn new(
        py: Python<'_>,
        scenarios: &Bound<'_, PyDict>,
        parents: Option<&Bound<'_, PyDict>>,
        market_shocks: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        let mut definitions = IndexMap::with_capacity(scenarios.len());
        for (name, overrides) in scenarios.iter() {
            let name = name.extract::<String>()?;
            let mut definition = extract_overrides(&overrides)?;
            definition.parent = parents
                .and_then(|items| items.get_item(&name).transpose())
                .transpose()?
                .map(|value| value.extract::<String>())
                .transpose()?;
            if let Some(shocks_map) = market_shocks
                && let Some(raw_shocks) = shocks_map.get_item(&name)?
            {
                definition.market_shocks = crate::bindings::json_bridge::py_to_serde::<
                    Vec<MarketRateShock>,
                >(py, &raw_shocks, "market_shocks")?;
            }
            definitions.insert(name, definition);
        }
        if let Some(parents) = parents {
            for (child, _) in parents.iter() {
                let child = child.extract::<String>()?;
                if !definitions.contains_key(&child) {
                    return Err(crate::errors::value_error(format!(
                        "unknown scenario '{child}' in parents"
                    )));
                }
            }
        }
        if let Some(shocks_map) = market_shocks {
            for (name, _) in shocks_map.iter() {
                let name = name.extract::<String>()?;
                if !definitions.contains_key(&name) {
                    return Err(crate::errors::value_error(format!(
                        "unknown scenario '{name}' in market_shocks"
                    )));
                }
            }
        }
        Ok(Self {
            inner: RustScenarioSet {
                scenarios: definitions,
            },
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._analysis.config", "ScenarioSet.trace")]
    fn trace(&self, scenario: &str) -> PyResult<Vec<String>> {
        self.inner
            .trace(scenario)
            .map_err(crate::errors::statements_to_py)
    }
}

py_getters!(PyScenarioSet("ScenarioSet", module = "finstack_quant.statements_analytics._analysis.config") |s| {
    names -> Vec<String> = s.inner.names();
});

wire_methods!(
    PyScenarioSet,
    RustScenarioSet,
    "ScenarioSet",
    module = "finstack_quant.statements_analytics._analysis.config"
);
