//! Python bindings for lightweight strategy allocation.

use crate::bindings::core::money::{decimal_to_py, extract_exact_decimal};
use crate::bindings::core::table::PyArrowTable;
use crate::bindings::dataframe_utils::{extract_2d_f64, extract_numeric_rows};
use crate::bindings::extract::{extract_scale, extract_typed_or_records};
use crate::bindings::json_bridge::py_to_serde;
use crate::bindings::macros::{
    py_getters, py_py_getters, serde_getters, serde_repr, tabular_methods, wire_methods,
};
use crate::errors::{core_to_py, portfolio_to_py, type_error, value_error};
use finstack_quant_core::wire::DecimalWire;
use finstack_quant_portfolio::allocation::{
    AllocationCovarianceProvenance, AllocationSampleProvenance, RiskBudgetControls,
    StrategyAllocationInput, WeightAllocationResult, WeightAllocationSpec,
};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict, PyList, PyTuple};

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
        returns: Option<Vec<f64>>,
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
                returns: returns.unwrap_or_default(),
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

// Check ordinary host dimensions before JSON encoding, numeric conversion
// or flattening. Rust checks the resulting rows again during admission.
fn check_covariance_shape(values: &Bound<'_, PyAny>) -> PyResult<()> {
    if let Some(shape) = values.getattr_opt("shape")? {
        if let Ok(dims) = shape.extract::<Vec<usize>>() {
            if dims.len() != 2 {
                return Err(value_error(format!(
                    "covariance.values must be a 2-D square matrix, got {}-D shape {dims:?}",
                    dims.len()
                )));
            }
            AllocationCovarianceProvenance::check_shape(dims[0], dims[1])
                .map_err(portfolio_to_py)?;
        }
    } else if values.is_instance_of::<PyList>() || values.is_instance_of::<PyTuple>() {
        let rows = values.len()?;
        AllocationCovarianceProvenance::check_shape(rows, rows).map_err(portfolio_to_py)?;
        for (i, row) in values.try_iter()?.enumerate() {
            let row = row?;
            let cols = if row.is_instance_of::<PyList>() || row.is_instance_of::<PyTuple>() {
                row.len()?
            } else if let Some(shape) = row.getattr_opt("shape")?
                && let Ok(dims) = shape.extract::<Vec<usize>>()
                && dims.len() == 1
            {
                dims[0]
            } else {
                return Err(value_error(format!(
                    "covariance.values row {i} must be a 1-D numeric sequence"
                )));
            };
            AllocationCovarianceProvenance::check_shape(rows, cols).map_err(portfolio_to_py)?;
        }
    }
    Ok(())
}

fn check_mapping_guards(spec: &Bound<'_, PyAny>) -> PyResult<()> {
    let mapping = spec.py().import("collections.abc")?.getattr("Mapping")?;
    if !spec.is_instance(&mapping)? {
        return Ok(());
    }
    if let Ok(covariance) = spec.get_item("covariance")
        && !covariance.is_none()
        && covariance.is_instance(&mapping)?
    {
        if let Ok(values) = covariance.get_item("values") {
            check_covariance_shape(&values)?;
        }
        for axis in ["strategy_ids", "column_ids"] {
            if let Ok(ids) = covariance.get_item(axis)
                && (ids.is_instance_of::<PyList>() || ids.is_instance_of::<PyTuple>())
            {
                let n = ids.len()?;
                AllocationCovarianceProvenance::check_shape(n, n).map_err(portfolio_to_py)?;
            }
        }
    }
    if let Ok(strategies) = spec.get_item("strategies")
        && (strategies.is_instance_of::<PyList>() || strategies.is_instance_of::<PyTuple>())
    {
        let mut total_returns = 0usize;
        for row in strategies.try_iter()? {
            let row = row?;
            if row.is_instance(&mapping)?
                && let Ok(returns) = row.get_item("returns")
                && !returns.is_none()
                && (returns.is_instance_of::<PyList>() || returns.is_instance_of::<PyTuple>())
            {
                total_returns = total_returns.saturating_add(returns.len()?);
                if total_returns.saturating_mul(2 * std::mem::size_of::<f64>())
                    > finstack_quant_core::math::MAX_WORKSPACE_BYTES
                {
                    return Err(portfolio_to_py(
                        finstack_quant_portfolio::Error::contract_limit_exceeded(
                            "allocation return history bytes",
                            total_returns.saturating_mul(2 * std::mem::size_of::<f64>()),
                            finstack_quant_core::math::MAX_WORKSPACE_BYTES,
                        ),
                    ));
                }
            }
        }
    }
    Ok(())
}

fn extract_covariance_provenance(
    py: Python<'_>,
    cov: &Bound<'_, PyAny>,
) -> PyResult<AllocationCovarianceProvenance> {
    let Ok(dict) = cov.cast::<PyDict>() else {
        return Err(type_error(
            "covariance must be a dict of matrix values and provenance",
        ));
    };
    let values_obj = dict
        .get_item("values")?
        .ok_or_else(|| value_error("covariance missing required field 'values'"))?;
    // Deserialize the provenance through the Rust wire contract. Only the matrix
    // needs host-specific conversion for NumPy, Arrow and dataframe storage.
    let metadata = dict.copy()?;
    metadata.set_item("values", PyList::empty(py))?;
    let mut covariance: AllocationCovarianceProvenance = py_to_serde(py, &metadata, "covariance")?;
    check_covariance_shape(&values_obj)?;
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
        strategies: Vec<PyRef<'_, PyStrategyAllocationInput>>,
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
        let sample = sample
            .filter(|val| !val.is_none())
            .map(|val| py_to_serde::<AllocationSampleProvenance>(py, val, "sample"))
            .transpose()?;
        let covariance = covariance
            .filter(|val| !val.is_none())
            .map(|val| extract_covariance_provenance(py, val))
            .transpose()?;
        let risk_budget_controls = risk_budget_controls
            .filter(|val| !val.is_none())
            .map(|val| py_to_serde::<RiskBudgetControls>(py, val, "risk_budget_controls"))
            .transpose()?;

        Ok(Self {
            inner: WeightAllocationSpec {
                scheme: crate::bindings::extract::parse_label(scheme, "scheme")?,
                total_capital,
                capital_decimal_places,
                strategies: strategies
                    .into_iter()
                    .map(|strategy| strategy.inner.clone())
                    .collect(),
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
    check_mapping_guards(spec)?;
    let spec: WeightAllocationSpec =
        extract_typed_or_records::<PyWeightAllocationSpec, _>(py, spec, "spec", |s| {
            s.inner.clone()
        })?;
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
