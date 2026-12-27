//! Python bindings for lightweight strategy allocation.

use super::parse::{is_mapping, is_text_or_bytes, materialize_mappings};
use crate::bindings::core::money::{decimal_to_py, extract_exact_decimal};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::{
    extract_2d_f64, extract_numeric_rows, is_pandas_series, is_polars_series,
};
use crate::bindings::extract::extract_scale;
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::macros::{
    plot_accessor, py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods,
    wire_methods,
};
use crate::errors::{core_to_py, portfolio_to_py, type_error, value_error};
use finstack_quant_core::wire::DecimalWire;
use finstack_quant_portfolio::allocation::{
    AllocationCovarianceProvenance, AllocationSampleProvenance, RiskBudgetControls,
    StrategyAllocationInput, WeightAllocationResult, WeightAllocationSpec,
};
use numpy::{PyArrayDescrMethods, PyReadonlyArray1, PyUntypedArray, PyUntypedArrayMethods};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict, PyList, PySequence, PyTuple};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "StrategyAllocationInput")]
#[pyclass(
    name = "StrategyAllocationInput",
    module = "finstack_quant.portfolio",
    frozen
)]
struct PyStrategyAllocationInput {
    inner: StrategyAllocationInput,
}

crate::bindings::macros::serde_repr!(PyStrategyAllocationInput, "StrategyAllocationInput");

#[pymethods]
impl PyStrategyAllocationInput {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "StrategyAllocationInput.__init__")]
    #[new]
    #[pyo3(signature = (id, *, fixed_weight=None, returns=None, risk_budget=None))]
    fn new(
        id: String,
        fixed_weight: Option<&Bound<'_, PyAny>>,
        returns: Option<&Bound<'_, PyAny>>,
        risk_budget: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let fixed_weight = fixed_weight
            .filter(|val| !val.is_none())
            .map(|val| {
                extract_exact_decimal(
                    val,
                    "fixed_weight must be int, decimal string, or decimal.Decimal",
                )
                .map(DecimalWire)
            })
            .transpose()?;
        let returns = returns
            .filter(|val| !val.is_none())
            .map(extract_returns_vec)
            .transpose()?
            .unwrap_or_default();
        let risk_budget = risk_budget
            .filter(|val| !val.is_none())
            .map(|val| {
                extract_exact_decimal(
                    val,
                    "risk_budget must be int, decimal string, or decimal.Decimal",
                )
                .map(DecimalWire)
            })
            .transpose()?;
        Ok(Self {
            inner: StrategyAllocationInput {
                id,
                fixed_weight,
                returns,
                risk_budget,
            },
        })
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "WeightAllocationSpec")]
#[pyclass(
    name = "WeightAllocationSpec",
    module = "finstack_quant.portfolio",
    frozen
)]
struct PyWeightAllocationSpec {
    inner: WeightAllocationSpec,
}

crate::bindings::macros::serde_repr!(PyWeightAllocationSpec, "WeightAllocationSpec");

fn mapping_get_opt<'py>(obj: &Bound<'py, PyAny>, key: &str) -> PyResult<Option<Bound<'py, PyAny>>> {
    match obj.get_item(key) {
        Ok(val) => Ok(Some(val)),
        Err(err) if err.is_instance_of::<pyo3::exceptions::PyKeyError>(obj.py()) => Ok(None),
        Err(err) => Err(err),
    }
}

fn check_1d_sequence_len(obj: &Bound<'_, PyAny>, label: &str) -> PyResult<Option<usize>> {
    if is_text_or_bytes(obj) || is_mapping(obj)? {
        return Ok(None);
    }
    if let Ok(list) = obj.cast::<PyList>() {
        return Ok(Some(obj.len()?.max(list.len())));
    }
    if let Ok(tuple) = obj.cast::<PyTuple>() {
        return Ok(Some(obj.len()?.max(tuple.len())));
    }
    let shape_len = if let Ok(untyped) = obj.cast::<PyUntypedArray>() {
        let dims = untyped.shape();
        if dims.len() != 1 {
            return Err(value_error(format!(
                "{label} must be a 1-D sequence, got {}-D shape {dims:?}",
                dims.len()
            )));
        }
        Some(dims[0])
    } else if let Some(shape) = obj.getattr_opt("shape")?
        && (shape.is_instance_of::<PyTuple>() || shape.is_instance_of::<PyList>())
    {
        let dims: Vec<usize> = shape.extract()?;
        if dims.len() != 1 {
            return Err(value_error(format!(
                "{label} must be a 1-D sequence, got {}-D shape {dims:?}",
                dims.len()
            )));
        }
        Some(dims[0])
    } else {
        None
    };
    let py_len = if obj
        .get_type()
        .getattr_opt("__len__")?
        .is_some_and(|attr| !attr.is_none())
    {
        Some(obj.len()?)
    } else {
        None
    };
    Ok(match (shape_len, py_len) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    })
}

