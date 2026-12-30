//! Peer statistics, regression fair value, and relative-value scoring Python bindings.

use super::peers::{PyCompanyMetrics, PyPeerSet, parse_extractor};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::json_bridge::extract_typed_or_serde;
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use finstack_quant_statements_analytics::analysis::{
    DimensionScore, Multiple, PeerSet, PeerStats, RegressionResult, RelativeValueResult,
    ScoreDirection, ScoringDimension, compute_multiple as core_compute_multiple,
    peer_stats as core_peer_stats, percentile_rank as core_percentile_rank,
    regression_fair_value as core_regression, score_relative_value as core_score,
    z_score as core_z_score,
};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyList};

use crate::errors::{core_to_py, display_to_py};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "ScoringDimension")]
#[pyclass(
    name = "ScoringDimension",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyScoringDimension {
    pub(crate) inner: ScoringDimension,
}

serde_repr!(PyScoringDimension, "ScoringDimension", field_order);

#[pymethods]
impl PyScoringDimension {
    #[new]
    #[pyo3(signature = (label, y, x=None, *, weight, direction=None))]
    fn new(
        label: &str,
        y: &str,
        x: Option<&str>,
        weight: f64,
        direction: Option<&str>,
    ) -> PyResult<Self> {
        let direction: ScoreDirection = match direction {
            Some(direction) => direction.parse().map_err(display_to_py)?,
            None => ScoreDirection::default(),
        };
        Ok(Self {
            inner: ScoringDimension {
                label: label.to_string(),
                y_extractor: parse_extractor(y)?,
                x_extractor: x.map(parse_extractor).transpose()?,
                weight,
                direction,
            },
        })
    }
}

py_getters!(PyScoringDimension("ScoringDimension", module = "finstack_quant.statements_analytics._comps.scoring") |s| {
    label -> &str = &s.inner.label;
    y -> String = s.inner.y();
    x -> Option<String> = s.inner.x();
    weight -> f64 = s.inner.weight;
    direction -> PyResult<String> = crate::bindings::extract::label(&s.inner.direction);
});

wire_methods!(
    PyScoringDimension,
    ScoringDimension,
    "ScoringDimension",
    module = "finstack_quant.statements_analytics._comps.scoring"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "PeerStats")]
#[pyclass(
    name = "PeerStats",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyPeerStats {
    pub(crate) inner: PeerStats,
}

serde_repr!(PyPeerStats, "PeerStats", field_order);

py_getters!(PyPeerStats("PeerStats", module = "finstack_quant.statements_analytics._comps.scoring") |s| {
    count -> usize = s.inner.count;
    mean -> f64 = s.inner.mean;
    median -> f64 = s.inner.median;
    std_dev -> f64 = s.inner.std_dev;
    min -> f64 = s.inner.min;
    max -> f64 = s.inner.max;
    q1 -> f64 = s.inner.q1;
    q3 -> f64 = s.inner.q3;
    iqr -> f64 = s.inner.iqr;
});

wire_methods!(
    PyPeerStats,
    PeerStats,
    "PeerStats",
    module = "finstack_quant.statements_analytics._comps.scoring"
);

impl PyPeerStats {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyPeerStats,
    "PeerStats",
    module = "finstack_quant.statements_analytics._comps.scoring"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "RegressionResult")]
#[pyclass(
    name = "RegressionResult",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyRegressionResult {
    pub(crate) inner: RegressionResult,
}

serde_repr!(PyRegressionResult, "RegressionResult", field_order);

py_getters!(PyRegressionResult("RegressionResult", module = "finstack_quant.statements_analytics._comps.scoring") |s| {
    intercept -> f64 = s.inner.intercept;
    slope -> f64 = s.inner.slope;
    r_squared -> f64 = s.inner.r_squared;
    fitted_value -> f64 = s.inner.fitted_value;
    residual -> f64 = s.inner.residual;
    n -> usize = s.inner.n;
});

wire_methods!(
    PyRegressionResult,
    RegressionResult,
    "RegressionResult",
    module = "finstack_quant.statements_analytics._comps.scoring"
);

impl PyRegressionResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let table = self.inner.to_table().map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }
}

tabular_methods!(
    PyRegressionResult,
    "RegressionResult",
    module = "finstack_quant.statements_analytics._comps.scoring"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "DimensionScore")]
#[pyclass(
    name = "DimensionScore",
    module = "finstack_quant.statements_analytics",
    frozen,
    from_py_object
)]
#[derive(Clone)]
pub struct PyDimensionScore {
    pub(crate) inner: DimensionScore,
}

serde_repr!(PyDimensionScore, "DimensionScore");
wire_methods!(
    PyDimensionScore,
    DimensionScore,
    "DimensionScore",
    module = "finstack_quant.statements_analytics._comps.scoring"
);

