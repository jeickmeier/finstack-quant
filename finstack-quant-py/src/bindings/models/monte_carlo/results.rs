//! Result types for Monte Carlo simulations.

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{
    plot_accessor, py_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::bindings::models::capture::PyPricingCapture;
use crate::bindings::pydoc::pydoc;
use finstack_quant_models::monte_carlo::greeks::lrm::LrmGreeks;
use finstack_quant_models::monte_carlo::pricer::lsmc::{ExerciseBoundaryPoint, LsmcResult};
use finstack_quant_models::monte_carlo::results::{MoneyEstimate, MonteCarloResult};
use finstack_quant_models::monte_carlo::simulate::PathSummary;
use numpy::{PyArray1, PyArray3, PyArrayMethods};
use pyo3::prelude::*;
use pyo3::types::PyInt;

#[doc = pydoc!("finstack_quant.models.monte_carlo._results", "PathSummary")]
#[pyclass(
    name = "PathSummary",
    module = "finstack_quant.models.monte_carlo",
    frozen
)]
pub struct PyPathSummary {
    pub(crate) inner: PathSummary,
}

impl PyPathSummary {
    pub(super) fn from_inner(inner: PathSummary) -> Self {
        Self { inner }
    }

    /// Resolve an optional factor name or index to a column (first factor when omitted).
    fn factor_index(&self, factor: Option<&Bound<'_, PyAny>>) -> PyResult<usize> {
        Ok(match factor {
            None => 0,
            Some(factor) => match factor.extract::<String>() {
                Ok(name) => self
                    .inner
                    .factor_names
                    .iter()
                    .position(|candidate| candidate == &name)
                    .ok_or_else(|| crate::errors::key_error(name))?,
                Err(_) => {
                    if crate::bindings::dataframe_utils::is_bool_scalar(factor) {
                        return Err(crate::errors::type_error(
                            "factor index must be an int or str, not bool",
                        ));
                    }
                    factor
                        .cast::<PyInt>()?
                        .extract::<usize>()
                        .ok()
                        .ok_or_else(|| crate::errors::index_error("factor index out of bounds"))?
                }
            },
        })
    }
}

#[pymethods]
impl PyPathSummary {
    #[getter]
    #[doc = pydoc!("finstack_quant.models.monte_carlo._results", "PathSummary.replay")]
    fn replay<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.replay)
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._results", "PathSummary.to_numpy")]
    fn to_numpy<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray3<f64>>> {
        let shape = self.inner.validate().map_err(crate::errors::core_to_py)?;
        PyArray1::from_vec(py, self.inner.values.clone()).reshape(shape)
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._results", "PathSummary.terminal_values")]
    #[pyo3(signature = (factor=None))]
    fn terminal_values<'py>(
        &self,
        py: Python<'py>,
        factor: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Bound<'py, PyArray1<f64>>> {
        let index = self.factor_index(factor)?;
        let values = self
            .inner
            .terminal_values(index)
            .map_err(crate::errors::core_to_py)?
            .ok_or_else(|| crate::errors::index_error("factor index out of bounds"))?;
        Ok(PyArray1::from_vec(py, values))
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._results", "PathSummary.strong_error")]
    #[pyo3(signature = (reference, factor=None))]
    #[pyo3(text_signature = "($self, reference, factor=None)")]
    fn strong_error(
        &self,
        reference: PyRef<'_, PyPathSummary>,
        factor: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<f64> {
        let index = self.factor_index(factor)?;
        if index >= self.inner.dim {
            return Err(crate::errors::index_error("factor index out of bounds"));
        }
        self.inner
            .strong_error(&reference.inner, index)
            .map_err(crate::errors::core_to_py)
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._results", "PathSummary.statistics")]
    #[pyo3(text_signature = "($self, quantiles)")]
    fn statistics(&self, quantiles: Vec<f64>) -> PyResult<PyArrowTable> {
        let table = self
            .inner
            .statistics(&quantiles)
            .map_err(crate::errors::core_to_py)?;
        PyArrowTable::from_envelope(&table)
    }

    fn __repr__(&self) -> String {
        format!(
            "PathSummary(paths={}, points={}, factors={:?})",
            self.inner.num_simulated_paths,
            self.inner.times.len(),
            self.inner.factor_names
        )
    }
}

py_getters!(PyPathSummary("PathSummary", module = "finstack_quant.models.monte_carlo._results") |s| {
    num_paths -> usize = s.inner.num_paths;
    num_simulated_paths -> usize = s.inner.num_simulated_paths;
    dim -> usize = s.inner.dim;
    times -> Vec<f64> = s.inner.times.clone();
    factor_names -> Vec<String> = s.inner.factor_names.clone();
    values -> Vec<f64> = s.inner.values.clone();
});

tabular_methods!(
    PyPathSummary,
    "PathSummary",
    module = "finstack_quant.models.monte_carlo._results",
    table = to_table,
    index = ["path", "time"]
);
plot_accessor!(
    PyPathSummary,
    "PathSummary",
    module = "finstack_quant.models.monte_carlo._results"
);

wire_methods!(
    PyPathSummary,
    PathSummary,
    "PathSummary",
    module = "finstack_quant.models.monte_carlo._results",
    validate
);

#[doc = pydoc!("finstack_quant.models.monte_carlo._results", "MonteCarloResult")]
#[pyclass(
    name = "MonteCarloResult",
    module = "finstack_quant.models.monte_carlo",
    frozen
)]
pub(super) struct PyMonteCarloResult {
    inner: MonteCarloResult,
}

