//! Result types for Monte Carlo simulations.

use crate::bindings::core::money::PyMoney;
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::macros::{py_getters, serde_repr, tabular_methods, wire_methods};
use crate::bindings::pydoc::pydoc;
use crate::bindings::table_builders::TableBuilder;
use crate::errors::value_error;
use finstack_quant_models::monte_carlo::greeks::lrm::LrmGreeks;
use finstack_quant_models::monte_carlo::pricer::lsmc::{ExerciseBoundaryPoint, LsmcResult};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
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
}

#[pymethods]
impl PyPathSummary {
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
        let index = match factor {
            None => 0,
            Some(factor) => match factor.extract::<String>() {
                Ok(name) => self
                    .inner
                    .factor_names
                    .iter()
                    .position(|candidate| candidate == &name)
                    .ok_or_else(|| crate::errors::key_error(name))?,
                Err(_) => factor
                    .cast::<PyInt>()?
                    .extract::<usize>()
                    .ok()
                    .ok_or_else(|| crate::errors::index_error("factor index out of bounds"))?,
            },
        };
        let values = self
            .inner
            .terminal_values(index)
            .map_err(crate::errors::core_to_py)?
            .ok_or_else(|| crate::errors::index_error("factor index out of bounds"))?;
        Ok(PyArray1::from_vec(py, values))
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

impl PyPathSummary {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let [paths, times, dim] = self.inner.validate().map_err(crate::errors::core_to_py)?;
        let summary = &self.inner;
        let total = paths * times;
        let mut path_col = Vec::with_capacity(total);
        let mut time_col = Vec::with_capacity(total);
        for p in 0..paths {
            let p_i64 =
                i64::try_from(p).map_err(|e| value_error(format!("path index overflow: {e}")))?;
            for &t in &summary.times {
                path_col.push(p_i64);
                time_col.push(t);
            }
        }
        let mut builder = TableBuilder::new()
            .i64("path", path_col)?
            .f64("time", time_col)?;
        for (factor, name) in summary.factor_names.iter().enumerate() {
            let column: Vec<f64> = summary
                .values
                .iter()
                .skip(factor)
                .step_by(dim)
                .copied()
                .collect();
            builder = builder.f64(name, column)?;
        }
        builder.build()
    }
}

tabular_methods!(
    PyPathSummary,
    "PathSummary",
    module = "finstack_quant.models.monte_carlo._results",
    index = ["path", "time"]
);
wire_methods!(
    PyPathSummary,
    PathSummary,
    "PathSummary",
    module = "finstack_quant.models.monte_carlo._results",
    validate
);

#[doc = pydoc!("finstack_quant.models.monte_carlo._results", "MoneyEstimate")]
#[pyclass(
    name = "MoneyEstimate",
    module = "finstack_quant.models.monte_carlo",
    frozen
)]
pub struct PyMoneyEstimate {
    inner: MoneyEstimate,
}

impl PyMoneyEstimate {
    pub(super) fn from_inner(inner: MoneyEstimate) -> Self {
        Self { inner }
    }
}

#[pymethods]
impl PyMoneyEstimate {
    #[doc = pydoc!("finstack_quant.models.monte_carlo._results", "MoneyEstimate.relative_stderr")]
    fn relative_stderr(&self) -> f64 {
        self.inner.relative_stderr()
    }
}

serde_repr!(PyMoneyEstimate, "MoneyEstimate");

