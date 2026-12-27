//! Row-aligned panel feature transform Python functions.

use super::ops::{PyCrossSectionalOp, PyPairwiseOp, PyTimeSeriesOp};
use super::panel::PyPanelTransformResult;
use super::parse::{
    extract_columns, extract_keys, extract_named_columns, extract_op, extract_opt_f64_vec,
    parse_params,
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
    signature = (values, time_key, op, params=None, *, groups=None),
    text_signature = "(values, time_key, op, params=None, *, groups=None)"
)]
pub(super) fn transform_cross_sectional(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    time_key: &Bound<'_, PyAny>,
    op: &Bound<'_, PyAny>,
    params: Option<&Bound<'_, PyAny>>,
    groups: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<Option<f64>>> {
    let values = extract_opt_f64_vec(values, "values")?;
    let time_key = extract_keys(time_key, "time_key")?;
    let groups = groups.map(|g| extract_keys(g, "groups")).transpose()?;
    let op = extract_op::<PyCrossSectionalOp, CrossSectionalOp>(op, |o| o.inner)?;
    let params = parse_params(py, params, "cross-sectional transform params")?;
    py.detach(move || {
        finstack_quant_features::transform_cross_sectional(
            &values,
            &time_key,
            op,
            params.as_ref(),
            groups.as_deref(),
        )
    })
    .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._transforms", "combine_columns")]
#[pyfunction]
#[pyo3(
    signature = (columns, params=None),
    text_signature = "(columns, params=None)"
)]
pub(super) fn combine_columns(
    py: Python<'_>,
    columns: &Bound<'_, PyAny>,
    params: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<Option<f64>>> {
    let columns = extract_columns(columns, "columns")?;
    let params = parse_params(py, params, "combine columns params")?;
    py.detach(move || finstack_quant_features::combine_columns(&columns, params.as_ref()))
        .map_err(core_to_py)
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._transforms", "neutralize")]
#[pyfunction]
#[pyo3(
    signature = (values, time_key, exposures, params=None, *, groups=None, weights=None),
    text_signature = "(values, time_key, exposures, params=None, *, groups=None, weights=None)"
)]
pub(super) fn neutralize(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    time_key: &Bound<'_, PyAny>,
    exposures: &Bound<'_, PyAny>,
    params: Option<&Bound<'_, PyAny>>,
    groups: Option<&Bound<'_, PyAny>>,
    weights: Option<&Bound<'_, PyAny>>,
) -> PyResult<Vec<Option<f64>>> {
    let values = extract_opt_f64_vec(values, "values")?;
    let exposures = extract_columns(exposures, "exposures")?;
    let time_key = extract_keys(time_key, "time_key")?;
    let groups = groups.map(|g| extract_keys(g, "groups")).transpose()?;
    let weights = weights
        .map(|w| extract_opt_f64_vec(w, "weights"))
        .transpose()?;
    let params = parse_params(py, params, "neutralize params")?;
    py.detach(move || {
        finstack_quant_features::neutralize(
            &values,
            &time_key,
            &exposures,
            params.as_ref(),
            groups.as_deref(),
            weights.as_deref(),
        )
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

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.features._transforms", "rolling_regression")]
#[pyfunction]
#[pyo3(
    signature = (values, factors, entity, order, params=None),
    text_signature = "(values, factors, entity, order, params=None)"
)]
pub(super) fn rolling_regression(
    py: Python<'_>,
    values: &Bound<'_, PyAny>,
    factors: &Bound<'_, PyAny>,
    entity: &Bound<'_, PyAny>,
    order: &Bound<'_, PyAny>,
    params: Option<&Bound<'_, PyAny>>,
) -> PyResult<PyPanelTransformResult> {
    let values = extract_opt_f64_vec(values, "values")?;
    let factors = extract_named_columns(factors, "factors")?;
    let entity = extract_keys(entity, "entity")?;
    let order = extract_keys(order, "order")?;
    let params = parse_params(py, params, "rolling regression params")?;
    py.detach(move || {
        finstack_quant_features::rolling_regression(
            &values,
            &factors,
            &entity,
            &order,
            params.as_ref(),
        )
    })
    .map(|inner| PyPanelTransformResult { inner })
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