fn extract_returns_vec(val: &Bound<'_, PyAny>) -> PyResult<Vec<f64>> {
    if is_text_or_bytes(val) || is_mapping(val)? {
        return Err(type_error("returns must be a 1-D sequence of floats"));
    }
    let known_len = check_1d_sequence_len(val, "returns")?;
    if let Some(len) = known_len {
        AllocationSampleProvenance::check_return_history_len(len).map_err(portfolio_to_py)?;
    }
    if let Ok(list) = val.cast::<PyList>() {
        AllocationSampleProvenance::check_return_history_len(list.len())
            .map_err(portfolio_to_py)?;
        let mut out = Vec::with_capacity(list.len().min(1024));
        for item in list.iter() {
            out.push(item.extract::<f64>()?);
        }
        return Ok(out);
    }
    if let Ok(tuple) = val.cast::<PyTuple>() {
        AllocationSampleProvenance::check_return_history_len(tuple.len())
            .map_err(portfolio_to_py)?;
        let mut out = Vec::with_capacity(tuple.len().min(1024));
        for item in tuple.iter() {
            out.push(item.extract::<f64>()?);
        }
        return Ok(out);
    }
    if let Ok(arr) = val.extract::<PyReadonlyArray1<'_, f64>>() {
        let view = arr.as_array();
        AllocationSampleProvenance::check_return_history_len(view.len())
            .map_err(portfolio_to_py)?;
        return Ok(view.iter().copied().collect());
    }
    if !val.is_instance_of::<PySequence>()
        && !val
            .get_type()
            .getattr_opt("__getitem__")?
            .is_some_and(|attr| !attr.is_none())
    {
        val.cast::<PySequence>()?;
        return Err(type_error("returns must be a 1-D sequence of floats"));
    }
    let mut out = Vec::with_capacity(known_len.unwrap_or(0).min(1024));
    for item in val.try_iter()? {
        let next_len = out.len().saturating_add(1);
        AllocationSampleProvenance::check_return_history_len(next_len).map_err(portfolio_to_py)?;
        out.try_reserve(1).map_err(|_| {
            pyo3::exceptions::PyMemoryError::new_err("allocation failed while reading returns")
        })?;
        out.push(item?.extract::<f64>()?);
    }
    Ok(out)
}

fn should_inspect_strategy_rows(strategies: &Bound<'_, PyAny>) -> PyResult<bool> {
    if strategies.is_instance_of::<PyList>() || strategies.is_instance_of::<PyTuple>() {
        return Ok(true);
    }
    if let Ok(untyped) = strategies.cast::<PyUntypedArray>() {
        return Ok(untyped.dtype().kind() == b'O');
    }
    if is_pandas_series(strategies)?
        && let Some(dtype) = strategies.getattr_opt("dtype")?
        && let Some(kind) = dtype.getattr_opt("kind")?
        && let Ok(kind_str) = kind.extract::<String>()
    {
        return Ok(kind_str == "O");
    }
    is_polars_series(strategies)
}

