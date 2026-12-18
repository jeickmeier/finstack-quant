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
use pyo3::types::{PyAny, PyDict};

#[doc = crate::bindings::pydoc::pydoc!("finstack_quant.portfolio._allocation", "StrategyAllocationInput")]
#[pyclass(
    name = "StrategyAllocationInput",
    module = "finstack_quant.portfolio",
    frozen,
    skip_from_py_object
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
    frozen,
    skip_from_py_object
)]
struct PyWeightAllocationSpec {
    inner: WeightAllocationSpec,
}

crate::bindings::macros::serde_repr!(PyWeightAllocationSpec, "WeightAllocationSpec");

fn extract_covariance_provenance(
    py: Python<'_>,
    cov: &Bound<'_, PyAny>,
) -> PyResult<AllocationCovarianceProvenance> {
    let Ok(dict) = cov.cast::<PyDict>() else {
        return Err(type_error(
            "covariance must be a dict with 'strategy_ids', 'values', 'horizon', and 'source'",
        ));
    };
    const ALLOWED: [&str; 4] = ["strategy_ids", "values", "horizon", "source"];
    for key in dict.keys() {
        let name: String = key
            .extract()
            .map_err(|_| type_error("covariance keys must be strings"))?;
        if !ALLOWED.contains(&name.as_str()) {
            return Err(value_error(format!(
                "unknown field `{name}` in covariance; expected strategy_ids, values, horizon, source"
            )));
        }
    }
    let strategy_ids_obj = dict
        .get_item("strategy_ids")?
        .ok_or_else(|| value_error("covariance missing required field 'strategy_ids'"))?;
    let values_obj = dict
        .get_item("values")?
        .ok_or_else(|| value_error("covariance missing required field 'values'"))?;
    let horizon_obj = dict
        .get_item("horizon")?
        .ok_or_else(|| value_error("covariance missing required field 'horizon'"))?;
    let source_obj = dict
        .get_item("source")?
        .ok_or_else(|| value_error("covariance missing required field 'source'"))?;

    let strategy_ids: Vec<String> = py_to_serde(py, &strategy_ids_obj, "covariance.strategy_ids")?;
    let horizon: String = py_to_serde(py, &horizon_obj, "covariance.horizon")?;
    let source: String = py_to_serde(py, &source_obj, "covariance.source")?;

    let values =
        if let Some((flat, nrows, ncols)) = extract_2d_f64(&values_obj, "covariance.values")? {
            if ncols == 0 {
                vec![Vec::new(); nrows]
            } else {
                flat.chunks_exact(ncols).map(|row| row.to_vec()).collect()
            }
        } else {
            extract_numeric_rows(&values_obj, "covariance.values")?
        };

    Ok(AllocationCovarianceProvenance {
        strategy_ids,
        values,
        horizon,
        source,
    })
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
    frozen,
    skip_from_py_object
)]
#[derive(Clone)]
pub struct PyWeightAllocationResult {
    pub(crate) inner: WeightAllocationResult,
}

wire_methods!(
    PyWeightAllocationResult,
    WeightAllocationResult,
    "WeightAllocationResult",
    module = "finstack_quant.portfolio._allocation"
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

impl PyWeightAllocationResult {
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

wire_methods!(
    PyWeightAllocationSpec,
    WeightAllocationSpec,
    "WeightAllocationSpec",
    module = "finstack_quant.portfolio._allocation"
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
