//! Python wrappers for EBITDA normalization and adjustments.

use super::evaluator::PyStatementResult;
use crate::bindings::macros::wire_methods;
use crate::bindings::pydoc::pydoc;
use crate::errors::statements_to_py;
use finstack_quant_statements::adjustments::{
    Adjustment, AdjustmentCap, AdjustmentValue, AppliedAdjustment, NormalizationConfig,
    NormalizationResult,
};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "Adjustment")]
#[pyclass(
    name = "Adjustment",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyAdjustment {
    pub(super) inner: Adjustment,
}

wire_methods!(
    PyAdjustment,
    Adjustment,
    "Adjustment",
    module = "finstack_quant.statements._adjustments"
);

#[pymethods]
impl PyAdjustment {
    #[doc = pydoc!("finstack_quant.statements._adjustments", "Adjustment.fixed")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, name, amounts)")]
    fn fixed(id: &str, name: &str, amounts: &Bound<'_, PyAny>) -> PyResult<Self> {
        let amounts = super::extract_value_series(amounts)?.into_iter().collect();
        Ok(Self {
            inner: Adjustment::fixed(id, name, amounts),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "Adjustment.percentage")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, name, node_id, percentage)")]
    fn percentage(id: &str, name: &str, node_id: &str, percentage: f64) -> Self {
        Self {
            inner: Adjustment::percentage(id, name, node_id, percentage),
        }
    }

    #[doc = pydoc!("finstack_quant.statements._adjustments", "Adjustment.with_cap")]
    #[pyo3(text_signature = "($self, cap)")]
    fn with_cap(&self, cap: &Bound<'_, PyAny>) -> PyResult<Self> {
        let cap: AdjustmentCap =
            crate::bindings::module_utils::py_to_serde(cap.py(), cap, "adjustment cap")?;
        Ok(Self {
            inner: self.inner.clone().with_cap(cap),
        })
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "Adjustment.with_category")]
    #[pyo3(text_signature = "($self, category)")]
    fn with_category(&self, category: &str) -> Self {
        Self {
            inner: self.inner.clone().with_category(category),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "Adjustment.id")]
    #[getter]
    fn id(&self) -> &str {
        &self.inner.id
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "Adjustment.name")]
    #[getter]
    fn name(&self) -> &str {
        &self.inner.name
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "Adjustment.category")]
    #[getter]
    fn category(&self) -> Option<&str> {
        self.inner.category.as_deref()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "Adjustment.value_type")]
    #[getter]
    fn value_type(&self) -> &'static str {
        match self.inner.value {
            AdjustmentValue::Fixed { .. } => "fixed",
            AdjustmentValue::PercentageOfNode { .. } => "percentage_of_node",
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "Adjustment.has_cap")]
    #[getter]
    fn has_cap(&self) -> bool {
        self.inner.has_cap()
    }

    #[doc = pydoc!("finstack_quant.statements._adjustments", "Adjustment.cap")]
    #[getter]
    fn cap<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.inner
            .cap
            .as_ref()
            .map(|cap| crate::bindings::json_bridge::serde_to_py(py, cap))
            .transpose()
    }

    fn __repr__(&self) -> String {
        format!(
            "Adjustment(id={:?}, name={:?}, value_type={:?}, has_cap={})",
            self.inner.id,
            self.inner.name,
            self.value_type(),
            if self.inner.cap.is_some() {
                "True"
            } else {
                "False"
            }
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "AppliedAdjustment")]
#[pyclass(
    name = "AppliedAdjustment",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyAppliedAdjustment {
    inner: AppliedAdjustment,
}

wire_methods!(
    PyAppliedAdjustment,
    AppliedAdjustment,
    "AppliedAdjustment",
    module = "finstack_quant.statements._adjustments"
);