fn check_covariance_rows<'py>(
    rows: usize,
    iter: impl Iterator<Item = Bound<'py, PyAny>>,
) -> PyResult<()> {
    AllocationCovarianceProvenance::check_shape(rows, rows).map_err(portfolio_to_py)?;
    for (i, row) in iter.enumerate() {
        let effective_rows = rows.max(i.saturating_add(1));
        AllocationCovarianceProvenance::check_shape(effective_rows, effective_rows)
            .map_err(portfolio_to_py)?;
        let Some(cols) = check_1d_sequence_len(&row, &format!("covariance.values row {i}"))? else {
            return Err(value_error(format!(
                "covariance.values row {i} must be a 1-D numeric sequence"
            )));
        };
        AllocationCovarianceProvenance::check_shape(cols, cols).map_err(portfolio_to_py)?;
        AllocationCovarianceProvenance::check_shape(effective_rows, cols)
            .map_err(portfolio_to_py)?;
    }
    Ok(())
}

// Check ordinary host dimensions before JSON encoding, numeric conversion
// or flattening. Rust checks the resulting rows again during admission.
fn check_covariance_shape(values: &Bound<'_, PyAny>) -> PyResult<()> {
    if let Ok(untyped) = values.cast::<PyUntypedArray>() {
        let dims = untyped.shape();
        if dims.len() != 2 {
            return Err(value_error(format!(
                "covariance.values must be a 2-D square matrix, got {}-D shape {dims:?}",
                dims.len()
            )));
        }
        AllocationCovarianceProvenance::check_shape(dims[0], dims[1]).map_err(portfolio_to_py)?;
    } else if let Some(shape) = values.getattr_opt("shape")?
        && (shape.is_instance_of::<PyTuple>() || shape.is_instance_of::<PyList>())
    {
        let dims: Vec<usize> = shape.extract()?;
        if dims.len() != 2 {
            return Err(value_error(format!(
                "covariance.values must be a 2-D square matrix, got {}-D shape {dims:?}",
                dims.len()
            )));
        }
        AllocationCovarianceProvenance::check_shape(dims[0], dims[1]).map_err(portfolio_to_py)?;
    } else if let Ok(list) = values.cast::<PyList>() {
        let rows = values.len()?.max(list.len());
        check_covariance_rows(rows, list.iter())?;
    } else if let Ok(tuple) = values.cast::<PyTuple>() {
        let rows = values.len()?.max(tuple.len());
        check_covariance_rows(rows, tuple.iter())?;
    } else if let Some(len) = check_1d_sequence_len(values, "covariance.values")? {
        AllocationCovarianceProvenance::check_shape(len, len).map_err(portfolio_to_py)?;
    }
    Ok(())
}

fn check_covariance_mapping_guards(covariance: &Bound<'_, PyAny>) -> PyResult<()> {
    if let Some(values) = mapping_get_opt(covariance, "values")?
        && !values.is_none()
    {
        check_covariance_shape(&values)?;
    }
    for axis in ["strategy_ids", "column_ids"] {
        if let Some(ids) = mapping_get_opt(covariance, axis)?
            && !ids.is_none()
            && let Some(n) = check_1d_sequence_len(&ids, &format!("covariance.{axis}"))?
        {
            AllocationCovarianceProvenance::check_shape(n, n).map_err(portfolio_to_py)?;
        }
    }
    Ok(())
}

fn check_sample_mapping_guards(sample: &Bound<'_, PyAny>) -> PyResult<()> {
    if is_mapping(sample)?
        && let Some(dates) = mapping_get_opt(sample, "dates")?
        && !dates.is_none()
        && let Some(len) = check_1d_sequence_len(&dates, "sample.dates")?
    {
        WeightAllocationSpec::check_workspace_budget(1, len.saturating_sub(1))
            .map_err(portfolio_to_py)?;
    }
    Ok(())
}

fn check_strategy_row_guards<'py>(
    count: usize,
    iter: impl Iterator<Item = PyResult<Bound<'py, PyAny>>>,
) -> PyResult<()> {
    let mut total_returns = 0usize;
    for (idx, row) in iter.enumerate() {
        let row = row?;
        let effective_count = count.max(idx.saturating_add(1));
        if let Ok(typed_row) = row.cast::<PyStrategyAllocationInput>() {
            total_returns = total_returns.saturating_add(typed_row.get().inner.returns.len());
        } else if is_mapping(&row)?
            && let Some(returns) = mapping_get_opt(&row, "returns")?
            && !returns.is_none()
            && let Some(len) = check_1d_sequence_len(&returns, "strategies.returns")?
        {
            total_returns = total_returns.saturating_add(len);
        }
        WeightAllocationSpec::check_workspace_budget(effective_count, total_returns)
            .map_err(portfolio_to_py)?;
    }
    Ok(())
}