py_getters!(PyDimensionScore("DimensionScore", module = "finstack_quant.statements_analytics._comps.scoring") |s| {
    label -> &str = &s.inner.label;
    percentile -> f64 = s.inner.percentile;
    z_score -> f64 = s.inner.z_score;
    regression_residual -> Option<f64> = s.inner.regression_residual;
    r_squared -> Option<f64> = s.inner.r_squared;
    weight -> f64 = s.inner.weight;
});

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "RelativeValueResult")]
#[pyclass(
    name = "RelativeValueResult",
    module = "finstack_quant.statements_analytics",
    from_py_object,
    frozen
)]
#[derive(Clone)]
pub struct PyRelativeValueResult {
    pub(crate) inner: RelativeValueResult,
}

py_getters!(PyRelativeValueResult("RelativeValueResult", module = "finstack_quant.statements_analytics._comps.scoring") |s| {
    company_id -> &str = s.inner.company_id.as_str();
    composite_score -> f64 = s.inner.composite_score;
    dimensions -> Vec<PyDimensionScore> = s
        .inner
        .dimensions
        .iter()
        .cloned()
        .map(|inner| PyDimensionScore { inner })
        .collect();
    confidence -> f64 = s.inner.confidence;
    peer_count -> usize = s.inner.peer_count;
});

serde_repr!(PyRelativeValueResult, "RelativeValueResult");

wire_methods!(
    PyRelativeValueResult,
    RelativeValueResult,
    "RelativeValueResult",
    module = "finstack_quant.statements_analytics._comps.scoring"
);

impl PyRelativeValueResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(crate::errors::core_to_py)?)
    }
}

tabular_methods!(
    PyRelativeValueResult,
    "RelativeValueResult",
    module = "finstack_quant.statements_analytics._comps.scoring"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "percentile_rank")]
#[pyfunction]
#[pyo3(text_signature = "(values, value)")]
pub(super) fn percentile_rank(values: Vec<f64>, value: f64) -> Option<f64> {
    core_percentile_rank(&values, value)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "z_score")]
#[pyfunction]
#[pyo3(text_signature = "(values, value)")]
pub(super) fn z_score(values: Vec<f64>, value: f64) -> Option<f64> {
    core_z_score(&values, value)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "peer_stats")]
#[pyfunction]
#[pyo3(text_signature = "(values)")]
pub(super) fn peer_stats(values: Vec<f64>) -> Option<PyPeerStats> {
    core_peer_stats(&values).map(|inner| PyPeerStats { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "regression_fair_value")]
#[pyfunction]
#[pyo3(text_signature = "(x_values, y_values, subject_x, subject_y)")]
pub(super) fn regression_fair_value(
    x_values: Vec<f64>,
    y_values: Vec<f64>,
    subject_x: f64,
    subject_y: f64,
) -> Option<PyRegressionResult> {
    core_regression(&x_values, &y_values, subject_x, subject_y)
        .map(|inner| PyRegressionResult { inner })
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "compute_multiple")]
#[pyfunction]
#[pyo3(text_signature = "(company_metrics, multiple)")]
pub(super) fn compute_multiple(
    company_metrics: &PyCompanyMetrics,
    multiple: &str,
) -> PyResult<Option<f64>> {
    let multiple: Multiple = multiple.parse().map_err(display_to_py)?;
    Ok(core_compute_multiple(&company_metrics.inner, multiple))
}

/// Extract scoring dimensions from a list of typed objects or serde dicts.
fn extract_dimensions(
    py: Python<'_>,
    dimensions: &Bound<'_, PyAny>,
) -> PyResult<Vec<ScoringDimension>> {
    if let Ok(list) = dimensions.cast::<PyList>() {
        return list
            .iter()
            .map(|item| {
                extract_typed_or_serde(&item, "dimensions", |value: &PyScoringDimension| {
                    value.inner.clone()
                })
            })
            .collect();
    }
    crate::bindings::json_bridge::py_to_serde(py, dimensions, "dimensions")
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "score_relative_value")]
#[pyfunction]
#[pyo3(text_signature = "(peer_set, dimensions)")]
pub(super) fn score_relative_value(
    py: Python<'_>,
    peer_set: &Bound<'_, PyAny>,
    dimensions: &Bound<'_, PyAny>,
) -> PyResult<PyRelativeValueResult> {
    let peer_set: PeerSet = extract_typed_or_serde(peer_set, "peer_set", |value: &PyPeerSet| {
        value.inner.clone()
    })?;
    let dims = extract_dimensions(py, dimensions)?;
    let inner = py
        .detach(|| core_score(&peer_set, &dims))
        .map_err(core_to_py)?;
    Ok(PyRelativeValueResult { inner })
}
