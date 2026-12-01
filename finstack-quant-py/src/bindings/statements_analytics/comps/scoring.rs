//! Peer statistics, regression fair value, and relative-value scoring Python bindings.

use super::peers::{PyCompanyMetrics, PyPeerSet, parse_extractor};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{tabular_methods, wire_methods};
use crate::bindings::module_utils::extract_typed_or_serde;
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
    from_py_object
)]
#[derive(Clone)]
pub struct PyScoringDimension {
    pub(crate) inner: ScoringDimension,
}

crate::bindings::macros::serde_repr!(PyScoringDimension, "ScoringDimension", field_order);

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

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "ScoringDimension.label")]
    #[getter]
    fn label(&self) -> &str {
        &self.inner.label
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "ScoringDimension.y")]
    #[getter]
    fn y(&self) -> String {
        self.inner.y()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "ScoringDimension.x")]
    #[getter]
    fn x(&self) -> Option<String> {
        self.inner.x()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "ScoringDimension.weight")]
    #[getter]
    fn weight(&self) -> f64 {
        self.inner.weight
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "ScoringDimension.direction")]
    #[getter]
    fn direction(&self) -> PyResult<String> {
        crate::bindings::extract::label(&self.inner.direction)
    }
}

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

crate::bindings::macros::serde_repr!(PyPeerStats, "PeerStats", field_order);

#[pymethods]
impl PyPeerStats {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "PeerStats.count")]
    #[getter]
    fn count(&self) -> usize {
        self.inner.count
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "PeerStats.mean")]
    #[getter]
    fn mean(&self) -> f64 {
        self.inner.mean
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "PeerStats.median")]
    #[getter]
    fn median(&self) -> f64 {
        self.inner.median
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "PeerStats.std_dev")]
    #[getter]
    fn std_dev(&self) -> f64 {
        self.inner.std_dev
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "PeerStats.min")]
    #[getter]
    fn min(&self) -> f64 {
        self.inner.min
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "PeerStats.max")]
    #[getter]
    fn max(&self) -> f64 {
        self.inner.max
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "PeerStats.q1")]
    #[getter]
    fn q1(&self) -> f64 {
        self.inner.q1
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "PeerStats.q3")]
    #[getter]
    fn q3(&self) -> f64 {
        self.inner.q3
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "PeerStats.iqr")]
    #[getter]
    fn iqr(&self) -> f64 {
        self.inner.iqr
    }
}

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

crate::bindings::macros::serde_repr!(PyRegressionResult, "RegressionResult", field_order);

#[pymethods]
impl PyRegressionResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "RegressionResult.intercept")]
    #[getter]
    fn intercept(&self) -> f64 {
        self.inner.intercept
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "RegressionResult.slope")]
    #[getter]
    fn slope(&self) -> f64 {
        self.inner.slope
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "RegressionResult.r_squared")]
    #[getter]
    fn r_squared(&self) -> f64 {
        self.inner.r_squared
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "RegressionResult.fitted_value")]
    #[getter]
    fn fitted_value(&self) -> f64 {
        self.inner.fitted_value
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "RegressionResult.residual")]
    #[getter]
    fn residual(&self) -> f64 {
        self.inner.residual
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "RegressionResult.n")]
    #[getter]
    fn n(&self) -> usize {
        self.inner.n
    }
}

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

crate::bindings::macros::serde_repr!(PyDimensionScore, "DimensionScore");
crate::bindings::macros::wire_methods!(
    PyDimensionScore,
    DimensionScore,
    "DimensionScore",
    module = "finstack_quant.statements_analytics._comps.scoring"
);

#[pymethods]
impl PyDimensionScore {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "DimensionScore.label")]
    #[getter]
    fn label(&self) -> &str {
        &self.inner.label
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "DimensionScore.percentile")]
    #[getter]
    fn percentile(&self) -> f64 {
        self.inner.percentile
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "DimensionScore.z_score")]
    #[getter]
    fn z_score(&self) -> f64 {
        self.inner.z_score
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "DimensionScore.regression_residual")]
    #[getter]
    fn regression_residual(&self) -> Option<f64> {
        self.inner.regression_residual
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "DimensionScore.r_squared")]
    #[getter]
    fn r_squared(&self) -> Option<f64> {
        self.inner.r_squared
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "DimensionScore.weight")]
    #[getter]
    fn weight(&self) -> f64 {
        self.inner.weight
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "RelativeValueResult")]
#[pyclass(
    name = "RelativeValueResult",
    module = "finstack_quant.statements_analytics",
    from_py_object
)]
#[derive(Clone)]
pub struct PyRelativeValueResult {
    pub(crate) inner: RelativeValueResult,
}

#[pymethods]
impl PyRelativeValueResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "RelativeValueResult.company_id")]
    #[getter]
    fn company_id(&self) -> &str {
        self.inner.company_id.as_str()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "RelativeValueResult.composite_score")]
    #[getter]
    fn composite_score(&self) -> f64 {
        self.inner.composite_score
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "RelativeValueResult.dimensions")]
    #[getter]
    fn dimensions(&self) -> Vec<PyDimensionScore> {
        self.inner
            .dimensions
            .iter()
            .cloned()
            .map(|inner| PyDimensionScore { inner })
            .collect()
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "RelativeValueResult.confidence")]
    #[getter]
    fn confidence(&self) -> f64 {
        self.inner.confidence
    }

    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.statements_analytics._comps.scoring", "RelativeValueResult.peer_count")]
    #[getter]
    fn peer_count(&self) -> usize {
        self.inner.peer_count
    }

    fn __repr__(&self) -> String {
        format!(
            "RelativeValueResult(company_id='{}', composite_score={}, confidence={}, peer_count={}, dimensions={})",
            self.inner.company_id,
            self.inner.composite_score,
            self.inner.confidence,
            self.inner.peer_count,
            self.inner.dimensions.len()
        )
    }
}

wire_methods!(
    PyRelativeValueResult,
    RelativeValueResult,
    "RelativeValueResult",
    module = "finstack_quant.statements_analytics._comps.scoring"
);

impl PyRelativeValueResult {
    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table())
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
    crate::bindings::module_utils::py_to_serde(py, dimensions, "dimensions")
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
    let inner = core_score(&peer_set, &dims).map_err(core_to_py)?;
    Ok(PyRelativeValueResult { inner })
}
