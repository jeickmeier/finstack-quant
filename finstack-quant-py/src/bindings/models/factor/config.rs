//! Factor-model covariance matrix and configuration wrappers.

use super::definitions::PyFactorDefinition;
use super::risk::functions::PyRiskMeasure;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::{LabeledSquareMatrix, extract_labeled_square_dataframe};
use crate::bindings::json_bridge::{opt_py_to_serde, py_to_serde};
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, value_error};
use finstack_quant_factor::{FactorCovarianceMatrix, FactorId, FactorModelConfig};
use numpy::{PyArray2, PyArrayMethods};
use pyo3::prelude::*;

#[doc = pydoc!("finstack_quant.models.factor._config", "FactorCovarianceMatrix")]
#[pyclass(
    name = "FactorCovarianceMatrix",
    module = "finstack_quant.models.factor",
    frozen,
    eq
)]
#[derive(Clone, PartialEq)]
pub struct PyFactorCovarianceMatrix {
    pub(crate) inner: FactorCovarianceMatrix,
}

impl PyFactorCovarianceMatrix {
    pub(crate) fn from_inner(inner: FactorCovarianceMatrix) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyFactorCovarianceMatrix {
    #[doc = pydoc!("finstack_quant.models.factor._config", "FactorCovarianceMatrix.__init__")]
    #[new]
    #[pyo3(signature = (factor_ids, data))]
    fn new(factor_ids: Vec<String>, data: &Bound<'_, PyAny>) -> PyResult<Self> {
        let flat = crate::bindings::matrix_input::extract_labeled_square_matrix(
            data,
            &factor_ids,
            &factor_ids,
            "data",
        )?;
        let ids: Vec<FactorId> = factor_ids.into_iter().map(FactorId::new).collect();
        let inner = FactorCovarianceMatrix::new(ids, flat).map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = pydoc!("finstack_quant.models.factor._config", "FactorCovarianceMatrix.from_dataframe")]
    #[staticmethod]
    fn from_dataframe(df: &Bound<'_, PyAny>) -> PyResult<Self> {
        let LabeledSquareMatrix {
            row_labels,
            column_labels,
            data,
        } = extract_labeled_square_dataframe(df)?;
        if row_labels != column_labels {
            return Err(value_error(
                "DataFrame row and column factor identifiers must match in order",
            ));
        }
        let ids = column_labels.into_iter().map(FactorId::new).collect();
        let inner = FactorCovarianceMatrix::new(ids, data).map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = pydoc!("finstack_quant.models.factor._config", "FactorCovarianceMatrix.variance")]
    fn variance(&self, factor_id: &str) -> f64 {
        self.inner.variance(&FactorId::new(factor_id))
    }

    #[doc = pydoc!("finstack_quant.models.factor._config", "FactorCovarianceMatrix.variance_table")]
    fn variance_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.variance_table().map_err(core_to_py)?)
    }

    #[doc = pydoc!("finstack_quant.models.factor._config", "FactorCovarianceMatrix.covariance")]
    fn covariance(&self, lhs: &str, rhs: &str) -> f64 {
        self.inner
            .covariance(&FactorId::new(lhs), &FactorId::new(rhs))
    }

    #[doc = pydoc!("finstack_quant.models.factor._config", "FactorCovarianceMatrix.correlation")]
    fn correlation(&self, lhs: &str, rhs: &str) -> f64 {
        self.inner
            .correlation(&FactorId::new(lhs), &FactorId::new(rhs))
    }

    #[doc = pydoc!("finstack_quant.models.factor._config", "FactorCovarianceMatrix.to_numpy")]
    #[pyo3(text_signature = "($self)")]
    fn to_numpy<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<f64>>> {
        let n = self.inner.n_factors();
        let flat = PyArray2::<f64>::zeros(py, [n, n], false);
        {
            let mut view = flat.readwrite();
            let mut target = view.as_array_mut();
            for (i, row) in target.rows_mut().into_iter().enumerate() {
                for (j, cell) in row.into_iter().enumerate() {
                    *cell = self.inner.covariance_at(i, j);
                }
            }
        }
        Ok(flat)
    }
}

serde_repr!(PyFactorCovarianceMatrix, "FactorCovarianceMatrix");

