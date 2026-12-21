//! Inference on portfolio metrics, strategy selection and investment signals.

use super::input::{model_rows, py_to_serde, vector};
use super::{diagnostics::metric_value, estimators::design};
use crate::bindings::dataframe_utils::integer;
use crate::bindings::json_bridge::serde_to_py;
use crate::bindings::pydoc::pydoc;
use crate::errors::{core_to_py, type_error};
use finstack_quant_econ as econ;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyString};

fn call_joint(
    metric: &Bound<'_, PyAny>,
    sample: &[f64],
    width: usize,
) -> PyResult<econ::MetricValues> {
    let rows: Vec<_> = sample.chunks_exact(width).collect();
    let result = metric.call1((rows,))?;
    if let Ok(values) = result.cast::<PyDict>() {
        let named = values
            .iter()
            .map(|(key, value)| Ok((key.extract::<String>()?, metric_value(&value)?)))
            .collect::<PyResult<_>>()?;
        Ok(econ::MetricValues::Named(named))
    } else {
        Ok(econ::MetricValues::Scalar(metric_value(&result)?))
    }
}

#[doc = pydoc!("finstack_quant.econ._research", "joint_metric_test")]
#[pyfunction]
pub(super) fn joint_metric_test<'py>(
    py: Python<'py>,
    data: &Bound<'py, PyAny>,
    metric: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    if !metric.is_callable() {
        return Err(type_error("metric must be callable"));
    }
    let spec: econ::JointMetricSpec = py_to_serde(py, spec, "JointMetricSpec")?;
    let data = model_rows(data, "data", spec.names.len())?;
    // Preserve the callback's original exception and traceback on early exit.
    let mut callback_error = None;
    let evaluate = |sample: &[f64]| {
        call_joint(metric, sample, spec.names.len()).map_err(|error| {
            callback_error = Some(error);
            finstack_quant_core::Error::Validation("Python metric failed".into())
        })
    };
    let test = econ::joint_metric_test(&data, evaluate, &spec)
        .map_err(|error| callback_error.unwrap_or_else(|| core_to_py(error)))?;
    serde_to_py(py, &test)
}