#[pymethods]
impl PyAppliedAdjustment {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "AppliedAdjustment.adjustment_id")]
    #[getter]
    fn adjustment_id(&self) -> &str {
        &self.inner.adjustment_id
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "AppliedAdjustment.name")]
    #[getter]
    fn name(&self) -> &str {
        &self.inner.name
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "AppliedAdjustment.raw_amount")]
    #[getter]
    fn raw_amount(&self) -> f64 {
        self.inner.raw_amount.value()
    }

    #[doc = pydoc!("finstack_quant.statements._adjustments", "AppliedAdjustment.cap_base")]
    #[getter]
    fn cap_base(&self) -> Option<f64> {
        self.inner.cap_base.map(|amount| amount.value())
    }

    #[doc = pydoc!("finstack_quant.statements._adjustments", "AppliedAdjustment.cap_limit")]
    #[getter]
    fn cap_limit(&self) -> Option<f64> {
        self.inner.cap_limit.map(|amount| amount.value())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "AppliedAdjustment.capped_amount")]
    #[getter]
    fn capped_amount(&self) -> f64 {
        self.inner.capped_amount.value()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "AppliedAdjustment.is_capped")]
    #[getter]
    fn is_capped(&self) -> bool {
        self.inner.is_capped
    }

    #[doc = pydoc!("finstack_quant.statements._adjustments", "AppliedAdjustment.adjusted_value")]
    #[getter]
    fn adjusted_value(&self) -> f64 {
        self.inner.adjusted_value.value()
    }

    fn __repr__(&self) -> String {
        format!(
            "AppliedAdjustment(id={:?}, raw_amount={}, capped_amount={}, is_capped={})",
            self.inner.adjustment_id,
            self.inner.raw_amount.value(),
            self.inner.capped_amount.value(),
            if self.inner.is_capped {
                "True"
            } else {
                "False"
            }
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationResult")]
#[pyclass(
    name = "NormalizationResult",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyNormalizationResult {
    inner: NormalizationResult,
}

wire_methods!(
    PyNormalizationResult,
    NormalizationResult,
    "NormalizationResult",
    module = "finstack_quant.statements._adjustments"
);

#[pymethods]
impl PyNormalizationResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationResult.period")]
    #[getter]
    fn period(&self) -> String {
        self.inner.period.to_string()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationResult.value_type")]
    #[getter]
    fn value_type(&self) -> &'static str {
        match self.inner.value_type {
            finstack_quant_statements::types::NodeValueType::Monetary { .. } => "monetary",
            finstack_quant_statements::types::NodeValueType::Scalar => "scalar",
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationResult.currency")]
    #[getter]
    fn currency(&self) -> Option<String> {
        match self.inner.value_type {
            finstack_quant_statements::types::NodeValueType::Monetary { currency } => {
                Some(currency.to_string())
            }
            finstack_quant_statements::types::NodeValueType::Scalar => None,
        }
    }

    #[doc = pydoc!("finstack_quant.statements._adjustments", "NormalizationResult.base_value")]
    #[getter]
    fn base_value(&self) -> Option<f64> {
        self.inner.base_value.map(|amount| amount.value())
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationResult.adjustments")]
    #[getter]
    fn adjustments(&self) -> Vec<PyAppliedAdjustment> {
        self.inner
            .adjustments
            .iter()
            .cloned()
            .map(|inner| PyAppliedAdjustment { inner })
            .collect()
    }

    #[doc = pydoc!("finstack_quant.statements._adjustments", "NormalizationResult.final_value")]
    #[getter]
    fn final_value(&self) -> Option<f64> {
        self.inner.final_value.map(|amount| amount.value())
    }

    #[doc = pydoc!("finstack_quant.statements._adjustments", "NormalizationResult.unavailable")]
    #[getter]
    fn unavailable(&self) -> Option<&'static str> {
        self.inner.unavailable.map(|reason| reason.as_str())
    }

    fn __repr__(&self) -> String {
        format!(
            "NormalizationResult(period={:?}, base_value={:?}, final_value={:?}, adjustments={})",
            self.inner.period.to_string(),
            self.base_value(),
            self.final_value(),
            self.inner.adjustments.len()
        )
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationConfig")]
#[pyclass(
    name = "NormalizationConfig",
    module = "finstack_quant.statements",
    eq,
    skip_from_py_object
)]
#[derive(Clone, PartialEq)]
pub struct PyNormalizationConfig {
    pub(super) inner: NormalizationConfig,
}

wire_methods!(
    PyNormalizationConfig,
    NormalizationConfig,
    "NormalizationConfig",
    module = "finstack_quant.statements._adjustments"
);

#[pymethods]
impl PyNormalizationConfig {
    #[doc = pydoc!("finstack_quant.statements._adjustments", "NormalizationConfig.__init__")]
    #[new]
    #[pyo3(text_signature = "(target_node, output_node)")]
    fn new(target_node: &str, output_node: &str) -> Self {
        Self {
            inner: NormalizationConfig::new(target_node, output_node),
        }
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationConfig.add_adjustment")]
    #[pyo3(text_signature = "($self, adjustment)")]
    fn add_adjustment<'py>(
        mut slf: PyRefMut<'py, Self>,
        adjustment: PyRef<'_, PyAdjustment>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let next = slf
            .inner
            .clone()
            .add_adjustment(adjustment.inner.clone())
            .map_err(statements_to_py)?;
        slf.inner = next;
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationConfig.validate")]
    #[pyo3(text_signature = "($self)")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(statements_to_py)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationConfig.target_node")]
    #[getter]
    fn target_node(&self) -> &str {
        &self.inner.target_node
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationConfig.output_node")]
    #[getter]
    fn output_node(&self) -> &str {
        &self.inner.output_node
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationConfig.adjustments")]
    #[getter]
    fn adjustments(&self) -> Vec<PyAdjustment> {
        self.inner
            .adjustments
            .iter()
            .cloned()
            .map(|inner| PyAdjustment { inner })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationConfig.adjustment_count")]
    #[getter]
    fn adjustment_count(&self) -> usize {
        self.inner.adjustment_count()
    }

    fn __repr__(&self) -> String {
        format!(
            "NormalizationConfig(target={:?}, output={:?}, adjustments={})",
            self.inner.target_node,
            self.inner.output_node,
            self.inner.adjustments.len()
        )
    }
}

#[doc = pydoc!("finstack_quant.statements._adjustments", "normalize")]
#[pyfunction]
#[pyo3(text_signature = "(results, config)")]
fn normalize(
    results: &PyStatementResult,
    config: &PyNormalizationConfig,
) -> PyResult<Vec<PyNormalizationResult>> {
    let norm_results =
        finstack_quant_statements::adjustments::normalize(&results.inner, &config.inner)
            .map_err(statements_to_py)?;

    Ok(norm_results
        .into_iter()
        .map(|inner| PyNormalizationResult { inner })
        .collect())
}

#[doc = pydoc!("finstack_quant.statements._adjustments", "merge_into_results")]
#[pyfunction]
#[pyo3(text_signature = "(results, config)")]
fn merge_into_results(
    results: &PyStatementResult,
    config: &PyNormalizationConfig,
) -> PyResult<PyStatementResult> {
    let mut inner = results.inner.clone();
    finstack_quant_statements::adjustments::merge_into_results(&mut inner, &config.inner)
        .map_err(statements_to_py)?;
    Ok(PyStatementResult { inner })
}

/// Register adjustment classes and functions.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyAdjustment>()?;
    m.add_class::<PyAppliedAdjustment>()?;
    m.add_class::<PyNormalizationConfig>()?;
    m.add_class::<PyNormalizationResult>()?;
    m.add_function(pyo3::wrap_pyfunction!(normalize, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(merge_into_results, m)?)?;
    Ok(())
}
