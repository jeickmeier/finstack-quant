//! Sensitivity, variance, and scenario-set configuration Python bindings.

use crate::bindings::extract::{label, parse_label};
use crate::bindings::macros::wire_methods;
use crate::bindings::statements::types::PyForecastSpec;
use crate::bindings::statements::{extract_amount_or_scalar, parse_period_id};
use finstack_quant_statements_analytics::analysis::{
    ParameterSpec as RustParameterSpec, ScenarioDefinition, ScenarioSet as RustScenarioSet,
    SensitivityConfig as RustSensitivityConfig, SensitivityMode,
    VarianceConfig as RustVarianceConfig,
};
use indexmap::IndexMap;
use pyo3::prelude::*;
use pyo3::types::PyDict;

type SensitivityParameterInput = (String, String, f64, Vec<f64>);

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

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "ParameterSpec")]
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

crate::bindings::macros::serde_repr!(PyParameterSpec, "ParameterSpec", field_order);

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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "ParameterSpec.with_percentages")]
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "ParameterSpec.node_id")]
    #[getter]
    fn node_id(&self) -> &str {
        &self.inner.node_id
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "ParameterSpec.period")]
    #[getter]
    fn period(&self) -> String {
        self.inner.period_id.to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "ParameterSpec.base_value")]
    #[getter]
    fn base_value(&self) -> f64 {
        self.inner.base_value
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "ParameterSpec.perturbations")]
    #[getter]
    fn perturbations(&self) -> Vec<f64> {
        self.inner.perturbations.clone()
    }
}

wire_methods!(
    PyParameterSpec,
    RustParameterSpec,
    "ParameterSpec",
    module = "finstack_quant.statements_analytics._typed.config"
);

fn extract_parameter_spec(value: &Bound<'_, PyAny>) -> PyResult<RustParameterSpec> {
    if let Ok(spec) = value.extract::<PyRef<'_, PyParameterSpec>>() {
        return Ok(spec.inner.clone());
    }
    let (node_id, period, base_value, perturbations): SensitivityParameterInput =
        value.extract().map_err(|_| {
            crate::errors::value_error(
                "each parameter must be a ParameterSpec or a (node_id, period, base_value, perturbations) tuple",
            )
        })?;
    Ok(RustParameterSpec::new(
        node_id,
        parse_period_id(&period)?,
        base_value,
        perturbations,
    ))
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "SensitivityConfig")]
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
        parameters: Vec<Bound<'_, PyAny>>,
        target_metrics: Vec<String>,
    ) -> PyResult<Self> {
        let parameters = parameters
            .iter()
            .map(extract_parameter_spec)
            .collect::<PyResult<Vec<_>>>()?;
        Ok(Self {
            inner: RustSensitivityConfig {
                mode: parse_label::<SensitivityMode>(mode, "mode")?,
                parameters,
                target_metrics,
            },
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "SensitivityConfig.add_parameter")]
    #[pyo3(signature = (node_id, period, base_value, perturbations=None, pct=None))]
    fn add_parameter(
        &mut self,
        node_id: &str,
        period: &str,
        base_value: f64,
        perturbations: Option<Vec<f64>>,
        pct: Option<Vec<f64>>,
    ) -> PyResult<()> {
        let spec = match (perturbations, pct) {
            (Some(values), None) => {
                RustParameterSpec::new(node_id, parse_period_id(period)?, base_value, values)
            }
            (None, Some(pct_range)) => RustParameterSpec::with_percentages(
                node_id,
                parse_period_id(period)?,
                base_value,
                pct_range,
            )
            .map_err(crate::errors::statements_to_py)?,
            _ => {
                return Err(crate::errors::value_error(
                    "add_parameter takes exactly one of `perturbations` or `pct`",
                ));
            }
        };
        self.inner.add_parameter(spec);
        Ok(())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "SensitivityConfig.parameters")]
    #[getter]
    fn parameters(&self) -> Vec<PyParameterSpec> {
        self.inner
            .parameters
            .iter()
            .cloned()
            .map(|inner| PyParameterSpec { inner })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "SensitivityConfig.mode")]
    #[getter]
    fn mode(&self) -> PyResult<String> {
        label(&self.inner.mode)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "SensitivityConfig.target_metrics")]
    #[getter]
    fn target_metrics(&self) -> Vec<String> {
        self.inner.target_metrics.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "SensitivityConfig.parameter_count")]
    #[getter]
    fn parameter_count(&self) -> usize {
        self.inner.parameter_count()
    }
}

wire_methods!(
    PySensitivityConfig,
    RustSensitivityConfig,
    "SensitivityConfig",
    module = "finstack_quant.statements_analytics._typed.config"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "VarianceConfig")]
#[pyclass(
    name = "VarianceConfig",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyVarianceConfig {
    pub(crate) inner: RustVarianceConfig,
}

crate::bindings::macros::serde_repr!(PyVarianceConfig, "VarianceConfig", field_order);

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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "VarianceConfig.baseline_label")]
    #[getter]
    fn baseline_label(&self) -> &str {
        &self.inner.baseline_label
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "VarianceConfig.comparison_label")]
    #[getter]
    fn comparison_label(&self) -> &str {
        &self.inner.comparison_label
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "VarianceConfig.metrics")]
    #[getter]
    fn metrics(&self) -> Vec<String> {
        self.inner.metrics.clone()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "VarianceConfig.periods")]
    #[getter]
    fn periods(&self) -> Vec<String> {
        self.inner.periods.iter().map(ToString::to_string).collect()
    }
}

wire_methods!(
    PyVarianceConfig,
    RustVarianceConfig,
    "VarianceConfig",
    module = "finstack_quant.statements_analytics._typed.config"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "ScenarioSet")]
#[pyclass(
    name = "ScenarioSet",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyScenarioSet {
    pub(crate) inner: RustScenarioSet,
}

crate::bindings::macros::serde_repr!(PyScenarioSet, "ScenarioSet", field_order);

#[pymethods]
impl PyScenarioSet {
    #[new]
    #[pyo3(signature = (scenarios, parents=None))]
    fn new(scenarios: &Bound<'_, PyDict>, parents: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let mut definitions = IndexMap::with_capacity(scenarios.len());
        for (name, overrides) in scenarios.iter() {
            let name = name.extract::<String>()?;
            let mut definition = extract_overrides(&overrides)?;
            definition.parent = parents
                .and_then(|items| items.get_item(&name).transpose())
                .transpose()?
                .map(|value| value.extract::<String>())
                .transpose()?;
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
        Ok(Self {
            inner: RustScenarioSet {
                scenarios: definitions,
            },
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "ScenarioSet.names")]
    #[getter]
    fn names(&self) -> Vec<String> {
        self.inner.names()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._typed.config", "ScenarioSet.trace")]
    fn trace(&self, scenario: &str) -> PyResult<Vec<String>> {
        self.inner
            .trace(scenario)
            .map_err(crate::errors::statements_to_py)
    }
}

wire_methods!(
    PyScenarioSet,
    RustScenarioSet,
    "ScenarioSet",
    module = "finstack_quant.statements_analytics._typed.config"
);
