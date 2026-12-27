//! Python wrappers for EBITDA normalization and adjustments.

use super::evaluator::PyStatementResult;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::statements_to_py;
use finstack_quant_statements::adjustments::{
    Adjustment, AdjustmentBasketCap, AdjustmentCap, AdjustmentValue, AppliedAdjustment,
    NormalizationConfig, NormalizationResult,
};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "Adjustment")]
#[pyclass(name = "Adjustment", module = "finstack_quant.statements", eq, frozen)]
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "Adjustment.fraction")]
    #[staticmethod]
    #[pyo3(text_signature = "(id, name, node_id, fraction)")]
    fn fraction(id: &str, name: &str, node_id: &str, fraction: f64) -> Self {
        Self {
            inner: Adjustment::fraction(id, name, node_id, fraction),
        }
    }

    #[doc = pydoc!("finstack_quant.statements._adjustments", "Adjustment.with_cap")]
    #[pyo3(text_signature = "($self, cap)")]
    fn with_cap(&self, cap: &Bound<'_, PyAny>) -> PyResult<Self> {
        let cap: AdjustmentCap =
            crate::bindings::json_bridge::py_to_serde(cap.py(), cap, "adjustment cap")?;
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
}

py_getters!(PyAdjustment("Adjustment", module = "finstack_quant.statements._adjustments") |s| {
    id -> &str = &s.inner.id;
    name -> &str = &s.inner.name;
    category -> Option<&str> = s.inner.category.as_deref();
    value_type -> &'static str = match s.inner.value {
        AdjustmentValue::Fixed { .. } => "fixed",
        AdjustmentValue::FractionOfNode { .. } => "fraction_of_node",
    };
    has_cap -> bool = s.inner.has_cap();
});

py_py_getters!(PyAdjustment("Adjustment", module = "finstack_quant.statements._adjustments") |s, py, 'py| {
    cap -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s
        .inner
        .cap
        .as_ref());
});

serde_repr!(PyAdjustment, "Adjustment");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "AppliedAdjustment")]
#[pyclass(
    name = "AppliedAdjustment",
    module = "finstack_quant.statements",
    eq,
    frozen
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

py_getters!(PyAppliedAdjustment("AppliedAdjustment", module = "finstack_quant.statements._adjustments") |s| {
    adjustment_id -> &str = &s.inner.adjustment_id;
    name -> &str = &s.inner.name;
    raw_amount -> f64 = s.inner.raw_amount.value();
    cap_base -> Option<f64> = s.inner.cap_base.map(|amount| amount.value());
    cap_limit -> Option<f64> = s.inner.cap_limit.map(|amount| amount.value());
    capped_amount -> f64 = s.inner.capped_amount.value();
    is_capped -> bool = s.inner.is_capped;
    adjusted_value -> f64 = s.inner.adjusted_value.value();
});

serde_repr!(PyAppliedAdjustment, "AppliedAdjustment");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationResult")]
#[pyclass(
    name = "NormalizationResult",
    module = "finstack_quant.statements",
    eq,
    frozen
)]
#[derive(Clone, PartialEq)]
pub struct PyNormalizationResult {
    inner: NormalizationResult,
}

plot_accessor!(
    PyNormalizationResult,
    "NormalizationResult",
    module = "finstack_quant.statements._adjustments"
);

wire_methods!(
    PyNormalizationResult,
    NormalizationResult,
    "NormalizationResult",
    module = "finstack_quant.statements._adjustments"
);