fn check_mapping_guards(spec: &Bound<'_, PyAny>) -> PyResult<()> {
    if !is_mapping(spec)? {
        return Ok(());
    }
    if let Some(covariance) = mapping_get_opt(spec, "covariance")?
        && !covariance.is_none()
        && is_mapping(&covariance)?
    {
        check_covariance_mapping_guards(&covariance)?;
    }
    if let Some(sample) = mapping_get_opt(spec, "sample")?
        && !sample.is_none()
    {
        check_sample_mapping_guards(&sample)?;
    }
    if let Some(strategies) = mapping_get_opt(spec, "strategies")?
        && !strategies.is_none()
        && let Some(count) = check_1d_sequence_len(&strategies, "strategies")?
    {
        WeightAllocationSpec::check_sleeve_count(count).map_err(portfolio_to_py)?;
        if let Ok(list) = strategies.cast::<PyList>() {
            check_strategy_row_guards(count, list.iter().map(Ok))?;
        } else if let Ok(tuple) = strategies.cast::<PyTuple>() {
            check_strategy_row_guards(count, tuple.iter().map(Ok))?;
        } else if should_inspect_strategy_rows(&strategies)? {
            check_strategy_row_guards(count, strategies.try_iter()?)?;
        }
    }
    Ok(())
}

fn extract_covariance_provenance(
    py: Python<'_>,
    cov: &Bound<'_, PyAny>,
) -> PyResult<AllocationCovarianceProvenance> {
    if !is_mapping(cov)? {
        return Err(type_error(
            "covariance must be a mapping of matrix values and provenance",
        ));
    }
    let values_obj = mapping_get_opt(cov, "values")?
        .ok_or_else(|| value_error("covariance missing required field 'values'"))?;
    check_covariance_mapping_guards(cov)?;
    // Deserialize the provenance through the Rust wire contract. Only the matrix
    // needs host-specific conversion for NumPy, Arrow and dataframe storage.
    let metadata = PyDict::new(py);
    for item in cov.call_method0("items")?.try_iter()? {
        let (key, value): (Bound<'_, PyAny>, Bound<'_, PyAny>) = item?.extract()?;
        if key.extract::<&str>().ok() == Some("values") {
            continue;
        }
        let normalized = materialize_mappings(py, &value, "covariance")?;
        metadata.set_item(key, normalized)?;
    }
    metadata.set_item("values", PyList::empty(py))?;
    let mut covariance: AllocationCovarianceProvenance = py_to_serde(py, &metadata, "covariance")?;
    let values_obj =
        if values_obj.is_instance_of::<PyList>() || values_obj.is_instance_of::<PyTuple>() {
            materialize_mappings(py, &values_obj, "covariance.values")?
        } else {
            values_obj
        };
    covariance.values =
        if let Some((flat, nrows, ncols)) = extract_2d_f64(&values_obj, "covariance.values")? {
            AllocationCovarianceProvenance::check_shape(nrows, ncols).map_err(portfolio_to_py)?;
            flat.chunks_exact(ncols).map(|row| row.to_vec()).collect()
        } else {
            extract_numeric_rows(&values_obj, "covariance.values")?
        };
    Ok(covariance)
}