impl PyMonteCarloResult {
    pub(super) fn from_inner(inner: MonteCarloResult) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyMonteCarloResult {
    fn __repr__(&self) -> String {
        let estimate = &self.inner.estimate;
        format!(
            "MonteCarloResult(mean={}, num_paths={}, num_simulated_paths={}, capture={})",
            estimate.mean,
            estimate.num_paths,
            estimate.num_simulated_paths,
            crate::bindings::repr_support::py_bool(self.inner.capture.is_some())
        )
    }
}

#[pymethods]
impl PyMonteCarloResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.models.monte_carlo._results", "MonteCarloResult.capture")]
    #[getter]
    fn capture(slf: &Bound<'_, Self>) -> Option<PyPricingCapture> {
        PyPricingCapture::from_parent(slf, |owner| owner.get().inner.capture.as_ref())
    }
}

py_getters!(PyMonteCarloResult("MonteCarloResult", module = "finstack_quant.models.monte_carlo._results") |s| {
    estimate -> PyMoneyEstimate = PyMoneyEstimate::from_inner(s.inner.estimate.clone());
});
crate::bindings::macros::serde_getters!(
    PyMonteCarloResult(
        "MonteCarloResult",
        module = "finstack_quant.models.monte_carlo._results"
    ) | s
        | {
            run = &s.inner.run;
            replay = &s.inner.replay;
        }
);
wire_methods!(
    PyMonteCarloResult,
    MonteCarloResult,
    "MonteCarloResult",
    module = "finstack_quant.models.monte_carlo._results"
);

#[doc = pydoc!("finstack_quant.models.monte_carlo._results", "MoneyEstimate")]
#[pyclass(
    name = "MoneyEstimate",
    module = "finstack_quant.models.monte_carlo",
    frozen
)]
pub struct PyMoneyEstimate {
    pub(super) inner: MoneyEstimate,
}

impl PyMoneyEstimate {
    pub(crate) fn from_inner(inner: MoneyEstimate) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyMoneyEstimate {
    #[getter]
    #[doc = pydoc!("finstack_quant.models.monte_carlo._results", "MoneyEstimate.sampling")]
    fn sampling<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::bindings::json_bridge::serde_to_py(py, &self.inner.sampling)
    }