py_getters!(PyFactorCovarianceMatrix("FactorCovarianceMatrix", module = "finstack_quant.models.factor._config") |s| {
    n_factors -> usize = s.inner.n_factors();
    factor_ids -> Vec<String> = s
        .inner
        .factor_ids()
        .iter()
        .map(ToString::to_string)
        .collect();
    data -> Vec<f64> = s.inner.as_slice().to_vec();
});

impl PyFactorCovarianceMatrix {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyFactorCovarianceMatrix,
    "FactorCovarianceMatrix",
    module = "finstack_quant.models.factor._config",
    unnamed_index = "factor_id"
);

wire_methods!(
    PyFactorCovarianceMatrix,
    FactorCovarianceMatrix,
    "FactorCovarianceMatrix",
    module = "finstack_quant.models.factor._config"
);

#[doc = pydoc!("finstack_quant.models.factor._config", "FactorModelConfig")]
#[pyclass(
    name = "FactorModelConfig",
    module = "finstack_quant.models.factor",
    frozen
)]
#[derive(Clone)]
pub struct PyFactorModelConfig {
    pub(crate) inner: FactorModelConfig,
}

impl PyFactorModelConfig {
    pub(crate) fn from_inner(inner: FactorModelConfig) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyFactorModelConfig {
    #[doc = pydoc!("finstack_quant.models.factor._config", "FactorModelConfig.__init__")]
    #[new]
    #[pyo3(signature = (factors, covariance, matching, *, risk_measure=None, bump_config=None, unmatched_policy=None))]
    fn new(
        py: Python<'_>,
        factors: Vec<PyRef<'_, PyFactorDefinition>>,
        covariance: PyRef<'_, PyFactorCovarianceMatrix>,
        matching: &Bound<'_, PyAny>,
        risk_measure: Option<&Bound<'_, PyAny>>,
        bump_config: Option<&Bound<'_, PyAny>>,
        unmatched_policy: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let inner = FactorModelConfig::new(
            factors.iter().map(|factor| factor.inner.clone()).collect(),
            covariance.inner.clone(),
            py_to_serde(py, matching, "matching")?,
            super::risk::functions::extract_risk_measure(risk_measure)?,
            opt_py_to_serde(py, bump_config, "bump_config")?,
            opt_py_to_serde(py, unmatched_policy, "unmatched_policy")?,
        )
        .map_err(core_to_py)?;
        Ok(Self { inner })
    }

    #[doc = pydoc!("finstack_quant.models.factor._config", "FactorModelConfig.validate")]
    fn validate(&self) -> PyResult<()> {
        self.inner.validate().map_err(core_to_py)
    }
}

serde_repr!(PyFactorModelConfig, "FactorModelConfig");

py_getters!(PyFactorModelConfig("FactorModelConfig", module = "finstack_quant.models.factor._config") |s| {
    n_factors -> usize = s.inner.factors.len();
    factor_ids -> Vec<String> = s
        .inner
        .factors
        .iter()
        .map(|factor| factor.id.to_string())
        .collect();
    covariance -> PyFactorCovarianceMatrix =
        PyFactorCovarianceMatrix::from_inner(s.inner.covariance.clone());
    factors -> Vec<PyFactorDefinition> = s
        .inner
        .factors
        .iter()
        .cloned()
        .map(|inner| PyFactorDefinition { inner })
        .collect();
    risk_measure -> PyRiskMeasure = PyRiskMeasure::from_inner(s.inner.risk_measure);
    unmatched_policy -> Option<String> =
        s.inner.unmatched_policy.map(|policy| policy.to_string());
});

serde_getters!(
    PyFactorModelConfig(
        "FactorModelConfig",
        module = "finstack_quant.models.factor._config"
    ) | s
        | {
            matching = &s.inner.matching;
        }
);

py_py_getters!(PyFactorModelConfig("FactorModelConfig", module = "finstack_quant.models.factor._config") |s, py, 'py| {
    bump_config -> PyResult<Option<Bound<'py, PyAny>>> = crate::bindings::json_bridge::opt_serde_to_py(py, s
        .inner
        .bump_config
        .as_ref());
});

wire_methods!(
    PyFactorModelConfig,
    FactorModelConfig,
    "FactorModelConfig",
    module = "finstack_quant.models.factor._config",
    validate
);