#[pymethods]
impl PyWeightAllocationSpec {
    #[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "WeightAllocationSpec.__init__")]
    #[new]
    #[pyo3(signature = (scheme, total_capital, strategies, *, capital_decimal_places, sample=None, covariance=None, risk_budget_controls=None))]
    fn new(
        scheme: &str,
        total_capital: &Bound<'_, PyAny>,
        strategies: &Bound<'_, PyAny>,
        capital_decimal_places: &Bound<'_, PyAny>,
        sample: Option<&Bound<'_, PyAny>>,
        covariance: Option<&Bound<'_, PyAny>>,
        risk_budget_controls: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let py = total_capital.py();
        let total_capital = DecimalWire(extract_exact_decimal(
            total_capital,
            "total_capital must be int, decimal string, or decimal.Decimal",
        )?);
        let capital_decimal_places =
            extract_scale(capital_decimal_places, "capital_decimal_places")?;
        if is_text_or_bytes(strategies) || is_mapping(strategies)? {
            return Err(type_error(
                "strategies must be a sequence of StrategyAllocationInput",
            ));
        }
        let known_len = check_1d_sequence_len(strategies, "strategies")?;
        if let Some(len) = known_len {
            WeightAllocationSpec::check_sleeve_count(len).map_err(portfolio_to_py)?;
        }
        let mut extracted_strategies = Vec::with_capacity(known_len.unwrap_or(0).min(1024));
        let mut count = 0usize;
        let mut total_returns = 0usize;
        for item in strategies.try_iter()? {
            let item = item?;
            let strategy: PyRef<'_, PyStrategyAllocationInput> = item.extract()?;
            count = count.saturating_add(1);
            total_returns = total_returns.saturating_add(strategy.inner.returns.len());
            let effective_count = known_len.unwrap_or(count).max(count);
            WeightAllocationSpec::check_workspace_budget(effective_count, total_returns)
                .map_err(portfolio_to_py)?;
            extracted_strategies.push(strategy.inner.clone());
        }
        let sample = sample
            .filter(|val| !val.is_none())
            .map(|val| -> PyResult<AllocationSampleProvenance> {
                check_sample_mapping_guards(val)?;
                let normalized = if is_mapping(val)? {
                    materialize_mappings(py, val, "sample")?
                } else {
                    val.clone()
                };
                py_to_serde::<AllocationSampleProvenance>(py, &normalized, "sample")
            })
            .transpose()?;
        let covariance = covariance
            .filter(|val| !val.is_none())
            .map(|val| extract_covariance_provenance(py, val))
            .transpose()?;
        let risk_budget_controls = risk_budget_controls
            .filter(|val| !val.is_none())
            .map(|val| -> PyResult<RiskBudgetControls> {
                let normalized = if is_mapping(val)? {
                    materialize_mappings(py, val, "risk_budget_controls")?
                } else {
                    val.clone()
                };
                py_to_serde::<RiskBudgetControls>(py, &normalized, "risk_budget_controls")
            })
            .transpose()?;

        Ok(Self {
            inner: WeightAllocationSpec {
                scheme: crate::bindings::extract::parse_label(scheme, "scheme")?,
                total_capital,
                capital_decimal_places,
                strategies: extracted_strategies,
                sample,
                covariance,
                risk_budget_controls,
            },
        })
    }
}

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "WeightAllocationResult")]
#[pyclass(
    name = "WeightAllocationResult",
    module = "finstack_quant.portfolio",
    frozen
)]
#[derive(Clone)]
pub struct PyWeightAllocationResult {
    pub(crate) inner: WeightAllocationResult,
}

plot_accessor!(
    PyWeightAllocationResult,
    "WeightAllocationResult",
    module = "finstack_quant.portfolio._allocation"
);

wire_methods!(
    PyWeightAllocationResult,
    "WeightAllocationResult",
    module = "finstack_quant.portfolio._allocation",
    decode = decode
);
serde_getters!(
    PyWeightAllocationResult(
        "WeightAllocationResult",
        module = "finstack_quant.portfolio._allocation"
    ) | s
        | {
            scheme = &s.inner.scheme;
            allocations = &s.inner.allocations;
            diagnostics = &s.inner.diagnostics;
        }
);
serde_repr!(PyWeightAllocationResult, "WeightAllocationResult");

py_getters!(PyWeightAllocationResult("WeightAllocationResult", module = "finstack_quant.portfolio._allocation") |s| {
    source -> PyWeightAllocationSpec = PyWeightAllocationSpec { inner: s.inner.source.clone() };
});

impl PyWeightAllocationResult {
    fn decode(py: Python<'_>, json: &str) -> PyResult<Self> {
        let inner = py
            .detach(|| WeightAllocationResult::from_json(json))
            .map_err(portfolio_to_py)?;
        Ok(Self { inner })
    }

    pub(crate) fn to_arrow_table(&self) -> PyResult<PyArrowTable> {
        PyArrowTable::from_envelope(&self.inner.to_table().map_err(core_to_py)?)
    }
}