    #[doc = pydoc!("finstack_quant.models.monte_carlo._results", "MoneyEstimate.relative_stderr")]
    fn relative_stderr(&self) -> Option<f64> {
        self.inner.relative_stderr()
    }
}

serde_repr!(PyMoneyEstimate, "MoneyEstimate");

py_getters!(PyMoneyEstimate("MoneyEstimate", module = "finstack_quant.models.monte_carlo._results") |s| {
    mean -> PyMoney = PyMoney::from_inner(s.inner.mean);
    stderr -> Option<f64> = s.inner.stderr;
    std_dev -> Option<f64> = s.inner.std_dev;
    ci_lower -> Option<PyMoney> = s.inner.ci_95.map(|ci| PyMoney::from_inner(ci.0));
    ci_upper -> Option<PyMoney> = s.inner.ci_95.map(|ci| PyMoney::from_inner(ci.1));
    num_paths -> usize = s.inner.num_paths;
    num_simulated_paths -> usize = s.inner.num_simulated_paths;
});

wire_methods!(
    PyMoneyEstimate,
    MoneyEstimate,
    "MoneyEstimate",
    module = "finstack_quant.models.monte_carlo._results"
);

#[doc = pydoc!("finstack_quant.models.monte_carlo._results", "Estimate")]
#[pyclass(
    name = "Estimate",
    module = "finstack_quant.models.monte_carlo",
    frozen
)]
pub struct PyEstimate {
    inner: finstack_quant_models::monte_carlo::estimate::Estimate,
}

impl PyEstimate {
    pub(super) fn from_inner(
        inner: finstack_quant_models::monte_carlo::estimate::Estimate,
    ) -> Self {
        Self { inner }
    }
}

serde_repr!(PyEstimate, "Estimate");

py_getters!(PyEstimate("Estimate", module = "finstack_quant.models.monte_carlo._results") |s| {
    mean -> f64 = s.inner.mean;
    stderr -> f64 = s.inner.stderr;
    std_dev -> Option<f64> = s.inner.std_dev;
    ci_lower -> f64 = s.inner.ci_95.0;
    ci_upper -> f64 = s.inner.ci_95.1;
    num_paths -> usize = s.inner.num_paths;
    num_simulated_paths -> usize = s.inner.num_simulated_paths;
});

wire_methods!(
    PyEstimate,
    finstack_quant_models::monte_carlo::estimate::Estimate,
    "Estimate",
    module = "finstack_quant.models.monte_carlo._results"
);

#[doc = pydoc!("finstack_quant.models.monte_carlo._results", "LrmGreeks")]
#[pyclass(
    name = "LrmGreeks",
    module = "finstack_quant.models.monte_carlo",
    frozen
)]
pub struct PyLrmGreeks {
    pub(crate) inner: LrmGreeks,
}

impl PyLrmGreeks {
    pub(super) fn from_inner(inner: LrmGreeks) -> Self {
        Self { inner }
    }
}

serde_repr!(PyLrmGreeks, "LrmGreeks", field_order);
crate::bindings::macros::serde_getters!(
    PyLrmGreeks(
        "LrmGreeks",
        module = "finstack_quant.models.monte_carlo._results"
    ) | s
        | {
            price_distribution = &s.inner.price_distribution;
            run = &s.inner.run;
        }
);

py_getters!(PyLrmGreeks("LrmGreeks", module = "finstack_quant.models.monte_carlo._results") |s| {
    price -> PyMoneyEstimate = PyMoneyEstimate::from_inner(s.inner.price.clone());
    delta -> PyEstimate = PyEstimate::from_inner(s.inner.delta.clone());
    vega -> PyEstimate = PyEstimate::from_inner(s.inner.vega.clone());
});

tabular_methods!(
    PyLrmGreeks,
    "LrmGreeks",
    module = "finstack_quant.models.monte_carlo._results",
    table = to_table,
    unnamed_index = "metric"
);
wire_methods!(
    PyLrmGreeks,
    LrmGreeks,
    "LrmGreeks",
    module = "finstack_quant.models.monte_carlo._results"
);