py_getters!(PyNormalizationResult("NormalizationResult", module = "finstack_quant.statements._adjustments") |s| {
    period -> String = s.inner.period.to_string();
    value_type -> &'static str = match s.inner.value_type {
        finstack_quant_statements::types::NodeValueType::Monetary { .. } => "monetary",
        finstack_quant_statements::types::NodeValueType::Scalar => "scalar",
    };
    currency -> Option<String> = match s.inner.value_type {
        finstack_quant_statements::types::NodeValueType::Monetary { currency } => {
            Some(currency.to_string())
        }
        finstack_quant_statements::types::NodeValueType::Scalar => None,
    };
    base_value -> Option<f64> = s.inner.base_value.map(|amount| amount.value());
    adjustments -> Vec<PyAppliedAdjustment> = s
        .inner
        .adjustments
        .iter()
        .cloned()
        .map(|inner| PyAppliedAdjustment { inner })
        .collect();
    final_value -> Option<f64> = s.inner.final_value.map(|amount| amount.value());
    unavailable -> Option<&'static str> = s.inner.unavailable.map(|reason| reason.as_str());
    total_raw_adjustments -> Option<f64> = s.inner.total_raw_adjustments.map(|amount| amount.value());
    total_applied_adjustments -> Option<f64> = s.inner.total_applied_adjustments.map(|amount| amount.value());
    total_cap_haircut -> Option<f64> = s.inner.total_cap_haircut.map(|amount| amount.value());
    addbacks_share_of_adjusted -> Option<f64> = s.inner.addbacks_share_of_adjusted;
});

serde_getters!(
    PyNormalizationResult(
        "NormalizationResult",
        module = "finstack_quant.statements._adjustments"
    ) | s
        | {
            baskets = &s.inner.baskets;
        }
);

serde_repr!(PyNormalizationResult, "NormalizationResult");

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationConfig")]
#[pyclass(name = "NormalizationConfig", module = "finstack_quant.statements", eq)]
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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationConfig.add_basket_cap")]
    #[pyo3(text_signature = "($self, basket_cap)")]
    fn add_basket_cap<'py>(
        mut slf: PyRefMut<'py, Self>,
        basket_cap: &Bound<'_, PyAny>,
    ) -> PyResult<PyRefMut<'py, Self>> {
        let basket: AdjustmentBasketCap = crate::bindings::json_bridge::py_to_serde(
            basket_cap.py(),
            basket_cap,
            "adjustment basket cap",
        )?;
        let next = slf
            .inner
            .clone()
            .add_basket_cap(basket)
            .map_err(statements_to_py)?;
        slf.inner = next;
        Ok(slf)
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements._adjustments", "NormalizationConfig.validate")]
    #[pyo3(text_signature = "($self)")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(statements_to_py)
    }
}

py_getters!(PyNormalizationConfig("NormalizationConfig", module = "finstack_quant.statements._adjustments") |s| {
    target_node -> &str = &s.inner.target_node;
    output_node -> &str = &s.inner.output_node;
    adjustments -> Vec<PyAdjustment> = s
        .inner
        .adjustments
        .iter()
        .cloned()
        .map(|inner| PyAdjustment { inner })
        .collect();
    adjustment_count -> usize = s.inner.adjustment_count();
});

serde_getters!(
    PyNormalizationConfig(
        "NormalizationConfig",
        module = "finstack_quant.statements._adjustments"
    ) | s
        | {
            basket_caps = &s.inner.basket_caps;
        }
);

serde_repr!(PyNormalizationConfig, "NormalizationConfig");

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

#[doc = pydoc!("finstack_quant.statements._adjustments", "normalization_table")]
#[pyfunction]
#[pyo3(text_signature = "(walk)")]
fn normalization_table(
    walk: Vec<PyRef<'_, PyNormalizationResult>>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    let walk: Vec<_> = walk.iter().map(|result| result.inner.clone()).collect();
    let table = finstack_quant_statements::adjustments::normalization_table(&walk)
        .map_err(statements_to_py)?;
    crate::bindings::core::table::PyArrowTable::from_envelope(&table)
}

#[doc = pydoc!("finstack_quant.statements._adjustments", "normalization_adjustments_table")]
#[pyfunction]
#[pyo3(text_signature = "(walk)")]
fn normalization_adjustments_table(
    walk: Vec<PyRef<'_, PyNormalizationResult>>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    let walk: Vec<_> = walk.iter().map(|result| result.inner.clone()).collect();
    let table = finstack_quant_statements::adjustments::normalization_adjustments_table(&walk)
        .map_err(statements_to_py)?;
    crate::bindings::core::table::PyArrowTable::from_envelope(&table)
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
    m.add_function(pyo3::wrap_pyfunction!(normalization_table, m)?)?;
    m.add_function(pyo3::wrap_pyfunction!(normalization_adjustments_table, m)?)?;
    Ok(())
}