#[doc = pydoc!("finstack_quant.econ._research", "adjust_p_values")]
#[pyfunction]
pub(super) fn adjust_p_values<'py>(
    py: Python<'py>,
    p_values: &Bound<'py, PyAny>,
    adjustment: &Bound<'py, PyString>,
) -> PyResult<Vec<f64>> {
    let p_values = vector(p_values, "p_values")?;
    let adjustment: econ::PValueAdjustment = py_to_serde(py, adjustment, "adjustment")?;
    py.detach(|| econ::adjust_p_values(&p_values, adjustment))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._research", "deflated_sharpe")]
#[pyfunction]
pub(super) fn deflated_sharpe<'py>(
    py: Python<'py>,
    returns: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let returns = vector(returns, "returns")?;
    let spec: econ::DeflatedSharpeSpec = py_to_serde(py, spec, "DeflatedSharpeSpec")?;
    let result = py
        .detach(|| econ::deflated_sharpe(&returns, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._research", "trial_std_dev")]
#[pyfunction]
pub(super) fn trial_std_dev(py: Python<'_>, returns: &Bound<'_, PyAny>) -> PyResult<f64> {
    let (returns, _, trials) = super::input::matrix(returns, "returns")?;
    py.detach(|| econ::trial_std_dev(&returns, trials))
        .map_err(core_to_py)
}

#[doc = pydoc!("finstack_quant.econ._research", "reality_check")]
#[pyfunction]
pub(super) fn reality_check<'py>(
    py: Python<'py>,
    benchmark: &Bound<'py, PyAny>,
    losses: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let benchmark = vector(benchmark, "benchmark")?;
    let spec: econ::SelectionSpec = py_to_serde(py, spec, "SelectionSpec")?;
    let losses = design(losses, "losses", benchmark.len(), spec.names.len())?;
    let result = py
        .detach(|| econ::reality_check(&benchmark, &losses, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._research", "spa_test")]
#[pyfunction]
pub(super) fn spa_test<'py>(
    py: Python<'py>,
    benchmark: &Bound<'py, PyAny>,
    losses: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let benchmark = vector(benchmark, "benchmark")?;
    let spec: econ::SelectionSpec = py_to_serde(py, spec, "SelectionSpec")?;
    let losses = design(losses, "losses", benchmark.len(), spec.names.len())?;
    let result = py
        .detach(|| econ::spa_test(&benchmark, &losses, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._research", "wald_test")]
#[pyfunction]
pub(super) fn wald_test<'py>(
    py: Python<'py>,
    fit: &Bound<'py, PyDict>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let fit: econ::LinearFit = py_to_serde(py, fit, "LinearFit")?;
    let spec: econ::WaldSpec = py_to_serde(py, spec, "WaldSpec")?;
    let result = py
        .detach(|| econ::wald_test(&fit, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._research", "rolling_linear")]
#[pyfunction]
pub(super) fn rolling_linear<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    y: &Bound<'py, PyAny>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let y = vector(y, "y")?;
    let spec: econ::RollingSpec = py_to_serde(py, spec, "RollingSpec")?;
    let x = design(x, "x", y.len(), spec.names.len())?;
    let result = py
        .detach(|| econ::rolling_linear(&x, &y, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._research", "chow_test")]
#[pyfunction]
pub(super) fn chow_test<'py>(
    py: Python<'py>,
    x: &Bound<'py, PyAny>,
    y: &Bound<'py, PyAny>,
    #[pyo3(from_py_with = integer)] split: usize,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let y = vector(y, "y")?;
    let spec: econ::LinearSpec = py_to_serde(py, spec, "LinearSpec")?;
    let x = design(x, "x", y.len(), spec.names.len())?;
    let result = py
        .detach(|| econ::chow_test(&x, &y, split, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._research", "cusum_test")]
#[pyfunction]
pub(super) fn cusum_test<'py>(
    py: Python<'py>,
    fit: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let fit: econ::LinearFit = py_to_serde(py, fit, "LinearFit")?;
    let result = py.detach(|| econ::cusum_test(&fit)).map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._research", "forward_returns")]
#[pyfunction]
pub(super) fn forward_returns<'py>(
    py: Python<'py>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let spec: econ::ForwardSpec = py_to_serde(py, spec, "ForwardSpec")?;
    let result = py
        .detach(|| econ::forward_returns(&spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._research", "signal_study")]
#[pyfunction]
pub(super) fn signal_study<'py>(
    py: Python<'py>,
    panel: &Bound<'py, PyDict>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let panel: econ::ForwardReturns = py_to_serde(py, panel, "ForwardReturns")?;
    let spec: econ::SignalSpec = py_to_serde(py, spec, "SignalSpec")?;
    let result = py
        .detach(|| econ::signal_study(&panel, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._research", "fama_macbeth")]
#[pyfunction]
pub(super) fn fama_macbeth<'py>(
    py: Python<'py>,
    panel: &Bound<'py, PyDict>,
    spec: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let panel: econ::ForwardReturns = py_to_serde(py, panel, "ForwardReturns")?;
    let spec: econ::FamaMacBethSpec = py_to_serde(py, spec, "FamaMacBethSpec")?;
    let result = py
        .detach(|| econ::fama_macbeth(&panel, &spec))
        .map_err(core_to_py)?;
    serde_to_py(py, &result)
}

#[doc = pydoc!("finstack_quant.econ._research", "signal_study_table")]
#[pyfunction]
pub(super) fn signal_study_table(
    py: Python<'_>,
    study: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, study, "SignalStudy", econ::SignalStudy::to_table)
}

#[doc = pydoc!("finstack_quant.econ._research", "fama_macbeth_table")]
#[pyfunction]
pub(super) fn fama_macbeth_table(
    py: Python<'_>,
    fit: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "FamaMacBethFit", econ::FamaMacBethFit::to_table)
}

#[doc = pydoc!("finstack_quant.econ._research", "joint_metric_table")]
#[pyfunction]
pub(super) fn joint_metric_table(
    py: Python<'_>,
    fit: &Bound<'_, PyAny>,
) -> PyResult<crate::bindings::core::table::PyArrowTable> {
    super::input::table(py, fit, "JointMetricTest", econ::JointMetricTest::to_table)
}
