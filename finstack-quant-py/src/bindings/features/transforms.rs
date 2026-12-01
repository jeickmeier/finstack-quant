//! Row-aligned panel feature transform Python functions.

use super::ops::{PyCrossSectionalOp, PyPairwiseOp, PyTimeSeriesOp};
use super::parse::{
    extract_exposures, extract_keys, extract_op, extract_opt_f64_vec, parse_params,
};
use crate::errors::core_to_py;
use finstack_quant_features::{CrossSectionalOp, PairwiseOp, TimeSeriesOp};
use pyo3::prelude::*;

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._transforms", "transform_timeseries")]
#[pyfunction]
#[pyo3(
    signature = (values, entity, order, op, params=None),
    text_signature = "(values, entity, order, op, params=None)"
)]
pub(super) fn transform_timeseries(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    entity: &Bound<'_, PyAny>,
    order: &Bound<'_, PyAny>,
    op: &Bound<'_, PyAny>,
    params: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<Option<f64>>> {
    let values = extract_opt_f64_vec(values, "values")?;
    let entity = extract_keys(entity, "entity")?;
    let order = extract_keys(order, "order")?;
    let op = extract_op::<PyTimeSeriesOp, TimeSeriesOp>(op, |o| o.inner)?;
    let params = parse_params(py, params, "time-series transform params")?;
    py.detach(move || {
        finstack_quant_features::transform_timeseries(&values, &entity, &order, op, params.as_ref())
    })
    .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._transforms", "transform_cross_sectional")]
#[pyfunction]
#[pyo3(
    signature = (values, time_key, op, params=None),
    text_signature = "(values, time_key, op, params=None)"
)]
pub(super) fn transform_cross_sectional(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    time_key: &Bound<'_, PyAny>,
    op: &Bound<'_, PyAny>,
    params: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<Option<f64>>> {
    let values = extract_opt_f64_vec(values, "values")?;
    let time_key = extract_keys(time_key, "time_key")?;
    let op = extract_op::<PyCrossSectionalOp, CrossSectionalOp>(op, |o| o.inner)?;
    let params = parse_params(py, params, "cross-sectional transform params")?;
    py.detach(move || {
        finstack_quant_features::transform_cross_sectional(&values, &time_key, op, params.as_ref())
    })
    .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._transforms", "transform_cross_sectional_grouped")]
#[pyfunction]
#[pyo3(
    signature = (values, time_key, groups, op, params=None),
    text_signature = "(values, time_key, groups, op, params=None)"
)]
pub(super) fn transform_cross_sectional_grouped(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    time_key: &Bound<'_, PyAny>,
    groups: &Bound<'_, PyAny>,
    op: &Bound<'_, PyAny>,
    params: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<Option<f64>>> {
    let values = extract_opt_f64_vec(values, "values")?;
    let time_key = extract_keys(time_key, "time_key")?;
    let groups = extract_keys(groups, "groups")?;
    let op = extract_op::<PyCrossSectionalOp, CrossSectionalOp>(op, |o| o.inner)?;
    let params = parse_params(py, params, "grouped cross-sectional transform params")?;
    py.detach(move || {
        finstack_quant_features::transform_cross_sectional_grouped(
            &values,
            &time_key,
            &groups,
            op,
            params.as_ref(),
        )
    })
    .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._transforms", "neutralize")]
#[pyfunction]
#[pyo3(
    signature = (values, time_key, exposures, params=None),
    text_signature = "(values, time_key, exposures, params=None)"
)]
pub(super) fn neutralize(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    time_key: &Bound<'_, PyAny>,
    exposures: &Bound<'_, PyAny>,
    params: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<Option<f64>>> {
    let values = extract_opt_f64_vec(values, "values")?;
    let exposures = extract_exposures(exposures)?;
    let time_key = extract_keys(time_key, "time_key")?;
    let params = parse_params(py, params, "neutralize params")?;
    py.detach(move || {
        finstack_quant_features::neutralize(&values, &time_key, &exposures, params.as_ref())
    })
    .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._transforms", "transform_timeseries_pairwise")]
#[pyfunction]
#[pyo3(
    signature = (values, other, entity, order, op, params=None),
    text_signature = "(values, other, entity, order, op, params=None)"
)]
pub(super) fn transform_timeseries_pairwise(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    other: &Bound<'_, PyAny>,
    entity: &Bound<'_, PyAny>,
    order: &Bound<'_, PyAny>,
    op: &Bound<'_, PyAny>,
    params: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<Option<f64>>> {
    let values = extract_opt_f64_vec(values, "values")?;
    let other = extract_opt_f64_vec(other, "other")?;
    let entity = extract_keys(entity, "entity")?;
    let order = extract_keys(order, "order")?;
    let op = extract_op::<PyPairwiseOp, PairwiseOp>(op, |o| o.inner)?;
    let params = parse_params(py, params, "pairwise time-series transform params")?;
    py.detach(move || {
        finstack_quant_features::transform_timeseries_pairwise(
            &values,
            &other,
            &entity,
            &order,
            op,
            params.as_ref(),
        )
    })
    .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._transforms", "rolling_regression_residual")]
#[pyfunction]
#[pyo3(
    signature = (values, exposures, entity, order, params=None),
    text_signature = "(values, exposures, entity, order, params=None)"
)]
pub(super) fn rolling_regression_residual(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    exposures: &Bound<'_, PyAny>,
    entity: &Bound<'_, PyAny>,
    order: &Bound<'_, PyAny>,
    params: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<Option<f64>>> {
    let values = extract_opt_f64_vec(values, "values")?;
    let exposures = extract_exposures(exposures)?;
    let entity = extract_keys(entity, "entity")?;
    let order = extract_keys(order, "order")?;
    let params = parse_params(py, params, "rolling regression residual params")?;
    py.detach(move || {
        finstack_quant_features::rolling_regression_residual(
            &values,
            &exposures,
            &entity,
            &order,
            params.as_ref(),
        )
    })
    .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._transforms", "risk_scaled_weights")]
#[pyfunction]
#[pyo3(
    signature = (values, time_key, volatility),
    text_signature = "(values, time_key, volatility)"
)]
pub(super) fn risk_scaled_weights(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    time_key: &Bound<'_, PyAny>,
    volatility: &Bound<'_, PyAny>,
) -> PyResult<Vec<Option<f64>>> {
    let values = extract_opt_f64_vec(values, "values")?;
    let volatility = extract_opt_f64_vec(volatility, "volatility")?;
    let time_key = extract_keys(time_key, "time_key")?;
    py.detach(move || finstack_quant_features::risk_scaled_weights(&values, &time_key, &volatility))
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._transforms", "rank_to_weights")]
#[pyfunction]
#[pyo3(signature = (values, time_key), text_signature = "(values, time_key)")]
pub(super) fn rank_to_weights(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    time_key: &Bound<'_, PyAny>,
) -> PyResult<Vec<Option<f64>>> {
    let values = extract_opt_f64_vec(values, "values")?;
    let time_key = extract_keys(time_key, "time_key")?;
    py.detach(move || finstack_quant_features::rank_to_weights(&values, &time_key))
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._transforms", "neutralize_and_zscore")]
#[pyfunction]
#[pyo3(
    signature = (values, time_key, exposures),
    text_signature = "(values, time_key, exposures)"
)]
pub(super) fn neutralize_and_zscore(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    time_key: &Bound<'_, PyAny>,
    exposures: &Bound<'_, PyAny>,
) -> PyResult<Vec<Option<f64>>> {
    let values = extract_opt_f64_vec(values, "values")?;
    let exposures = extract_exposures(exposures)?;
    let time_key = extract_keys(time_key, "time_key")?;
    py.detach(move || {
        finstack_quant_features::neutralize_and_zscore(&values, &time_key, &exposures)
    })
    .map_err(core_to_py)
}