#[doc = pydoc!("finstack_quant.models.monte_carlo._results", "ExerciseBoundaryPoint")]
#[pyclass(
    name = "ExerciseBoundaryPoint",
    module = "finstack_quant.models.monte_carlo",
    frozen
)]
pub(super) struct PyExerciseBoundaryPoint {
    inner: ExerciseBoundaryPoint,
}

crate::bindings::macros::serde_repr!(PyExerciseBoundaryPoint, "ExerciseBoundaryPoint");
wire_methods!(
    PyExerciseBoundaryPoint,
    ExerciseBoundaryPoint,
    "ExerciseBoundaryPoint",
    module = "finstack_quant.models.monte_carlo._results"
);

py_getters!(PyExerciseBoundaryPoint("ExerciseBoundaryPoint", module = "finstack_quant.models.monte_carlo._results") |s| {
    step -> usize = s.inner.step;
    time -> f64 = s.inner.time;
    critical_spot -> Option<f64> = s.inner.critical_spot;
    itm_paths -> usize = s.inner.itm_paths;
    itm_groups -> usize = s.inner.itm_groups;
    continue_only -> bool = s.inner.continue_only;
    column_scales -> Vec<f64> = s.inner.column_scales.clone();
    response_scale -> Option<f64> = s.inner.response_scale;
    rank_ratio -> Option<f64> = s.inner.rank_ratio;
    exercised_paths -> usize = s.inner.exercised_paths;
    continuation_coeffs -> Vec<f64> = s.inner.continuation_coeffs.clone();
});

#[doc = pydoc!("finstack_quant.models.monte_carlo._results", "LsmcResult")]
#[pyclass(
    name = "LsmcResult",
    module = "finstack_quant.models.monte_carlo",
    frozen
)]
pub(super) struct PyLsmcResult {
    inner: LsmcResult,
}

crate::bindings::macros::serde_repr!(PyLsmcResult, "LsmcResult");
plot_accessor!(
    PyLsmcResult,
    "LsmcResult",
    module = "finstack_quant.models.monte_carlo._results"
);

wire_methods!(
    PyLsmcResult,
    LsmcResult,
    "LsmcResult",
    module = "finstack_quant.models.monte_carlo._results"
);

impl PyLsmcResult {
    pub(super) fn from_inner(inner: LsmcResult) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyLsmcResult {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.models.monte_carlo._results", "LsmcResult.capture")]
    #[getter]
    fn capture(slf: &Bound<'_, Self>) -> Option<PyPricingCapture> {
        PyPricingCapture::from_parent(slf, |owner| owner.get().inner.capture.as_ref())
    }
}

py_getters!(PyLsmcResult("LsmcResult", module = "finstack_quant.models.monte_carlo._results") |s| {
    estimate -> PyMoneyEstimate = PyMoneyEstimate::from_inner(s.inner.estimate.clone());
    training_groups -> usize = s.inner.training_groups;
    training_simulated_paths -> usize = s.inner.training_simulated_paths;
    exercised_at_start -> bool = s.inner.exercised_at_start;
    deterministic_step -> Option<usize> = s.inner.deterministic_step;
    pricing_start -> Option<u64> = s.inner.pricing_start;
    basis_degree -> usize = s.inner.basis_degree;
    rank_tolerance -> f64 = s.inner.rank_tolerance;
    exercise_boundary -> Vec<PyExerciseBoundaryPoint> = s
        .inner
        .exercise_boundary
        .iter()
        .cloned()
        .map(|inner| PyExerciseBoundaryPoint { inner })
        .collect();
});

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyPathSummary>()?;
    m.add_class::<PyLrmGreeks>()?;
    m.add_class::<PyMoneyEstimate>()?;
    m.add_class::<PyMonteCarloResult>()?;
    m.add_class::<PyExerciseBoundaryPoint>()?;
    m.add_class::<PyLsmcResult>()?;
    m.add_class::<PyEstimate>()?;
    Ok(())
}