py_getters!(PyMoneyEstimate("MoneyEstimate", module = "finstack_quant.models.monte_carlo._results") |s| {
    mean -> PyMoney = PyMoney::from_inner(s.inner.mean);
    stderr -> f64 = s.inner.stderr;
    std_dev -> Option<f64> = s.inner.std_dev;
    ci_lower -> PyMoney = PyMoney::from_inner(s.inner.ci_95.0);
    ci_upper -> PyMoney = PyMoney::from_inner(s.inner.ci_95.1);
    num_paths -> usize = s.inner.num_paths;
    num_simulated_paths -> usize = s.inner.num_simulated_paths;
    median -> Option<f64> = s.inner.median;
    percentile_25 -> Option<f64> = s.inner.percentile_25;
    percentile_75 -> Option<f64> = s.inner.percentile_75;
    min -> Option<f64> = s.inner.min;
    max -> Option<f64> = s.inner.max;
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
    median -> Option<f64> = s.inner.median;
    percentile_25 -> Option<f64> = s.inner.percentile_25;
    percentile_75 -> Option<f64> = s.inner.percentile_75;
    min -> Option<f64> = s.inner.min;
    max -> Option<f64> = s.inner.max;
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

#[pymethods]
impl PyLrmGreeks {
    fn __repr__(&self) -> String {
        format!(
            "LrmGreeks(price={}, delta={:.6}, vega={:.6}, n={})",
            self.inner.price.mean,
            self.inner.delta.mean,
            self.inner.vega.mean,
            self.inner.price.num_paths,
        )
    }
}

py_getters!(PyLrmGreeks("LrmGreeks", module = "finstack_quant.models.monte_carlo._results") |s| {
    price -> PyMoneyEstimate = PyMoneyEstimate::from_inner(s.inner.price.clone());
    delta -> PyEstimate = PyEstimate::from_inner(s.inner.delta.clone());
    vega -> PyEstimate = PyEstimate::from_inner(s.inner.vega.clone());
});

impl PyLrmGreeks {
    fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        let greeks = &self.inner;
        let price = &greeks.price;
        TableBuilder::new()
            .utf8(
                "metric",
                vec!["price".to_string(), "delta".to_string(), "vega".to_string()],
            )?
            .f64(
                "mean",
                vec![price.mean.amount(), greeks.delta.mean, greeks.vega.mean],
            )?
            .f64(
                "stderr",
                vec![price.stderr, greeks.delta.stderr, greeks.vega.stderr],
            )?
            .f64(
                "ci_lower",
                vec![
                    price.ci_95.0.amount(),
                    greeks.delta.ci_95.0,
                    greeks.vega.ci_95.0,
                ],
            )?
            .f64(
                "ci_upper",
                vec![
                    price.ci_95.1.amount(),
                    greeks.delta.ci_95.1,
                    greeks.vega.ci_95.1,
                ],
            )?
            .build()
    }
}

tabular_methods!(
    PyLrmGreeks,
    "LrmGreeks",
    module = "finstack_quant.models.monte_carlo._results",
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
    frozen,
    skip_from_py_object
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
    exercised_paths -> usize = s.inner.exercised_paths;
    continuation_coeffs -> Vec<f64> = s.inner.continuation_coeffs.clone();
});

#[doc = pydoc!("finstack_quant.models.monte_carlo._results", "LsmcResult")]
#[pyclass(
    name = "LsmcResult",
    module = "finstack_quant.models.monte_carlo",
    frozen,
    skip_from_py_object
)]
pub(super) struct PyLsmcResult {
    inner: LsmcResult,
}

crate::bindings::macros::serde_repr!(PyLsmcResult, "LsmcResult");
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

py_getters!(PyLsmcResult("LsmcResult", module = "finstack_quant.models.monte_carlo._results") |s| {
    estimate -> PyMoneyEstimate = PyMoneyEstimate::from_inner(s.inner.estimate.clone());
    exercise_boundary -> Vec<PyExerciseBoundaryPoint> = s
        .inner
        .exercise_boundary
        .iter()
        .cloned()
        .map(|inner| PyExerciseBoundaryPoint { inner })
        .collect();
});

pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyPathSummary>()?;
    m.add_class::<PyLrmGreeks>()?;
    m.add_class::<PyMoneyEstimate>()?;
    m.add_class::<PyExerciseBoundaryPoint>()?;
    m.add_class::<PyLsmcResult>()?;
    m.add_class::<PyEstimate>()?;
    Ok(())
}