tabular_methods!(
    PyWeightAllocationResult,
    "WeightAllocationResult",
    module = "finstack_quant.portfolio._allocation"
);

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "allocate_weights")]
#[pyfunction]
#[pyo3(text_signature = "(spec)")]
fn allocate_weights(py: Python<'_>, spec: &Bound<'_, PyAny>) -> PyResult<PyWeightAllocationResult> {
    if let Ok(typed) = spec.cast::<PyWeightAllocationSpec>() {
        let spec_ref = &typed.get().inner;
        let inner = py
            .detach(|| finstack_quant_portfolio::allocation::allocate_weights(spec_ref))
            .map_err(portfolio_to_py)?;
        return Ok(PyWeightAllocationResult { inner });
    }
    if !is_mapping(spec)? {
        return Err(type_error("spec must be a WeightAllocationSpec or mapping"));
    }
    check_mapping_guards(spec)?;
    let normalized = materialize_mappings(py, spec, "spec")?;
    let spec: WeightAllocationSpec = py_to_serde(py, &normalized, "spec")?;
    let inner = py
        .detach(move || finstack_quant_portfolio::allocation::allocate_weights(&spec))
        .map_err(portfolio_to_py)?;
    Ok(PyWeightAllocationResult { inner })
}

/// Register strategy allocation functions on the portfolio submodule.
pub fn register(_py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyStrategyAllocationInput>()?;
    m.add_class::<PyWeightAllocationSpec>()?;
    m.add_class::<PyWeightAllocationResult>()?;
    m.add_function(pyo3::wrap_pyfunction!(allocate_weights, m)?)?;
    Ok(())
}

wire_methods!(
    PyStrategyAllocationInput,
    StrategyAllocationInput,
    "StrategyAllocationInput",
    module = "finstack_quant.portfolio._allocation"
);

impl PyWeightAllocationSpec {
    fn decode(py: Python<'_>, json: &str) -> PyResult<Self> {
        let inner = py
            .detach(|| WeightAllocationSpec::from_json(json))
            .map_err(portfolio_to_py)?;
        Ok(Self { inner })
    }
}

wire_methods!(
    PyWeightAllocationSpec,
    "WeightAllocationSpec",
    module = "finstack_quant.portfolio._allocation",
    decode = decode
);

py_getters!(PyStrategyAllocationInput("StrategyAllocationInput", module = "finstack_quant.portfolio._allocation") |s| {
    id -> String = s.inner.id.clone();
    returns -> Vec<f64> = s.inner.returns.clone();
});

py_py_getters!(PyStrategyAllocationInput("StrategyAllocationInput", module = "finstack_quant.portfolio._allocation") |s, py, 'py| {
    fixed_weight -> PyResult<Option<Bound<'py, PyAny>>> = s
        .inner
        .fixed_weight
        .map(|w| decimal_to_py(py, w.0))
        .transpose();
    risk_budget -> PyResult<Option<Bound<'py, PyAny>>> = s
        .inner
        .risk_budget
        .map(|b| decimal_to_py(py, b.0))
        .transpose();
});

py_getters!(PyWeightAllocationSpec("WeightAllocationSpec", module = "finstack_quant.portfolio._allocation") |s| {
    scheme -> PyResult<String> = crate::bindings::extract::label(&s.inner.scheme);
    capital_decimal_places -> u32 = s.inner.capital_decimal_places;
    strategies -> Vec<PyStrategyAllocationInput> = s
        .inner
        .strategies
        .iter()
        .cloned()
        .map(|inner| PyStrategyAllocationInput { inner })
        .collect();
});

py_py_getters!(PyWeightAllocationSpec("WeightAllocationSpec", module = "finstack_quant.portfolio._allocation") |s, py, 'py| {
    total_capital -> PyResult<Bound<'py, PyAny>> = decimal_to_py(py, s.inner.total_capital.0);
});

serde_getters!(
    PyWeightAllocationSpec(
        "WeightAllocationSpec",
        module = "finstack_quant.portfolio._allocation"
    ) | s
        | {
            sample = &s.inner.sample;
            covariance = &s.inner.covariance;
            risk_budget_controls = &s.inner.risk_budget_controls;
        }
);
